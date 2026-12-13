#![forbid(unsafe_code)]
#![deny(clippy::all)]

use super::test_support::{Types, parameter_type};
use super::*;
use crate::plugin::{IpcRouter, host_player};
use wasmtime::{Engine, Store};

fn old_packet_type(engine: &Engine, fields: &[(&str, u8)]) -> Type {
    let mut types = Types::default();
    let bytes = types.define("bytes", &[0x70, 0x7d]);
    let fields = fields
        .iter()
        .map(|(name, ty)| (*name, if *ty == 0 { bytes } else { *ty }))
        .collect::<Vec<_>>();
    let payload = types.record("custom-payload", &fields);
    let packet = types.variant(
        "packet",
        &[("unknown", None), ("c-custom-payload", Some(payload))],
    );
    types.function("inspect", &[("packet", packet)], None);
    let component = types.component(engine);
    parameter_type(engine, &component, "inspect", 0)
}

#[test]
fn reflected_old_guest_matches_names_and_rejects_missing_case_or_record_mismatch() {
    let engine = Engine::default();
    let packet = ClientboundPacket::CCustomPayload(CCustomPayload {
        channel: "test:channel".to_owned(),
        data: vec![1, 2, 3],
    });
    let ty = old_packet_type(&engine, &[("data", 0), ("channel", 0x73)]);
    let value = clientbound_to_guest_val(&packet, &ty).expect("old guest supports custom packet");
    let Val::Variant(case, Some(payload)) = &value else {
        panic!("expected custom packet");
    };
    assert_eq!(case, "c-custom-payload");
    let Val::Record(fields) = &**payload else {
        panic!("expected custom payload record");
    };
    assert_eq!(
        fields
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["data", "channel"]
    );
    assert_eq!(
        clientbound_to_val(&clientbound_from_val(&value).expect("name-based lift")),
        clientbound_to_val(&packet)
    );
    let malformed = Val::Variant(
        "c-custom-payload".to_owned(),
        Some(Box::new(Val::Record(vec![
            ("channel".to_owned(), Val::String("test:channel".to_owned())),
            ("renamed-data".to_owned(), Val::List(vec![])),
        ]))),
    );
    assert!(
        clientbound_from_val(&malformed).is_none(),
        "mismatched named shapes are rejected"
    );
    assert!(clientbound_from_val(&Val::Variant("future-packet".to_owned(), None)).is_none());
    assert!(
        clientbound_to_guest_val(
            &ClientboundPacket::CKeepAlive(CKeepAlive { keep_alive_id: 42 }),
            &ty
        )
        .is_none()
    );
    for fields in [
        vec![("channel", 0x73)],
        vec![("channel", 0x73), ("renamed-data", 0)],
        vec![("channel", 0x79), ("data", 0)],
        vec![("channel", 0x73), ("data", 0x73)],
    ] {
        assert!(clientbound_to_guest_val(&packet, &old_packet_type(&engine, &fields)).is_none());
    }
}

#[test]
fn reflected_none_and_empty_list_still_validate_nested_types() {
    let engine = Engine::default();
    let mut types = Types::default();
    let wrong_option = types.define("optional-number", &[0x6b, 0x79]);
    let wrong_list = types.define("numbers", &[0x70, 0x79]);
    types.function(
        "inspect",
        &[("optional", wrong_option), ("list", wrong_list)],
        None,
    );
    let component = types.component(&engine);
    assert!(
        Option::<String>::None
            .to_guest_val(&parameter_type(&engine, &component, "inspect", 0))
            .is_none()
    );
    assert!(
        Vec::<String>::new()
            .to_guest_val(&parameter_type(&engine, &component, "inspect", 1))
            .is_none()
    );
}

#[test]
fn older_send_packet_guest_instantiates_after_dynamic_override() {
    let engine = Engine::default();
    let mut types = Types::default();
    let player = types.resource("java-player");
    let borrowed = types.anonymous(&[0x68, player]);
    let bytes = types.define("bytes", &[0x70, 0x7d]);
    let payload = types.record("custom-payload", &[("data", bytes), ("channel", 0x73)]);
    let packet = types.variant(
        "java-packet",
        &[("unknown", None), ("c-custom-payload", Some(payload))],
    );
    types.function(
        "[method]java-player.send-packet",
        &[("self", borrowed), ("packet", packet)],
        None,
    );
    let component = types.component(&engine);
    let mut linker = Linker::<PluginState>::new(&engine);
    host_player::register_player(&mut linker).expect("generated player linker");
    assert!(
        linker.instantiate_pre(&component).is_err(),
        "typed registration must expose the old variant mismatch"
    );
    register_send_packet(&mut linker).expect("dynamic send registration");
    let state = PluginState::new(
        "old-packet-guest".to_owned(),
        None,
        Default::default(),
        false,
        IpcRouter::default(),
        None,
    )
    .expect("plugin state");
    let mut store = Store::new(&engine, state);
    linker
        .instantiate(&mut store, &component)
        .expect("older guest imports must instantiate");
}
