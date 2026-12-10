use calcite_data::PROTOCOL_VERSION;
use calcite_protocol::crypto::Cipher;
use calcite_protocol::login::{self, KeyRequest};
use calcite_protocol::session_keys::{CLIENT_SIDE, KeyPair, SIGNATURE_BYTES, SessionInfo, stream_ivs};

pub struct KeyAnswer {
    pub public_key: Vec<u8>,
    pub signature: [u8; SIGNATURE_BYTES],
    pub join_id: String,
    pub cipher: Cipher,
}

impl KeyAnswer {
    pub fn packet(&self) -> Vec<u8> {
        login::key(&self.public_key, &self.signature)
    }
}

pub fn answer(request: &KeyRequest, name: &str) -> Option<KeyAnswer> {
    let pair = KeyPair::generate();
    let info = SessionInfo {
        protocol: PROTOCOL_VERSION,
        salt: request.salt,
        authenticate: request.authenticate,
    };
    let keys = pair.session_keys(info, CLIENT_SIDE, name, &request.server_id, &request.public_key)?;
    let signature = keys.integrity_digest();
    let ivs = stream_ivs(&signature);
    Some(KeyAnswer {
        public_key: pair.public().encoded().to_vec(),
        signature,
        join_id: keys.authentication_digest(),
        cipher: Cipher::new(
            &keys.inbound_key(CLIENT_SIDE),
            &ivs.server_to_client,
            &keys.outbound_key(CLIENT_SIDE),
            &ivs.client_to_server,
        ),
    })
}
