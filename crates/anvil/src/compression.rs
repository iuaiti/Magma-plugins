use std::cell::RefCell;
use std::io::{self, Read, Write};

use flate2::Compression as Level;
use flate2::read::{GzDecoder, ZlibDecoder};
use flate2::write::GzEncoder;
use libdeflater::{CompressionLvl, Compressor};

use crate::lz4;

pub const DEFAULT_DEFLATE_LEVEL: u8 = 6;
const DEFLATE_LEVELS: usize = 13;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compression {
    Gzip,
    Deflate,
    None,
    Lz4,
}

impl Compression {
    pub fn id(self) -> u8 {
        match self {
            Compression::Gzip => 1,
            Compression::Deflate => 2,
            Compression::None => 3,
            Compression::Lz4 => 4,
        }
    }

    pub fn from_id(id: u8) -> Option<Compression> {
        match id {
            1 => Some(Compression::Gzip),
            2 => Some(Compression::Deflate),
            3 => Some(Compression::None),
            4 => Some(Compression::Lz4),
            _ => None,
        }
    }

    pub(crate) fn decompress(self, data: &[u8]) -> io::Result<Vec<u8>> {
        let mut out = Vec::with_capacity(data.len() * 4);
        match self {
            Compression::Gzip => GzDecoder::new(data).read_to_end(&mut out)?,
            Compression::Deflate => ZlibDecoder::new(data).read_to_end(&mut out)?,
            Compression::None => {
                out.extend_from_slice(data);
                data.len()
            }
            Compression::Lz4 => {
                lz4::decompress(data, &mut out)?;
                out.len()
            }
        };
        Ok(out)
    }

    pub fn compress(self, data: &[u8], out: &mut Vec<u8>) -> io::Result<()> {
        self.compress_at(data, out, DEFAULT_DEFLATE_LEVEL)
    }

    pub fn compress_at(self, data: &[u8], out: &mut Vec<u8>, deflate_level: u8) -> io::Result<()> {
        match self {
            Compression::Gzip => {
                let mut encoder = GzEncoder::new(out, Level::default());
                encoder.write_all(data)?;
                encoder.finish()?;
            }
            Compression::Deflate => deflate(data, out, deflate_level),
            Compression::None => out.extend_from_slice(data),
            Compression::Lz4 => lz4::compress(data, out),
        }
        Ok(())
    }
}

thread_local! {
    static DEFLATERS: RefCell<[Option<Compressor>; DEFLATE_LEVELS]> = const { RefCell::new([const { None }; DEFLATE_LEVELS]) };
}

fn deflate(data: &[u8], out: &mut Vec<u8>, level: u8) {
    DEFLATERS.with_borrow_mut(|compressors| {
        let compressor = compressors[usize::from(level)].get_or_insert_with(|| {
            Compressor::new(CompressionLvl::new(i32::from(level)).expect("deflate levels are checked at startup"))
        });
        let start = out.len();
        out.resize(start + compressor.zlib_compress_bound(data.len()), 0);
        let written = compressor.zlib_compress(data, &mut out[start..]).expect("the bound always fits the compressed chunk");
        out.truncate(start + written);
    });
}
