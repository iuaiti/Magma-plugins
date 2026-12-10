use std::io;
use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;

use calcite_java::uuid::uuid_to_string;
use calcite_protocol::Component;

use crate::log;
use crate::messages::{Command, ConnectionId, Event};
use crate::network::NetworkState;
use crate::outbox::Outbox;
use crate::services::JoinFailure;

const UNCAUGHT: &str = "Caught previously unhandled exception :";

static STARTED: AtomicU32 = AtomicU32::new(0);

pub struct Login {
    pub id: ConnectionId,
    pub name: String,
    pub user_name: String,
    pub server_id: String,
    pub ip: Option<IpAddr>,
}

pub fn spawn(
    login: Login,
    state: &NetworkState,
    commands: Outbox,
) -> io::Result<()> {
    let thread_name = format!(
        "User Authenticator #{}",
        STARTED.fetch_add(1, Ordering::Relaxed) + 1
    );
    let services = Arc::clone(&state.services);
    let events = state.events.clone();
    let notifier = state.notifier.clone();
    thread::Builder::new()
        .name(thread_name.clone())
        .spawn(move || {
            let refuse = |key: &'static str, error: &str| {
                let reason = Component::translatable(key, Vec::new());
                log::info_from(
                    &thread_name,
                    &format!("Disconnecting {}: {}", login.user_name, reason.plain_text()),
                );
                let _ = commands.send(Command::Disconnect(reason));
                log::error_from(&thread_name, error);
            };
            match services.has_joined(&login.name, &login.server_id, login.ip) {
                Ok(Some(profile)) => {
                    log::info_from(
                        &thread_name,
                        &format!(
                            "UUID of player {} is {}",
                            profile.name,
                            uuid_to_string(profile.id)
                        ),
                    );
                    notifier.report_login_activity();
                    let _ = events.send(Event::Verified {
                        id: login.id,
                        profile,
                        forwarded_ip: None,
                    });
                }
                Ok(None) => refuse(
                    "multiplayer.disconnect.unverified_username",
                    &format!("Username '{}' tried to join with an invalid session", login.name),
                ),
                Err(JoinFailure::Unavailable) => refuse(
                    "multiplayer.disconnect.authservers_down",
                    "Couldn't verify username because servers are unavailable",
                ),
                Err(JoinFailure::Uncaught(exception)) => {
                    log::error_from(&thread_name, &format!("{UNCAUGHT}\n{exception}"));
                }
            }
        })?;
    Ok(())
}
