use aes::Aes128;
use aes::cipher::generic_array::GenericArray;
use aes::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit};

pub struct Cipher {
    encryptor: cfb8::Encryptor<Aes128>,
    decryptor: cfb8::Decryptor<Aes128>,
}

impl Cipher {
    pub fn new(inbound_key: &[u8; 16], inbound_iv: &[u8; 16], outbound_key: &[u8; 16], outbound_iv: &[u8; 16]) -> Cipher {
        Cipher {
            encryptor: cfb8::Encryptor::new(outbound_key.into(), outbound_iv.into()),
            decryptor: cfb8::Decryptor::new(inbound_key.into(), inbound_iv.into()),
        }
    }

    pub fn encrypt(&mut self, bytes: &mut [u8]) {
        for byte in bytes {
            self.encryptor
                .encrypt_block_mut(GenericArray::from_mut_slice(std::slice::from_mut(byte)));
        }
    }

    pub fn decrypt(&mut self, bytes: &mut [u8]) {
        for byte in bytes {
            self.decryptor
                .decrypt_block_mut(GenericArray::from_mut_slice(std::slice::from_mut(byte)));
        }
    }
}
