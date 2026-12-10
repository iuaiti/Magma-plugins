use std::cmp::Ordering;
use std::fmt;

use calcite_codec::json;
use calcite_java::json::JsonElement;

use super::config::PACKS;

const OLDEST_MULTI_VERSION: i32 = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PackFormat {
    major: i32,
    minor: i32,
}

impl PackFormat {
    pub fn current() -> PackFormat {
        let [major, minor] = calcite_data::DATA_PACK_FORMAT;
        PackFormat { major, minor }
    }

    fn of(major: i32) -> PackFormat {
        PackFormat { major, minor: 0 }
    }
}

impl fmt::Display for PackFormat {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.minor == i32::MAX {
            write!(formatter, "{}.*", self.major)
        } else {
            write!(formatter, "{}.{}", self.major, self.minor)
        }
    }
}

pub type Range = (PackFormat, PackFormat);

pub fn contains(range: Range, format: PackFormat) -> bool {
    range.0 <= format && format <= range.1
}

pub fn compatible(range: Range) -> bool {
    range.0.major != i32::MAX && contains(range, PackFormat::current())
}

#[derive(Default)]
pub struct Declared {
    pub min: Option<PackFormat>,
    pub max: Option<PackFormat>,
    pub format: Option<i32>,
    pub supported: Option<(i32, i32)>,
}

pub fn non_negative(value: &JsonElement) -> Result<i32, String> {
    let number = int(value)?;
    if number < 0 {
        return Err(format!("Value must be non-negative: {number}"));
    }
    Ok(number)
}

pub fn int(value: &JsonElement) -> Result<i32, String> {
    json::int(value).into_result()
}

pub fn pack_format(value: &JsonElement, default_minor: i32) -> Result<PackFormat, String> {
    match value {
        JsonElement::Array(items) => {
            if items.is_empty() || items.len() > 256 {
                return Err(format!("List must have between 1 and 256 elements: {value}"));
            }
            let major = non_negative(&items[0])?;
            let minor = match items.get(1) {
                Some(minor) => non_negative(minor)?,
                None => default_minor,
            };
            for item in items.iter().skip(2) {
                non_negative(item)?;
            }
            Ok(PackFormat { major, minor })
        }
        other => Ok(PackFormat {
            major: non_negative(other)?,
            minor: default_minor,
        }),
    }
}

pub fn int_range(value: &JsonElement) -> Result<(i32, i32), String> {
    let range = match value {
        JsonElement::Array(items) if items.len() == 2 => (int(&items[0])?, int(&items[1])?),
        JsonElement::Array(items) => return Err(format!("Input is not a list of 2 elements: {}", items.len())),
        JsonElement::Object(fields) => {
            let field = |name: &str| json::get(fields, name).ok_or_else(|| format!("No key {name} in MapLike[{value}]")).and_then(int);
            (field("min_inclusive")?, field("max_inclusive")?)
        }
        other => {
            let point = int(other)?;
            (point, point)
        }
    };
    if range.1 < range.0 {
        return Err(format!("Range: max_inclusive {} below min_inclusive {}", range.1, range.0));
    }
    Ok(range)
}

impl Declared {
    pub fn effective_min_major(&self) -> i32 {
        match (self.min, self.supported) {
            (Some(min), Some(supported)) => min.major.min(supported.0),
            (Some(min), None) => min.major,
            (None, Some(supported)) => supported.0,
            (None, None) => i32::MAX,
        }
    }

    pub fn is_blank(&self) -> bool {
        self.min.is_none() && self.max.is_none() && self.supported.is_none()
    }

    pub fn validate(&self, has_format_field: bool, require_old: bool, context: &str, old_field: &str) -> Result<Range, String> {
        let last = PACKS.last_pre_minor_format;
        if self.min.is_some() != self.max.is_some() {
            return Err(format!("{context} missing field, must declare both min_format and max_format"));
        }
        if require_old && self.supported.is_none() {
            return Err(format!(
                "{context} missing required field {old_field}, must be present in all overlays for any overlays to work across game versions"
            ));
        }
        if let (Some(min), Some(max)) = (self.min, self.max) {
            return self.validate_new(min, max, has_format_field, require_old, context, old_field);
        }
        if let Some(supported) = self.supported {
            return self.validate_old(supported, has_format_field, context);
        }
        match self.format {
            Some(format) if has_format_field && format > last => Err(format!(
                "{context} declares support for version newer than {last}, but is missing mandatory fields min_format and max_format"
            )),
            Some(format) if has_format_field => Ok((PackFormat::of(format), PackFormat::of(format))),
            _ => Err(format!("{context} could not be parsed, missing format version information")),
        }
    }

    fn validate_new(
        &self,
        min: PackFormat,
        max: PackFormat,
        has_format_field: bool,
        require_old: bool,
        context: &str,
        old_field: &str,
    ) -> Result<Range, String> {
        let last = PACKS.last_pre_minor_format;
        if min.cmp(&max) == Ordering::Greater {
            return Err(format!("{context} min_format ({min}) is greater than max_format ({max})"));
        }
        if min.major > last && !require_old {
            if self.supported.is_some() {
                return Err(format!(
                    "{context} key {old_field} is deprecated starting from pack format {}. Remove {old_field} from your pack.mcmeta.",
                    last + 1
                ));
            }
            if has_format_field && let Some(error) = self.check_main_format(min.major, max.major) {
                return Err(error);
            }
            return Ok((min, max));
        }
        let Some(supported) = self.supported else {
            return Err(format!(
                "{context} declares support for format {}, but game versions supporting formats {OLDEST_MULTI_VERSION} to {last} require a {old_field} field. Add \"{old_field}\": [{}, {last}] or require a version greater or equal to {}.0.",
                min.major,
                min.major,
                last + 1
            ));
        };
        if supported.0 != min.major {
            return Err(format!(
                "{context} version declaration mismatch between {old_field} (from {}) and min_format ({min})",
                supported.0
            ));
        }
        if supported.1 != max.major && supported.1 != last {
            return Err(format!(
                "{context} version declaration mismatch between {old_field} (up to {}) and max_format ({max})",
                supported.1
            ));
        }
        if has_format_field {
            if self.format.is_none() {
                return Err(missing_main_format(context, min.major));
            }
            if let Some(error) = self.check_main_format(min.major, max.major) {
                return Err(error);
            }
        }
        Ok((min, max))
    }

    fn validate_old(&self, supported: (i32, i32), has_format_field: bool, context: &str) -> Result<Range, String> {
        let last = PACKS.last_pre_minor_format;
        let (min, max) = supported;
        if max > last {
            return Err(format!(
                "{context} declares support for version newer than {last}, but is missing mandatory fields min_format and max_format"
            ));
        }
        if has_format_field {
            if self.format.is_none() {
                return Err(missing_main_format(context, min));
            }
            if let Some(error) = self.check_main_format(min, max) {
                return Err(error);
            }
        }
        Ok((PackFormat::of(min), PackFormat::of(max)))
    }

    fn check_main_format(&self, min: i32, max: i32) -> Option<String> {
        let format = self.format?;
        if format < min || format > max {
            return Some(format!(
                "Pack declared support for versions {min} to {max} but declared main format is {format}"
            ));
        }
        (format < OLDEST_MULTI_VERSION).then(|| {
            "Multi-version packs cannot support minimum version of less than 15, since this will leave versions in range unable to load pack."
                .to_owned()
        })
    }
}

fn missing_main_format(context: &str, min: i32) -> String {
    let last = PACKS.last_pre_minor_format;
    format!(
        "{context} declares support for formats up to {last}, but game versions supporting formats {OLDEST_MULTI_VERSION} to {last} require a pack_format field. Add \"pack_format\": {min} or require a version greater or equal to {}.0.",
        last + 1
    )
}
