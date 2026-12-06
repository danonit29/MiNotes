use crc32fast::Hasher;
use minote_core::{MiNoteError, Result};
use minote_engine::Stroke;

const MAGIC: &[u8; 4] = b"MNIK";
const VERSION: u32 = 1;

/// Encodes page strokes into versioned binary `.ink` with CRC32 checksum.
pub fn encode_page_ink(strokes: &[Stroke]) -> Result<Vec<u8>> {
    let payload = serde_json::to_vec(strokes)
        .map_err(|e| MiNoteError::Serde(format!("encode ink failed: {e}")))?;
    let mut hasher = Hasher::new();
    hasher.update(&payload);
    let crc = hasher.finalize();

    let mut out = Vec::with_capacity(16 + payload.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&payload);
    Ok(out)
}

pub fn decode_page_ink(bytes: &[u8]) -> Result<Vec<Stroke>> {
    if bytes.len() < 16 || &bytes[0..4] != MAGIC {
        return Err(MiNoteError::Storage("Invalid .ink header magic".into()));
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if version != VERSION {
        return Err(MiNoteError::Storage(format!("Unsupported .ink version {version}")));
    }
    let len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    let expected_crc = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    let payload = bytes
        .get(16..16 + len)
        .ok_or_else(|| MiNoteError::Storage("Truncated .ink payload".into()))?;

    let mut hasher = Hasher::new();
    hasher.update(payload);
    if hasher.finalize() != expected_crc {
        return Err(MiNoteError::Storage("CRC32 checksum mismatch in .ink file".into()));
    }

    serde_json::from_slice(payload).map_err(|e| MiNoteError::Serde(e.to_string()))
}
