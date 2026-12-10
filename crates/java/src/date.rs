use jiff::fmt::strtime;
use jiff::tz::TimeZone;
use jiff::{Timestamp, Zoned};

use crate::java_calendar::{Civil, civil, proleptic_civil};
use crate::java_zone::{JavaZone, Offsets};
use crate::lenient_date::{ZoneText, parse_stored};

const MILLIS_PER_SECOND: i64 = 1000;
const MILLIS_PER_MINUTE: i64 = 60_000;
const NANOS_PER_MILLI: i64 = 1_000_000;
const NANOS_PER_SECOND: i64 = 1_000_000_000;
const ISO_YEAR_DIGITS: i64 = 9999;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct JavaDate(pub i64);

impl JavaDate {
    pub fn now() -> JavaDate {
        JavaDate::of(Timestamp::now())
    }

    pub fn of(time: Timestamp) -> JavaDate {
        JavaDate(time.as_second().saturating_mul(MILLIS_PER_SECOND) + i64::from(time.subsec_nanosecond()).div_euclid(NANOS_PER_MILLI))
    }

    pub fn millis(self) -> i64 {
        self.0
    }

    pub fn timestamp(self) -> Option<Timestamp> {
        Timestamp::from_millisecond(self.0).ok()
    }

    pub fn parse_iso(text: &str) -> Option<JavaDate> {
        text.parse::<Timestamp>().ok().map(JavaDate::of)
    }

    pub fn format_iso(self) -> String {
        JavaInstant::of_date(self).iso()
    }
}

pub fn date_to_string(time: &Zoned) -> String {
    strtime::format("%a %b %d %H:%M:%S %Z %Y", time).unwrap_or_default()
}

pub fn stored_date_at(millis: i64) -> String {
    let time = Timestamp::from_millisecond(millis).unwrap_or(Timestamp::UNIX_EPOCH);
    strtime::format("%Y-%m-%d %H:%M:%S %z", &time.to_zoned(crate::time_zone::default_zone())).unwrap_or_default()
}

pub fn parse_stored_date(text: &str) -> Option<Timestamp> {
    strtime::parse("%Y-%m-%d %H:%M:%S %z", text)
        .ok()?
        .to_timestamp()
        .ok()
}

pub fn check_zone_names() -> Result<(), String> {
    crate::zone_names::check()
}

#[derive(Clone)]
pub struct ListDateFormat {
    zone: JavaZone,
    default_row: Option<usize>,
}

impl Default for ListDateFormat {
    fn default() -> ListDateFormat {
        ListDateFormat::in_zone(crate::time_zone::default_zone())
    }
}

impl ListDateFormat {
    pub fn in_zone(rules: TimeZone) -> ListDateFormat {
        let zone = JavaZone::of(rules);
        ListDateFormat { default_row: zone.row, zone }
    }

    pub fn parse(&mut self, text: &str) -> Option<JavaDate> {
        let parsed = parse_stored(text, [self.zone.row, self.default_row])?;
        let millis = match parsed.zone {
            ZoneText::Offset(offset) => parsed.wall.wrapping_sub(offset),
            ZoneText::Named(found) => {
                let zone = JavaZone::of_row(found.row)?;
                let row = zone.row()?;
                let saving = if found.index >= 3 { row.dst_millis } else { 0 };
                let Offsets { raw, dst } = zone.offsets_by_wall(parsed.wall);
                let ruled = row.same_name_both_ways(found.index) || (found.index >= 3 && saving == 0);
                let millis = parsed.wall.wrapping_sub(raw.wrapping_add(if ruled { dst } else { saving }));
                self.zone = zone;
                millis
            }
        };
        Some(JavaDate(millis))
    }

    pub fn zone_id(&self) -> String {
        match self.zone.row() {
            Some(row) => row.id.clone(),
            None => self.zone.rules_name(),
        }
    }

    pub fn format(&self, date: JavaDate) -> String {
        let total = total_offset(&self.zone, date);
        let time = civil(date.0, total);
        format!("{} {}", date_and_time(&time, " "), numeric_zone(total))
    }
}

pub fn ban_date(date: JavaDate) -> String {
    let zone = JavaZone::of(crate::time_zone::default_zone());
    let offsets = zone.offsets_at(date.0);
    let total = offsets.raw + offsets.dst;
    let time = civil(date.0, total);
    let name = match zone.row() {
        Some(row) => row.name(if offsets.dst != 0 { 4 } else { 2 }),
        None => gmt_name(total),
    };
    format!("{} {name}", date_and_time(&time, " at "))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct JavaInstant {
    seconds: i64,
    nanos: i64,
}

impl JavaInstant {
    pub fn of(time: Timestamp) -> JavaInstant {
        let nanos = i64::from(time.subsec_nanosecond());
        JavaInstant { seconds: time.as_second() + nanos.div_euclid(NANOS_PER_SECOND), nanos: nanos.rem_euclid(NANOS_PER_SECOND) }
    }

    pub fn of_date(date: JavaDate) -> JavaInstant {
        JavaInstant { seconds: date.0.div_euclid(MILLIS_PER_SECOND), nanos: date.0.rem_euclid(MILLIS_PER_SECOND) * NANOS_PER_MILLI }
    }

    pub fn date(self) -> JavaDate {
        JavaDate(self.seconds.wrapping_mul(MILLIS_PER_SECOND).wrapping_add(self.nanos / NANOS_PER_MILLI))
    }

    pub fn truncated_to_millis(self) -> JavaInstant {
        JavaInstant::of_date(self.date())
    }

    pub fn java_hash(self) -> i32 {
        let seconds = self.seconds;
        ((seconds ^ ((seconds as u64) >> 32) as i64) as i32).wrapping_add(51i32.wrapping_mul(self.nanos as i32))
    }

    pub fn iso(self) -> String {
        let time = proleptic_civil(self.seconds);
        let year = if time.year > ISO_YEAR_DIGITS {
            format!("+{}", time.year)
        } else if time.year < 0 {
            format!("-{:04}", -time.year)
        } else {
            format!("{:04}", time.year)
        };
        let fraction = if self.nanos == 0 {
            String::new()
        } else if self.nanos % NANOS_PER_MILLI == 0 {
            format!(".{:03}", self.nanos / NANOS_PER_MILLI)
        } else if self.nanos % 1000 == 0 {
            format!(".{:06}", self.nanos / 1000)
        } else {
            format!(".{:09}", self.nanos)
        };
        format!("{year}-{:02}-{:02}T{:02}:{:02}:{:02}{fraction}Z", time.month, time.day, time.hour, time.minute, time.second)
    }
}

fn total_offset(zone: &JavaZone, date: JavaDate) -> i64 {
    let offsets = zone.offsets_at(date.0);
    offsets.raw + offsets.dst
}

fn date_and_time(time: &Civil, separator: &str) -> String {
    format!(
        "{:04}-{:02}-{:02}{separator}{:02}:{:02}:{:02}",
        time.year_of_era(),
        time.month,
        time.day,
        time.hour,
        time.minute,
        time.second
    )
}

fn numeric_zone(total: i64) -> String {
    let minutes = total / MILLIS_PER_MINUTE;
    let sign = if minutes < 0 { '-' } else { '+' };
    let minutes = minutes.abs();
    format!("{sign}{:04}", minutes / 60 * 100 + minutes % 60)
}

fn gmt_name(total: i64) -> String {
    let minutes = (total / MILLIS_PER_MINUTE).abs();
    let sign = if total < 0 { '-' } else { '+' };
    if minutes == 0 {
        return "GMT".to_owned();
    }
    format!("GMT{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}
