#![forbid(unsafe_code)]
#![deny(clippy::all)]

use wasmtime::Engine;
use wasmtime::component::types::ComponentItem;
use wasmtime::component::{Component, Type};

pub(crate) const PLAYER_INTERFACE: &str = "pumpkin:plugin/player@0.1.0";

// Tiny binary fixtures avoid enabling Wasmtime's optional WAT parser for tests.
#[derive(Default)]
pub(crate) struct Types {
    declarations: Vec<u8>,
    count: usize,
    next_type: u8,
}

fn integer(bytes: &mut Vec<u8>, mut value: usize) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        bytes.push(byte | if value == 0 { 0 } else { 0x80 });
        if value == 0 {
            break;
        }
    }
}

fn name(bytes: &mut Vec<u8>, value: &str) {
    integer(bytes, value.len());
    bytes.extend_from_slice(value.as_bytes());
}

impl Types {
    pub(crate) fn resource(&mut self, resource: &str) -> u8 {
        self.declarations.extend_from_slice(&[4, 0]);
        name(&mut self.declarations, resource);
        self.declarations.extend_from_slice(&[3, 1]); // type (sub resource)
        self.count += 1;
        let index = self.next_type;
        self.next_type += 1;
        index
    }

    pub(crate) fn anonymous(&mut self, encoding: &[u8]) -> u8 {
        self.declarations.push(1);
        self.declarations.extend_from_slice(encoding);
        self.count += 1;
        let index = self.next_type;
        self.next_type += 1;
        index
    }

    pub(crate) fn define(&mut self, type_name: &str, encoding: &[u8]) -> u8 {
        let index = self.anonymous(encoding);
        self.declarations.extend_from_slice(&[4, 0]);
        name(&mut self.declarations, type_name);
        self.declarations.extend_from_slice(&[3, 0, index]);
        self.count += 1;
        self.next_type += 1; // Exporting a named type adds an equality alias.
        self.next_type - 1
    }

    pub(crate) fn record(&mut self, type_name: &str, fields: &[(&str, u8)]) -> u8 {
        let mut encoding = vec![0x72];
        integer(&mut encoding, fields.len());
        for (field, ty) in fields {
            name(&mut encoding, field);
            encoding.push(*ty);
        }
        self.define(type_name, &encoding)
    }

    pub(crate) fn variant(&mut self, type_name: &str, cases: &[(&str, Option<u8>)]) -> u8 {
        let mut encoding = vec![0x71];
        integer(&mut encoding, cases.len());
        for (case, ty) in cases {
            name(&mut encoding, case);
            match ty {
                Some(ty) => encoding.extend_from_slice(&[1, *ty]),
                None => encoding.push(0),
            }
            encoding.push(0); // No refinement.
        }
        self.define(type_name, &encoding)
    }

    pub(crate) fn function(&mut self, function: &str, params: &[(&str, u8)], result: Option<u8>) {
        self.declarations.push(1);
        self.declarations.push(0x40);
        integer(&mut self.declarations, params.len());
        for (param, ty) in params {
            name(&mut self.declarations, param);
            self.declarations.push(*ty);
        }
        match result {
            Some(ty) => self.declarations.extend_from_slice(&[0, ty]),
            None => self.declarations.extend_from_slice(&[1, 0]),
        }
        self.declarations.extend_from_slice(&[4, 0]);
        name(&mut self.declarations, function);
        self.declarations.extend_from_slice(&[1, self.next_type]);
        self.next_type += 1;
        self.count += 2;
    }

    pub(crate) fn component(self, engine: &Engine) -> Component {
        assert!(
            self.next_type < 64,
            "fixture type indices must fit signed LEB128"
        );
        let mut types = vec![1, 0x42]; // One component instance type.
        integer(&mut types, self.count);
        types.extend(self.declarations);
        let mut bytes = b"\0asm\x0d\0\x01\0".to_vec();
        bytes.push(7);
        integer(&mut bytes, types.len());
        bytes.extend(types);
        let mut imports = vec![1, 0];
        name(&mut imports, PLAYER_INTERFACE);
        imports.extend_from_slice(&[5, 0]);
        bytes.push(10);
        integer(&mut bytes, imports.len());
        bytes.extend(imports);
        Component::new(engine, &bytes).expect("valid reflected component fixture")
    }
}

pub(crate) fn parameter_type(
    engine: &Engine,
    component: &Component,
    function: &str,
    index: usize,
) -> Type {
    let ComponentItem::ComponentInstance(instance) = component
        .component_type()
        .get_import(engine, PLAYER_INTERFACE)
        .expect("player import")
        .ty
    else {
        panic!("expected player instance");
    };
    let ComponentItem::ComponentFunc(function) = instance
        .get_export(engine, function)
        .expect("function export")
        .ty
    else {
        panic!("expected function type");
    };
    function.params().nth(index).expect("parameter type").1
}
