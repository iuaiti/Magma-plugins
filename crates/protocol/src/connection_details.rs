const QUERY_START: char = '?';
const QUERY_SEPARATOR: char = '&';
const KEY_VALUE_SEPARATOR: char = '=';
pub const KEY_ID: &str = "_id";

#[derive(Debug, PartialEq, Eq)]
pub struct MalformedQuery;

pub fn query_property(host: &str, key: &str) -> Result<Option<String>, MalformedQuery> {
    let Some((_, query)) = host.split_once(QUERY_START) else {
        return Ok(None);
    };
    if query.is_empty() {
        return Ok(None);
    }
    let mut found = None;
    for property in query.split(QUERY_SEPARATOR) {
        let (name, value) = match property.split_once(KEY_VALUE_SEPARATOR) {
            Some((name, value)) => (url_decode(name)?, url_decode(value)?),
            None => (url_decode(property)?, String::new()),
        };
        if name == key {
            found = Some(value);
        }
    }
    Ok(found)
}

fn url_decode(text: &str) -> Result<String, MalformedQuery> {
    let chars: Vec<char> = text.chars().collect();
    let mut decoded = String::with_capacity(text.len());
    let mut index = 0;
    while index < chars.len() {
        match chars[index] {
            '+' => {
                decoded.push(' ');
                index += 1;
            }
            '%' => {
                let mut bytes = Vec::new();
                while index + 2 < chars.len() && chars[index] == '%' {
                    bytes.push(java_hex_byte(chars[index + 1], chars[index + 2])?);
                    index += 3;
                }
                if index < chars.len() && chars[index] == '%' {
                    return Err(MalformedQuery);
                }
                decoded.push_str(&String::from_utf8_lossy(&bytes));
            }
            other => {
                decoded.push(other);
                index += 1;
            }
        }
    }
    Ok(decoded)
}

fn java_hex_byte(first: char, second: char) -> Result<u8, MalformedQuery> {
    let value = match first {
        '+' => hex_digit(second)?,
        '-' => -hex_digit(second)?,
        _ => hex_digit(first)? * 16 + hex_digit(second)?,
    };
    u8::try_from(value).map_err(|_| MalformedQuery)
}

fn hex_digit(digit: char) -> Result<i32, MalformedQuery> {
    let ascii = match digit {
        '\u{FF10}'..='\u{FF19}' => char::from_u32(u32::from(digit) - 0xFF10 + u32::from('0')),
        '\u{FF21}'..='\u{FF26}' => char::from_u32(u32::from(digit) - 0xFF21 + u32::from('A')),
        '\u{FF41}'..='\u{FF46}' => char::from_u32(u32::from(digit) - 0xFF41 + u32::from('a')),
        _ => Some(digit),
    };
    ascii.and_then(|ascii| ascii.to_digit(16)).map(|value| value as i32).ok_or(MalformedQuery)
}
