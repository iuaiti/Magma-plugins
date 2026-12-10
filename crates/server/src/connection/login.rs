use std::net::SocketAddr;

use calcite_protocol::Component;
use calcite_protocol::crypto::{Cipher, server_hash};
use calcite_protocol::login::{self, Serverbound};

use super::authenticator::{self, Login};
use super::velocity;
use super::{Connection, Flow, Phase};
use crate::log;
use crate::messages::{Event, Profile, valid_player_name};

const PROTOCOL_ERROR: &str = "Protocol error";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LoginState {
    Hello,
    VelocityQuery { transaction_id: i32 },
    Key,
    Authenticating,
    Verifying,
    Switching,
}

impl Connection<'_> {
    pub(super) fn receive_login(&mut self, packet: &[u8], state: LoginState) -> Flow {
        let packet = match Serverbound::decode(packet) {
            Ok(packet) => packet,
            Err(error) => return self.fail(&error.java_message()),
        };
        match packet {
            Serverbound::Hello { name, .. } => self.hello(name, state),
            Serverbound::Key { key, challenge } if state == LoginState::Key => {
                self.key(&key, &challenge)
            }
            Serverbound::Key { .. } => self.fail(&illegal_state("Unexpected key packet")),
            Serverbound::CustomQueryAnswer {
                transaction_id,
                payload,
            } if matches!(
                state,
                LoginState::VelocityQuery {
                    transaction_id: expected
                } if expected == transaction_id
            ) =>
            {
                self.velocity_answer(payload.as_deref())
            }
            Serverbound::CustomQueryAnswer { .. } | Serverbound::CookieResponse => {
                let reason = unexpected_query();
                log::info_from(
                    &log::network_thread(self.id),
                    &format!("Disconnecting {}: {}", self.user_name(), reason.plain_text()),
                );
                self.disconnect(&reason)
            }
            Serverbound::LoginAcknowledged if state == LoginState::Switching => {
                self.start_configuration()
            }
            Serverbound::LoginAcknowledged => {
                self.fail(&illegal_state("Unexpected login acknowledgement packet"))
            }
        }
    }

    pub(super) fn user_name(&self) -> String {
        let address = log::loggable_address(self.address, self.state.log_ips);
        match &self.requested_name {
            Some(name) => format!("{name} ({address})"),
            None => address,
        }
    }

    fn hello(&mut self, name: String, state: LoginState) -> Flow {
        if state != LoginState::Hello {
            return self.fail(&illegal_state("Unexpected hello packet"));
        }
        if !valid_player_name(&name) {
            return self.fail(&illegal_state("Invalid characters in username"));
        }
        self.requested_name = Some(name.clone());
        if self.notify(Event::Hello {
            id: self.id,
            name: name.clone(),
        }) == Flow::Close
        {
            return Flow::Close;
        }
        if self.state.velocity.is_some() {
            let transaction_id = match velocity::random_transaction_id() {
                Ok(transaction_id) => transaction_id,
                Err(error) => return self.fail(&illegal_state(&error.to_string())),
            };
            self.phase = Phase::Login(LoginState::VelocityQuery { transaction_id });
            self.send(&velocity::query_packet(transaction_id));
            return Flow::Continue;
        }
        if self.state.online_mode {
            getrandom::fill(&mut self.challenge).expect("the system random source works");
            self.phase = Phase::Login(LoginState::Key);
            let request = login::encryption_request(self.state.key.public_der(), &self.challenge);
            self.send(&request);
            return Flow::Continue;
        }
        self.phase = Phase::Login(LoginState::Verifying);
        self.notify(Event::Verified {
            id: self.id,
            profile: Profile::offline(name),
            forwarded_ip: None,
        })
    }

    fn velocity_answer(&mut self, payload: Option<&[u8]>) -> Flow {
        let Some(velocity) = &self.state.velocity else {
            return self.fail(&illegal_state(PROTOCOL_ERROR));
        };
        let forwarded = match velocity::verify_and_decode(&velocity.secret, payload) {
            Ok(forwarded) => forwarded,
            Err(reason) => {
                log::info_from(
                    &log::network_thread(self.id),
                    &format!("Disconnecting {}: {}", self.user_name(), reason.plain_text()),
                );
                return self.disconnect(&reason);
            }
        };
        self.address = SocketAddr::new(forwarded.ip, 0);
        self.requested_name = Some(forwarded.profile.name.clone());
        self.phase = Phase::Login(LoginState::Verifying);
        self.notify(Event::Verified {
            id: self.id,
            profile: forwarded.profile,
            forwarded_ip: Some(forwarded.ip),
        })
    }

    fn key(&mut self, encrypted_secret: &[u8], encrypted_challenge: &[u8]) -> Flow {
        let key = &self.state.key;
        let challenge_valid = key
            .decrypt(encrypted_challenge)
            .is_some_and(|challenge| challenge == self.challenge);
        if !challenge_valid {
            return self.fail(&illegal_state(PROTOCOL_ERROR));
        }
        let Some(secret) = key.decrypt(encrypted_secret) else {
            return self.fail(&illegal_state(PROTOCOL_ERROR));
        };
        let Some(cipher) = Cipher::new(&secret) else {
            return self.fail(&illegal_state(PROTOCOL_ERROR));
        };
        let server_id = server_hash(&secret, key.public_der());
        self.phase = Phase::Login(LoginState::Authenticating);
        self.cipher = Some(cipher);
        let (Some(name), Some(commands)) = (self.requested_name.clone(), self.commands.clone())
        else {
            return Flow::Close;
        };
        let login = Login {
            id: self.id,
            name,
            user_name: self.user_name(),
            server_id,
            ip: self
                .state
                .prevent_proxy_connections
                .then(|| self.address.ip()),
        };
        match authenticator::spawn(login, self.state, commands) {
            Ok(()) => Flow::Continue,
            Err(error) => self.fail(&format!("java.lang.OutOfMemoryError: {error}")),
        }
    }

    fn start_configuration(&mut self) -> Flow {
        self.phase = Phase::Configuration;
        let state = self.state;
        for packet in &state.sync.start {
            self.send(packet);
        }
        self.notify(Event::ConfigurationStarted {
            id: self.id,
            at: crate::clock::Moment::now(),
        })
    }
}

pub(super) fn illegal_state(message: &str) -> String {
    format!("java.lang.IllegalStateException: {message}")
}

pub(super) fn unexpected_query() -> Component {
    Component::translatable(
        "multiplayer.disconnect.unexpected_query_response",
        Vec::new(),
    )
}
