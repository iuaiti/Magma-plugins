use std::net::SocketAddr;

use crate::clock::Moment;

use calcite_protocol::play::Serverbound;

use super::configuration::{ConfigurationListener, Reply};
use super::login::LoginListener;
use super::play::{self, Handled, PlayListener, StoreFacts, packet_report};
use super::{Game, Listener, Peer};
use crate::game::commands::CommandSource;
use crate::messages::{Event, packet_error};
use crate::uncaught::suppressing;
use calcite_loot::Escaped;

impl Game {
    pub(super) fn receive_events(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            if self.handled_on_arrival(&event) {
                self.handle(event);
                self.recompute_every_reshaped_path();
            } else {
                self.queued.push_back(event);
            }
        }
    }

    pub(super) fn process_queued_packets(&mut self) {
        self.receive_events();
        while let Some(event) = self.queued.pop_front() {
            self.handle(event);
            self.recompute_every_reshaped_path();
        }
    }

    fn handled_on_arrival(&self, event: &Event) -> bool {
        if matches!(
            event,
            Event::ProfileFetched { .. }
                | Event::ProfileNamed { .. }
                | Event::FilterPlayPacket { .. }
        ) {
            return true;
        }
        let Event::Play { id, packet, .. } = event else {
            return false;
        };
        let playing = self
            .peers
            .get(id)
            .is_some_and(|peer| matches!(peer.listener, Listener::Play(_)));
        playing
            && matches!(
                packet,
                Serverbound::KeepAlive(_)
                    | Serverbound::Chat(_)
                    | Serverbound::ChatAck(_)
                    | Serverbound::ChatCommand(_)
                    | Serverbound::ChatCommandSigned(_)
                    | Serverbound::CommandSuggestion { .. }
                    | Serverbound::UnreadCommandSuggestion
            )
    }

    fn handle(&mut self, event: Event) {
        let now = self.shared.millis(Moment::now());
        match event {
            Event::LoginStarted {
                id,
                address,
                commands,
                link,
                transferred,
            } => {
                self.peers.insert(
                    id,
                    Peer {
                        address,
                        transferred,
                        commands,
                        link,
                        rate: Default::default(),
                        listener: Listener::Login(LoginListener::default()),
                        closing: None,
                    },
                );
            }
            Event::Hello { id, name } => {
                if let Some(Peer {
                    listener: Listener::Login(login),
                    ..
                }) = self.peers.get_mut(&id)
                {
                    login.request(name);
                }
            }
            Event::Verified {
                id,
                profile,
                forwarded_ip,
            } => {
                if let Some(peer) = self.peers.get_mut(&id) {
                    if let Some(ip) = forwarded_ip {
                        peer.address = SocketAddr::new(ip, 0);
                    }
                    if let Listener::Login(login) = &mut peer.listener {
                        login.verify(profile);
                    }
                }
            }
            Event::ConfigurationStarted { id, at } => {
                let Some(peer) = self.peers.get_mut(&id) else {
                    return;
                };
                if let Listener::Login(login) = &peer.listener
                    && let Some(profile) = login.profile()
                {
                    let started = self.shared.millis(at);
                    let optional = (
                        !self.shared.code_of_conduct.is_empty(),
                        self.shared.properties.server_pack.is_some(),
                    );
                    peer.listener = Listener::Configuration(Box::new(ConfigurationListener::new(
                        profile.clone(),
                        started,
                        optional,
                    )));
                }
            }
            Event::Configuration { id, packet } => {
                let Some(peer) = self
                    .peers
                    .get_mut(&id)
                    .filter(|peer| peer.closing.is_none())
                else {
                    return;
                };
                let Listener::Configuration(configuration) = &mut peer.listener else {
                    return;
                };
                match configuration.handle(packet, now, &peer.commands, &mut self.shared) {
                    Reply::Nothing => {}
                    Reply::Disconnect(reason) => self.disconnect(id, reason),
                    Reply::Join(joining) => self.join(id, *joining, now),
                }
            }
            Event::FilterPlayPacket { id, bytes, reply } => {
                let filtered = self.filter_plugin_outgoing_packet(id, bytes);
                let _ = reply.send(filtered);
            }
            Event::Play {
                id,
                mut packet,
                raw_packet,
            } => {
                if self.intercept_plugin_play_packet(id, &mut packet, raw_packet.as_deref()) {
                    return;
                }
                match packet {
                    Serverbound::Ignored => return,
                    Serverbound::PingRequest(time) => {
                        self.send_to_peer(id, calcite_protocol::play::pong_response(time));
                        return;
                    }
                    Serverbound::CookieResponse => {
                        self.disconnect(
                            id,
                            calcite_protocol::Component::translatable(
                                "multiplayer.disconnect.unexpected_query_response",
                                Vec::new(),
                            ),
                        );
                        return;
                    }
                    _ => {}
                }
                self.sync_vehicle_movement(id);
                let obstacles = self.disk_obstacles(id);
                let colliders = match &packet {
                    Serverbound::MovePlayer(request) => self.player_colliders(id, request.position),
                    _ => Vec::new(),
                };
                self.refresh_viewed_mount(id);
                let trader = self.refresh_viewed_trader(id);
                let turned = match &packet {
                    Serverbound::MovePlayer(request) => request.rotation,
                    _ => None,
                };
                let store_facts = self.store_facts(id, turned, false);
                let before_move = self
                    .player(id)
                    .map(|player| (player.position(), player.rotation()));
                let before_menu = self
                    .player(id)
                    .and_then(PlayListener::open_vanilla_screen_id);
                let Some(peer) = self
                    .peers
                    .get_mut(&id)
                    .filter(|peer| peer.closing.is_none())
                else {
                    return;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return;
                };
                player.set_colliders(colliders);
                player.set_store_facts(store_facts);
                let mut followups = Vec::new();
                let mut others = Vec::new();
                let mut scores = play::Scores {
                    board: &mut self.scoreboard,
                    to_others: &mut others,
                };
                let name = packet_report::describe(&packet);
                let handled = suppressing(|| {
                    player.handle(
                        packet,
                        now,
                        &peer.commands,
                        &mut self.shared,
                        &mut followups,
                        (&mut scores, &obstacles),
                    )
                });
                let mut failed = false;
                let handled = handled.unwrap_or_else(|Escaped(exception)| {
                    packet_report::suppress_error(&name, &exception);
                    followups.clear();
                    failed = true;
                    Handled::Done
                });
                player.set_colliders(Vec::new());
                player.set_store_facts(StoreFacts::default());
                match handled {
                    Handled::Moved(delta) => self.player_moved(id, delta, &mut others),
                    Handled::Done | Handled::Kicked(_) => self.flush_signals(id),
                }
                self.sync_viewed_chest(id);
                self.sync_viewed_mount(id);
                self.sync_viewed_trader(id, trader);
                self.broadcast_from(id, &others);
                if matches!(handled, Handled::Moved(_))
                    && let Some((from_pos, from_rot)) = before_move
                    && let Some(to_pos) = self.player(id).map(PlayListener::position)
                    && from_pos != to_pos
                {
                    self.on_plugin_player_move(id, from_pos, to_pos, from_rot);
                }
                for followup in followups {
                    if followup.is_server_task() {
                        self.submit_task(id, followup);
                    } else if let Err(Escaped(exception)) =
                        suppressing(|| self.follow_up(id, followup))
                    {
                        packet_report::suppress_error(&name, &exception);
                        failed = true;
                        break;
                    }
                }
                self.check_plugin_vanilla_inventory_open(id, before_menu);
                let failed = failed
                    || self
                        .player_mut(id)
                        .is_some_and(PlayListener::take_packet_failure);
                if let Handled::Kicked(reason) = handled {
                    self.disconnect(id, reason);
                } else if failed {
                    self.disconnect(id, packet_error());
                }
            }
            Event::Closed { id, reason } => self.closed(id, reason),
            Event::Console(line) => {
                self.console_input
                    .push((line, CommandSource::console(&self.shared.world)));
            }
            Event::ConsoleSuggestions(command) => self.suggest_for_console(&command),
            Event::Rcon(request) => self.submit_rcon(request),
            Event::Management(request) => self.submit_management(request),
            Event::ProfileFetched { request, profile } => self.profile_fetched(request, profile),
            Event::ProfileNamed {
                request,
                found,
                expired,
            } => self.profile_named(request, found, expired),
            Event::TextFiltered { ticket, texts } => self.text_filtered(ticket, texts),
            Event::Stop => self.stopping = true,
        }
    }
}
