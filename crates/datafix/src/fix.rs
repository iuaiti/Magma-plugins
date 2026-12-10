use std::sync::OnceLock;

use calcite_nbt::Tag;

use crate::id::namespaced;
use crate::layout::{Schema, Ty, schema};
use crate::tag::{get, text};
use crate::walk::walk;

pub type FixFn = fn(&mut Cx);

pub struct Cx<'a> {
    pub key: u32,
    root: Ty,
    data: &'a mut Tag,
    refusal: Option<&'static str>,
}

impl<'a> Cx<'a> {
    pub fn new(key: u32, root: Ty, data: &'a mut Tag) -> Cx<'a> {
        Cx { key, root, data, refusal: None }
    }

    pub fn refuse(&mut self, exception: &'static str) {
        self.refusal = Some(exception);
    }

    pub fn refusal(&self) -> Option<&'static str> {
        self.refusal
    }

    pub fn input(&self) -> &'static Schema {
        schema(self.key - 1)
    }

    pub fn output(&self) -> &'static Schema {
        schema(self.key)
    }

    pub fn each(&mut self, ty: Ty, mut f: impl FnMut(&mut Tag)) {
        walk(self.input(), self.root, self.data, ty, &mut f);
    }

    pub fn each_out(&mut self, ty: Ty, mut f: impl FnMut(&mut Tag)) {
        walk(self.output(), self.root, self.data, ty, &mut f);
    }

    pub fn rename(&mut self, ty: Ty, rename: impl Fn(&str) -> Option<&'static str>) {
        self.each(ty, |name| rename_string(name, &rename));
    }

    pub fn rename_out(&mut self, ty: Ty, rename: impl Fn(&str) -> Option<&'static str>) {
        self.each_out(ty, |name| rename_string(name, &rename));
    }

    pub fn items(&mut self, id: &str, mut f: impl FnMut(&mut Tag)) {
        self.each(Ty::ItemStack, |stack| {
            if text(get(stack, "id")) == Some(id) {
                f(stack);
            }
        });
    }

    pub fn entity(&mut self, id: &str, mut f: impl FnMut(&mut Tag)) {
        self.each(Ty::Entity, |entity| {
            if has_id(entity, id) {
                f(entity);
            }
        });
    }

    pub fn block_entity(&mut self, id: &str, mut f: impl FnMut(&mut Tag)) {
        self.each(Ty::BlockEntity, |block_entity| {
            if has_id(block_entity, id) {
                f(block_entity);
            }
        });
    }
}

pub fn has_id(tag: &Tag, id: &str) -> bool {
    text(get(tag, "id")).is_some_and(|own| namespaced(own) == id)
}

pub fn fixes() -> &'static [(u32, FixFn)] {
    static FIXES: OnceLock<Vec<(u32, FixFn)>> = OnceLock::new();
    FIXES.get_or_init(|| {
        let mut out = Vec::new();
        crate::fixes::register(&mut out);
        out.sort_by_key(|(key, _)| *key);
        out
    })
}

fn rename_string(name: &mut Tag, rename: &impl Fn(&str) -> Option<&'static str>) {
    if let Tag::String(id) = name
        && let Some(new) = rename(id)
    {
        *id = new.to_owned();
    }
}
