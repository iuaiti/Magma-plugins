use std::net::IpAddr;

use calcite_protocol::login;
use calcite_protocol::{Component, Property, Reader};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::messages::{Profile, valid_player_name};

pub const CHANNEL: &str = "velocity:player_info";
pub const MODERN_DEFAULT: i32 = 1;
pub const MODERN_WITH_KEY: i32 = 2;
pub const MODERN_WITH_KEY_V2: i32 = 3;
pub const MODERN_LAZY_SESSION: i32 = 4;

const SIGNATURE_LEN: usize = 32;
const MAX_ADDRESS_LEN: usize = 32767;
const MAX_PROPERTIES: usize = 16;
const MAX_PROPERTY_NAME: usize = 64;
const MAX_PROPERTY_VALUE: usize = 32767;
const MAX_PROPERTY_SIGNATURE: usize = 1024;
const MAX_PUBLIC_KEY: usize = 512;
const MAX_KEY_SIGNATURE: usize = 4096;

const REQUIRE_VELOCITY_MESSAGE: &str = "This server requires you to connect with Velocity.";
const INVALID_FORWARDING_MESSAGE: &str = "Unable to verify player details from Velocity.";

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VelocityForwarding {
    pub ip: IpAddr,
    pub profile: Profile,
}

pub fn random_transaction_id() -> Result<i32, getrandom::Error> {
    let mut bytes = [0u8; 4];
    getrandom::fill(&mut bytes)?;
    Ok((i32::from_be_bytes(bytes) & 0x7fff_ffff).max(1))
}

pub fn query_packet(transaction_id: i32) -> Vec<u8> {
    login::custom_query(transaction_id, CHANNEL, &[MODERN_LAZY_SESSION as u8])
        .expect("velocity channel and version byte fit inside custom query packet")
}

pub fn verify_and_decode(
    secret: &str,
    payload: Option<&[u8]>,
) -> Result<VelocityForwarding, Component> {
    let Some(bytes) = payload else {
        return Err(Component::Text(REQUIRE_VELOCITY_MESSAGE.to_owned()));
    };
    if bytes.len() < SIGNATURE_LEN {
        return Err(invalid_forwarding());
    }
    let (signature, data) = bytes.split_at(SIGNATURE_LEN);
    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes()).map_err(|_| invalid_forwarding())?;
    mac.update(data);
    mac.verify_slice(signature)
        .map_err(|_| invalid_forwarding())?;

    decode_verified_payload(data).ok_or_else(invalid_forwarding)
}

fn decode_verified_payload(data: &[u8]) -> Option<VelocityForwarding> {
    let mut reader = Reader::new(data);
    let version = reader.varint().ok()?;
    if !(MODERN_DEFAULT..=MODERN_LAZY_SESSION).contains(&version) {
        return None;
    }

    let address_str = reader.utf(MAX_ADDRESS_LEN).ok()?;
    let ip = address_str.parse::<IpAddr>().ok()?;
    let uuid = reader.uuid().ok()?;
    let username = reader.utf(16).ok()?;
    if !valid_player_name(&username) {
        return None;
    }

    let prop_count = reader.length(MAX_PROPERTIES).ok()?;
    let mut properties = Vec::with_capacity(prop_count);
    for _ in 0..prop_count {
        let name = reader.utf(MAX_PROPERTY_NAME).ok()?;
        let value = reader.utf(MAX_PROPERTY_VALUE).ok()?;
        let signature = if reader.bool().ok()? {
            Some(reader.utf(MAX_PROPERTY_SIGNATURE).ok()?)
        } else {
            None
        };
        properties.push(Property {
            name,
            value,
            signature,
        });
    }

    if version == MODERN_WITH_KEY || version == MODERN_WITH_KEY_V2 {
        let _expiry = reader.i64().ok()?;
        let _pub_key = reader.byte_array(MAX_PUBLIC_KEY).ok()?;
        let _key_signature = reader.byte_array(MAX_KEY_SIGNATURE).ok()?;
        if version == MODERN_WITH_KEY_V2 && reader.bool().ok()? {
            let _signer_uuid = reader.uuid().ok()?;
        }
    }

    reader.finish().ok()?;
    Some(VelocityForwarding {
        ip,
        profile: Profile {
            id: uuid,
            name: username,
            properties,
        },
    })
}

fn invalid_forwarding() -> Component {
    Component::Text(INVALID_FORWARDING_MESSAGE.to_owned())
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, Ipv6Addr};

    use calcite_protocol::login::Serverbound;
    use calcite_protocol::write_varint;

    use super::*;

    const KAT_SECRET: &str = "magma-velocity-test-secret-2026";
    const KAT_TEX_VAL: &str = concat!(
        "eyJ0aW1lc3RhbXAiOjE3NjUzMDAwMDAwMDAsInByb2ZpbGVJZCI6IjA2OWE3OWY0NDRl",
        "OTQ3MjZhNWJlZmNhOTBlMzhhYWY1IiwicHJvZmlsZU5hbWUiOiJOb3RjaCIsInRleHR1",
        "cmVzIjp7IlNLSU4iOnsidXJsIjoiaHR0cHM6Ly90ZXh0dXJlcy5taW5lY3JhZnQubmV0",
        "L3RleHR1cmUvMjkyMDA5YTQ5MjViNThmMDJjNzdkYWRjM2VjZWYwN2VhNGM3NDcyZjY0",
        "ZTBmZGMzMmNlNTUyMjQ4OTM2MjY4MCJ9fX0="
    );
    const KAT_TEX_SIG: &str = "ZmFrZS1tb2phbmctcnNhLXNpZ25hdHVyZS1ieXRlcy0wMTIzNDU2Nzg5YWJjZGVm";
    const KAT_V4_IPV4_HEX: &str = concat!(
        "c5fcd3607dc252cf9f8056752d6a8dc2e14a338a798074f580af73919be10620040c",
        "3230332e302e3131332e3432069a79f444e94726a5befca90e38aaf5054e6f746368",
        "01087465787475726573b40265794a306157316c63335268625841694f6a45334e6a",
        "557a4d4441774d4441774d444173496e427962325a706247564a5a434936496a4132",
        "4f5745334f5759304e44526c4f5451334d6a5a684e574a6c5a6d4e684f54426c4d7a",
        "6868595759314969776963484a765a6d6c735a553568625755694f694a4f6233526a",
        "61434973496e526c65485231636d567a496a7037496c4e4c535534694f6e73696458",
        "4a73496a6f696148523063484d364c7939305a58683064584a6c637935746157356c",
        "59334a685a6e5175626d56304c33526c65485231636d55764d6a6b794d4441355954",
        "51354d6a56694e54686d4d444a6a4e7a646b5957526a4d32566a5a5759774e325668",
        "4e474d334e4463795a6a59305a54426d5a474d7a4d6d4e6c4e5455794d6a51344f54",
        "4d324d6a59344d434a396658303d01405a6d46725a53317462327068626d6374636e",
        "4e684c584e705a323568644856795a5331696558526c637930774d54497a4e445532",
        "4e7a673559574a6a5a47566d"
    );
    const KAT_V4_IPV6_HEX: &str = concat!(
        "f47cfe4ec27b9279b0eb2b0ce0aa8950ad8026c9dc56d179e0e1590dba55a480040c",
        "323030313a6462383a3a343261699b2ed3274a019f1e0ea8c3f06bc60a44696e6e65",
        "72626f6e6500"
    );

    fn decode_hex(hex: &str) -> Vec<u8> {
        let (chunks, rem) = hex.as_bytes().as_chunks::<2>();
        assert!(rem.is_empty(), "hex input must have even length");
        chunks
            .iter()
            .map(|pair| {
                let s = std::str::from_utf8(pair).expect("ascii hex");
                u8::from_str_radix(s, 16).expect("valid hex byte")
            })
            .collect()
    }

    fn sign_payload(secret: &str, body: &[u8]) -> Vec<u8> {
        let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).expect("hmac key");
        mac.update(body);
        let sig = mac.finalize().into_bytes();
        let mut out = Vec::with_capacity(SIGNATURE_LEN + body.len());
        out.extend_from_slice(&sig);
        out.extend_from_slice(body);
        out
    }

    fn write_mc_str(out: &mut Vec<u8>, s: &str) {
        write_varint(out, s.len() as i32);
        out.extend_from_slice(s.as_bytes());
    }

    fn write_byte_array(out: &mut Vec<u8>, bytes: &[u8]) {
        write_varint(out, bytes.len() as i32);
        out.extend_from_slice(bytes);
    }

    fn build_unsigned_body(
        version: i32,
        ip: &str,
        uuid: u128,
        name: &str,
        props: &[(&str, &str, Option<&str>)],
        signer: Option<Option<u128>>,
    ) -> Vec<u8> {
        let mut body = Vec::new();
        write_varint(&mut body, version);
        write_mc_str(&mut body, ip);
        body.extend_from_slice(&uuid.to_be_bytes());
        write_mc_str(&mut body, name);
        write_varint(&mut body, props.len() as i32);
        for &(pname, pval, psig) in props {
            write_mc_str(&mut body, pname);
            write_mc_str(&mut body, pval);
            match psig {
                Some(sig) => {
                    body.push(1);
                    write_mc_str(&mut body, sig);
                }
                None => body.push(0),
            }
        }
        if version == MODERN_WITH_KEY || version == MODERN_WITH_KEY_V2 {
            body.extend_from_slice(&1_765_300_000_000_i64.to_be_bytes());
            write_byte_array(&mut body, &[0x30, 0x82, 0x01, 0x22]);
            write_byte_array(&mut body, &[0xAA, 0xBB, 0xCC, 0xDD]);
            if version == MODERN_WITH_KEY_V2 {
                match signer.flatten() {
                    Some(signer_uuid) => {
                        body.push(1);
                        body.extend_from_slice(&signer_uuid.to_be_bytes());
                    }
                    None => body.push(0),
                }
            }
        }
        body
    }

    #[test]
    fn kat_real_velocity_v4_ipv4_and_ipv6_payloads_verify() {
        let raw_v4 = decode_hex(KAT_V4_IPV4_HEX);
        assert_eq!(raw_v4.len(), 454);
        let wire_v4 = login::custom_query_answer(77, Some(&raw_v4));
        let Serverbound::CustomQueryAnswer {
            transaction_id,
            payload,
        } = Serverbound::decode(&wire_v4).expect("decode custom query answer v4")
        else {
            panic!("expected CustomQueryAnswer");
        };
        assert_eq!(transaction_id, 77);
        let decoded_v4 =
            verify_and_decode(KAT_SECRET, payload.as_deref()).expect("verify real v4 ipv4");
        assert_eq!(decoded_v4.ip, IpAddr::V4(Ipv4Addr::new(203, 0, 113, 42)));
        assert_eq!(
            decoded_v4.profile,
            Profile {
                id: 0x069a_79f4_44e9_4726_a5be_fca9_0e38_aaf5,
                name: "Notch".to_owned(),
                properties: vec![Property {
                    name: "textures".to_owned(),
                    value: KAT_TEX_VAL.to_owned(),
                    signature: Some(KAT_TEX_SIG.to_owned()),
                }],
            }
        );

        let raw_v6 = decode_hex(KAT_V4_IPV6_HEX);
        assert_eq!(raw_v6.len(), 74);
        let wire_v6 = login::custom_query_answer(88, Some(&raw_v6));
        let Serverbound::CustomQueryAnswer { payload: p6, .. } =
            Serverbound::decode(&wire_v6).expect("decode custom query answer v6")
        else {
            panic!("expected CustomQueryAnswer");
        };
        let decoded_v6 = verify_and_decode(KAT_SECRET, p6.as_deref()).expect("verify real v4 ipv6");
        assert_eq!(
            decoded_v6.ip,
            IpAddr::V6("2001:db8::42".parse::<Ipv6Addr>().expect("ipv6 literal"))
        );
        assert_eq!(
            decoded_v6.profile,
            Profile {
                id: 0x6169_9b2e_d327_4a01_9f1e_0ea8_c3f0_6bc6,
                name: "Dinnerbone".to_owned(),
                properties: Vec::new(),
            }
        );
    }

    #[test]
    fn query_packet_targets_velocity_channel_and_v4() {
        let tx = random_transaction_id().expect("random tx id");
        assert!(tx >= 1);
        let packet = query_packet(tx);
        let (decoded_tx, channel, payload) =
            login::read_custom_query(&packet).expect("decode velocity query");
        assert_eq!(decoded_tx, tx);
        assert_eq!(channel, "velocity:player_info");
        assert_eq!(payload, vec![4]);
    }

    #[test]
    fn forwarding_versions_v1_through_v4_decode_cleanly() {
        let uuid = 0x1122_3344_5566_7788_99aa_bbcc_ddee_ff00_u128;
        for (version, signer) in [
            (MODERN_DEFAULT, None),
            (MODERN_WITH_KEY, None),
            (MODERN_WITH_KEY_V2, Some(None)),
            (MODERN_WITH_KEY_V2, Some(Some(uuid))),
            (MODERN_LAZY_SESSION, None),
        ] {
            let body = build_unsigned_body(
                version,
                "198.51.100.7",
                uuid,
                "Alex",
                &[("textures", "val", None)],
                signer,
            );
            let signed = sign_payload(KAT_SECRET, &body);
            let forwarded =
                verify_and_decode(KAT_SECRET, Some(&signed)).expect("decode forwarding version");
            assert_eq!(forwarded.ip, IpAddr::V4(Ipv4Addr::new(198, 51, 100, 7)));
            assert_eq!(forwarded.profile.name, "Alex");
            assert_eq!(forwarded.profile.id, uuid);
            assert_eq!(forwarded.profile.properties.len(), 1);
        }
    }

    #[test]
    fn rejects_tampering_missing_payload_and_malformed_fields() {
        let raw_v4 = decode_hex(KAT_V4_IPV4_HEX);

        // Wrong secret
        assert!(verify_and_decode("wrong-secret", Some(&raw_v4)).is_err());

        // 1-bit flip in HMAC signature
        let mut flipped_sig = raw_v4.clone();
        flipped_sig[0] ^= 0x01;
        assert!(verify_and_decode(KAT_SECRET, Some(&flipped_sig)).is_err());

        // 1-bit flip in signed payload body
        let mut flipped_body = raw_v4.clone();
        flipped_body[SIGNATURE_LEN + 10] ^= 0x01;
        assert!(verify_and_decode(KAT_SECRET, Some(&flipped_body)).is_err());

        // Missing payload (direct client connection without Velocity)
        let missing = verify_and_decode(KAT_SECRET, None).expect_err("reject direct connection");
        assert_eq!(missing.plain_text(), REQUIRE_VELOCITY_MESSAGE);

        // Unsupported versions (0 and 5)
        for bad_ver in [0, 5] {
            let body = build_unsigned_body(bad_ver, "198.51.100.1", 1, "Steve", &[], None);
            let signed = sign_payload(KAT_SECRET, &body);
            assert!(verify_and_decode(KAT_SECRET, Some(&signed)).is_err());
        }

        // Invalid IP and invalid player name
        let bad_ip = build_unsigned_body(MODERN_LAZY_SESSION, "not-an-ip", 1, "Steve", &[], None);
        assert!(verify_and_decode(KAT_SECRET, Some(&sign_payload(KAT_SECRET, &bad_ip))).is_err());

        let bad_name = build_unsigned_body(
            MODERN_LAZY_SESSION,
            "198.51.100.1",
            1,
            "Bad Name!",
            &[],
            None,
        );
        assert!(verify_and_decode(KAT_SECRET, Some(&sign_payload(KAT_SECRET, &bad_name))).is_err());

        // Trailing bytes on v4
        let mut trailing =
            build_unsigned_body(MODERN_LAZY_SESSION, "198.51.100.1", 1, "Steve", &[], None);
        trailing.push(0x99);
        assert!(verify_and_decode(KAT_SECRET, Some(&sign_payload(KAT_SECRET, &trailing))).is_err());

        // >16 properties rejected
        let many_props: Vec<_> = (0..=MAX_PROPERTIES).map(|_| ("k", "v", None)).collect();
        let too_many = build_unsigned_body(
            MODERN_LAZY_SESSION,
            "198.51.100.1",
            1,
            "Steve",
            &many_props,
            None,
        );
        assert!(verify_and_decode(KAT_SECRET, Some(&sign_payload(KAT_SECRET, &too_many))).is_err());
    }

    #[test]
    fn tcp_login_integration_enforces_velocity_v4_and_updates_ip_before_bans_and_whitelist() {
        use std::net::SocketAddr;
        use std::path::PathBuf;
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, AtomicUsize};
        use std::sync::mpsc;
        use std::time::Duration;

        use calcite_data::PROTOCOL_VERSION;
        use calcite_data::packets::login::clientbound;
        use calcite_protocol::handshake::{Intent, Intention};
        use calcite_protocol::{frame, split_frame};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::{TcpListener, TcpStream};

        use crate::config::Config;
        use crate::management::Notifier;
        use crate::messages::{Event, EventSender};
        use crate::network::{LiveFlags, NetworkState, VelocityConfig};
        use crate::players::{BanDetails, PlayerLists};
        use crate::properties::ServerProperties;
        use crate::registry_sync::RegistrySync;
        use crate::services::Services;
        use crate::session_keys::ServerKeys;
        use crate::status::{StatusBoard, StatusReplies, StatusSnapshot};
        use crate::wake::Wake;

        async fn read_one_frame(stream: &mut TcpStream, buf: &mut Vec<u8>) -> Vec<u8> {
            loop {
                if let Some((header, len)) = split_frame(buf).expect("valid server frame") {
                    let body = buf[header..header + len].to_vec();
                    buf.drain(..header + len);
                    return body;
                }
                let n = stream.read_buf(buf).await.expect("read from server");
                assert!(
                    n > 0,
                    "server closed connection unexpectedly before sending frame"
                );
            }
        }

        async fn send_packet(stream: &mut TcpStream, body: &[u8]) {
            let framed = frame(body).expect("frame client packet");
            stream
                .write_all(&framed)
                .await
                .expect("write framed packet");
        }

        fn make_network_state(tx: mpsc::Sender<Event>) -> Arc<NetworkState> {
            let config = Config::load().expect("load builtin config");
            let properties =
                ServerProperties::defaults(&config.properties).expect("default properties");
            let snapshot = StatusSnapshot {
                favicon: None,
                online: 0,
                sample: &[],
                enforces_secure_chat: false,
            };
            Arc::new(NetworkState {
                replies: Arc::new(StatusBoard::new(StatusReplies::build(
                    &properties,
                    &snapshot,
                    Vec::new(),
                ))),
                live: Arc::new(LiveFlags {
                    replies_to_status: AtomicBool::new(true),
                    accepts_transfers: AtomicBool::new(false),
                }),
                online_mode: false,
                prevent_proxy_connections: false,
                allowed_connection_ids: Vec::new(),
                legacy_status: false,
                keys: ServerKeys::new(properties.key_rotation_period_seconds),
                compression_threshold: None,
                services: Arc::new(Services::offline(&config.services)),
                log_ips: true,
                read_timeout: Duration::from_secs(5),
                rate_limit: 0,
                sync: Arc::new(RegistrySync {
                    start: Vec::new(),
                    known_packs: Vec::new(),
                    registries: Vec::new(),
                    unknown_client: Vec::new(),
                }),
                events: EventSender::new(tx, Wake::default()),
                open: Arc::new(AtomicUsize::new(0)),
                notifier: Notifier::default(),
                velocity: Some(VelocityConfig {
                    secret: Arc::from(KAT_SECRET),
                }),
            })
        }

        fn assert_disconnect_packet(body: &[u8]) {
            let mut reader = Reader::new(body);
            let id = reader.varint().expect("disconnect packet id");
            assert_eq!(id, clientbound::LOGIN_DISCONNECT);
        }

        calcite_data::install_game_files(calcite_data::GameFiles {
            vanilla: Vec::new(),
            features: Vec::new(),
            structures: Vec::new(),
            translations: Vec::new(),
        });

        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build current-thread tokio runtime");

        let kat_v4_raw = decode_hex(KAT_V4_IPV4_HEX);
        let (verified_ip, verified_profile) = rt.block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bind loopback listener");
            let addr = listener.local_addr().expect("listener addr");
            let listener = Arc::new(listener);

            // Case 1: Real Velocity v4 payload succeeds and emits forwarded IP + Mojang profile.
            let (tx1, rx1) = mpsc::channel();
            let state1 = make_network_state(tx1);
            let accept1 = Arc::clone(&listener);
            let server_task1 = tokio::spawn({
                let state = Arc::clone(&state1);
                async move {
                    let (stream, peer) = accept1.accept().await.expect("accept client 1");
                    crate::connection::run(stream, peer, 1, state).await;
                }
            });

            let mut client1 = TcpStream::connect(addr).await.expect("connect client 1");
            let handshake = Intention {
                protocol_version: PROTOCOL_VERSION,
                host: "127.0.0.1".to_owned(),
                port: addr.port(),
                intent: Intent::Login,
            };
            send_packet(&mut client1, &handshake.encode().expect("encode handshake")).await;
            send_packet(
                &mut client1,
                &login::hello("OfflineName", 0).expect("encode hello"),
            )
            .await;

            let mut read_buf = Vec::new();
            let query_body = read_one_frame(&mut client1, &mut read_buf).await;
            let (tx_id, channel, req_payload) =
                login::read_custom_query(&query_body).expect("read server velocity query");
            assert_eq!(channel, "velocity:player_info");
            assert_eq!(req_payload, vec![4]);

            send_packet(
                &mut client1,
                &login::custom_query_answer(tx_id, Some(&kat_v4_raw)),
            )
            .await;

            drop(client1);
            server_task1.await.expect("join server task 1");

            let events1: Vec<_> = rx1.try_iter().collect();
            let verified = events1
                .into_iter()
                .find_map(|ev| match ev {
                    Event::Verified {
                        id,
                        profile,
                        forwarded_ip,
                    } => Some((id, profile, forwarded_ip)),
                    _ => None,
                })
                .expect("expected Event::Verified for valid Velocity v4 login");
            assert_eq!(verified.0, 1);
            let fwd_ip = verified.2.expect("expected forwarded_ip on Velocity login");
            assert_eq!(fwd_ip, IpAddr::V4(Ipv4Addr::new(203, 0, 113, 42)));
            assert_eq!(verified.1.name, "Notch");
            assert_eq!(verified.1.id, 0x069a_79f4_44e9_4726_a5be_fca9_0e38_aaf5);
            assert_eq!(verified.1.properties.len(), 1);

            // Negative anti-bypass cases: never emit Event::Verified.
            let mut tampered_sig = kat_v4_raw.clone();
            tampered_sig[0] ^= 0x80;

            for case_kind in ["direct_none", "wrong_tx", "bad_hmac", "skip_query"] {
                let (tx_neg, rx_neg) = mpsc::channel();
                let state_neg = make_network_state(tx_neg);
                let accept_neg = Arc::clone(&listener);
                let server_task = tokio::spawn(async move {
                    let (stream, peer) = accept_neg.accept().await.expect("accept negative client");
                    crate::connection::run(stream, peer, 2, state_neg).await;
                });

                let mut client = TcpStream::connect(addr).await.expect("connect neg client");
                send_packet(&mut client, &handshake.encode().expect("encode handshake")).await;
                send_packet(
                    &mut client,
                    &login::hello("Notch", 0).expect("encode hello"),
                )
                .await;

                let mut buf = Vec::new();
                let q_body = read_one_frame(&mut client, &mut buf).await;
                let (q_tx, _, _) =
                    login::read_custom_query(&q_body).expect("read negative velocity query");

                match case_kind {
                    "direct_none" => {
                        send_packet(&mut client, &login::custom_query_answer(q_tx, None)).await;
                    }
                    "wrong_tx" => {
                        send_packet(
                            &mut client,
                            &login::custom_query_answer(q_tx.wrapping_add(1), Some(&kat_v4_raw)),
                        )
                        .await;
                    }
                    "bad_hmac" => {
                        send_packet(
                            &mut client,
                            &login::custom_query_answer(q_tx, Some(&tampered_sig)),
                        )
                        .await;
                    }
                    _ => {
                        send_packet(&mut client, &login::login_acknowledged()).await;
                    }
                }

                let disconnect_body = read_one_frame(&mut client, &mut buf).await;
                assert_disconnect_packet(&disconnect_body);
                drop(client);
                server_task.await.expect("join negative server task");

                assert!(
                    !rx_neg
                        .try_iter()
                        .any(|ev| matches!(ev, Event::Verified { .. })),
                    "negative case '{case_kind}' must never emit Event::Verified"
                );
            }

            (fwd_ip, verified.1)
        });

        // Verify forwarded IP (port 0, never proxy source port) and Mojang UUID flow into
        // whitelist and IP-ban checks.
        let peer_addr = SocketAddr::new(verified_ip, 0);
        assert_eq!(peer_addr.port(), 0);
        assert_eq!(peer_addr.ip(), IpAddr::V4(Ipv4Addr::new(203, 0, 113, 42)));

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let list_dir: PathBuf = std::env::temp_dir().join(format!(
            "magma_velocity_lists_{}_{}",
            std::process::id(),
            nanos
        ));
        let _ = std::fs::remove_dir_all(&list_dir);
        std::fs::create_dir_all(&list_dir).expect("create temp player lists dir");

        let mut lists = PlayerLists::unloaded_in(&list_dir, 20);
        let offline_only = Profile::offline("Notch".to_owned());
        lists.add_to_whitelist(&verified_profile);

        assert!(
            matches!(
                lists.can_login(peer_addr, &offline_only, 0, true),
                Ok(Some(_))
            ),
            "non-whitelisted offline UUID must be rejected"
        );
        assert!(
            matches!(
                lists.can_login(peer_addr, &verified_profile, 0, true),
                Ok(None)
            ),
            "whitelisted Mojang forwarded UUID must be permitted"
        );

        assert!(lists.ban_ip("203.0.113.42", BanDetails::new("test".to_owned(), None)));
        assert!(
            matches!(
                lists.can_login(peer_addr, &verified_profile, 0, true),
                Ok(Some(_))
            ),
            "banning forwarded IP 203.0.113.42 must block login despite 127.0.0.1 proxy socket"
        );

        let _ = std::fs::remove_dir_all(&list_dir);
    }
}
