use crate::registries;
use crate::schema::Schema;

pub fn schema(schema: &'static Schema, visited: &mut Vec<*const Schema>) -> Result<(), String> {
    let pointer: *const Schema = schema;
    if visited.contains(&pointer) {
        return Ok(());
    }
    visited.push(pointer);
    match schema {
        Schema::Reference { registry, .. } | Schema::HolderSet { registry } => known(registry),
        Schema::Holder { registry, inline } => {
            known(registry)?;
            self::schema(inline, visited)
        }
        Schema::List(shape) | Schema::CompactList(shape) => self::schema(shape.element, visited),
        Schema::Map { key, value } => {
            self::schema(key, visited)?;
            self::schema(value, visited)
        }
        Schema::Record(fields) => {
            for field in *fields {
                self::schema(field.schema, visited)?;
            }
            Ok(())
        }
        Schema::Either { first, second, .. } => {
            self::schema(first, visited)?;
            self::schema(second, visited)
        }
        Schema::Legacy { legacy, inner } => {
            self::schema(legacy, visited)?;
            self::schema(inner, visited)
        }
        Schema::Checked { inner, .. } | Schema::Lift { inner, .. } => self::schema(inner, visited),
        Schema::Dispatch { cases, .. } => {
            for case in *cases {
                self::schema(case.body, visited)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn known(registry: &str) -> Result<(), String> {
    if registries::exists(registry) {
        Ok(())
    } else {
        Err(format!("registry {registry} is unknown"))
    }
}
