use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use calcite_protocol::session_keys::KeyPair;

pub struct ServerKeys {
    rotation: Duration,
    current: Mutex<(Arc<KeyPair>, Instant)>,
}

pub struct Exchange {
    pub pair: Arc<KeyPair>,
    pub salt: i64,
}

impl ServerKeys {
    pub fn new(rotation_seconds: i32) -> ServerKeys {
        let rotation = Duration::from_millis(u64::try_from(i64::from(rotation_seconds) * 1000).unwrap_or(0));
        ServerKeys {
            rotation,
            current: Mutex::new((Arc::new(KeyPair::generate()), Instant::now())),
        }
    }

    pub fn exchange(&self) -> Exchange {
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        if self.rotation.is_zero() || current.1.elapsed() > self.rotation {
            *current = (Arc::new(KeyPair::generate()), Instant::now());
        }
        let mut salt = [0u8; 8];
        getrandom::fill(&mut salt).expect("the system random source works");
        Exchange {
            pair: Arc::clone(&current.0),
            salt: i64::from_ne_bytes(salt),
        }
    }
}
