use std::fmt::Write;
use std::sync::{Arc, RwLock};

use calcite_data::{PROTOCOL_VERSION, VERSION_NAME};
use calcite_java::gson::push_string;
use calcite_java::uuid::uuid_to_string;
use calcite_protocol::{frame, legacy, status};

use crate::properties::ServerProperties;

pub struct SampleEntry {
    pub id: u128,
    pub name: String,
}

pub struct StatusBoard(RwLock<Arc<StatusReplies>>);

impl StatusBoard {
    pub fn new(replies: StatusReplies) -> StatusBoard {
        StatusBoard(RwLock::new(Arc::new(replies)))
    }

    pub fn current(&self) -> Arc<StatusReplies> {
        Arc::clone(&self.0.read().unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    pub fn replace(&self, replies: StatusReplies) {
        *self.0.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Arc::new(replies);
    }
}

pub struct StatusReplies {
    pub status: Option<Vec<u8>>,
    pub legacy_before_1_3: Vec<u8>,
    pub legacy_since_1_4: Vec<u8>,
    pub players: Vec<String>,
}

pub struct StatusSnapshot<'a> {
    pub favicon: Option<&'a str>,
    pub online: i32,
    pub sample: &'a [SampleEntry],
    pub enforces_secure_chat: bool,
}

impl StatusReplies {
    pub fn build(properties: &ServerProperties, snapshot: &StatusSnapshot, players: Vec<String>) -> StatusReplies {
        StatusReplies::with_status(properties, status_reply(properties, snapshot), players)
    }

    pub fn with_status(properties: &ServerProperties, status: Option<Vec<u8>>, players: Vec<String>) -> StatusReplies {
        let max = properties.max_players;
        let online = players.len() as i32;
        StatusReplies {
            players,
            status,
            legacy_before_1_3: legacy::response(&legacy::before_1_3_text(&properties.motd, online, max)),
            legacy_since_1_4: legacy::response(&legacy::since_1_4_text(VERSION_NAME, &properties.motd, online, max)),
        }
    }
}

fn status_reply(properties: &ServerProperties, snapshot: &StatusSnapshot) -> Option<Vec<u8>> {
    let max = properties.max_players;
    let mut json = String::from("{\"description\":");
    push_string(&mut json, &properties.motd, false);
    write!(json, ",\"players\":{{\"max\":{max},\"online\":{}", snapshot.online).expect("String writes never fail");
    push_sample(&mut json, snapshot.sample);
    json.push('}');
    json.push_str(",\"version\":{\"name\":");
    push_string(&mut json, VERSION_NAME, false);
    write!(json, ",\"protocol\":{PROTOCOL_VERSION}}}").expect("String writes never fail");
    if let Some(favicon) = snapshot.favicon {
        json.push_str(",\"favicon\":");
        push_string(&mut json, favicon, false);
    }
    if snapshot.enforces_secure_chat {
        json.push_str(",\"enforcesSecureChat\":true");
    }
    if !properties.status_contact_details.is_empty() {
        json.push_str(",\"contact\":");
        push_string(&mut json, &properties.status_contact_details, false);
    }
    json.push('}');
    status::status_response(&json).and_then(|body| frame(&body)).ok()
}

fn push_sample(json: &mut String, sample: &[SampleEntry]) {
    if sample.is_empty() {
        return;
    }
    json.push_str(",\"sample\":[");
    for (index, entry) in sample.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("{\"id\":");
        push_string(json, &uuid_to_string(entry.id), false);
        json.push_str(",\"name\":");
        push_string(json, &entry.name, false);
        json.push('}');
    }
    json.push(']');
}
