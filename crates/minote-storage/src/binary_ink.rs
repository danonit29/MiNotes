use crc32fast::Hasher;
use minote_core::{MiNoteError, Result};
use minote_engine::Stroke;

const MAGIC: &[u8; 4] = b"MNIK";
const VERSION: u32 = 1;
const MAX_INK_PAYLOAD_BYTES: usize = 64 * 1024 * 1024;

/// Encodes page strokes into versioned binary `.ink` with CRC32 checksum.
pub fn encode_page_ink(strokes: &[Stroke]) -> Result<Vec<u8>> {
    let payload = serde_json::to_vec(strokes)
        .map_err(|e| MiNoteError::Serde(format!("encode ink failed: {e}")))?;
    let payload_len = u32::try_from(payload.len())
        .map_err(|_| MiNoteError::Storage("Encoded .ink payload exceeds u32 max size".into()))?;
    let mut hasher = Hasher::new();
    hasher.update(&payload);
    let crc = hasher.finalize();

    let mut out = Vec::with_capacity(16 + payload.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&payload_len.to_le_bytes());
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
    if len > MAX_INK_PAYLOAD_BYTES {
        return Err(MiNoteError::Storage(format!(
            ".ink payload length {len} exceeds maximum {MAX_INK_PAYLOAD_BYTES} bytes"
        )));
    }
    let end = 16usize
        .checked_add(len)
        .ok_or_else(|| MiNoteError::Storage("Corrupt .ink payload length overflow".into()))?;
    let expected_crc = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    let payload = bytes
        .get(16..end)
        .ok_or_else(|| MiNoteError::Storage("Truncated .ink payload".into()))?;

    let mut hasher = Hasher::new();
    hasher.update(payload);
    if hasher.finalize() != expected_crc {
        return Err(MiNoteError::Storage("CRC32 checksum mismatch in .ink file".into()));
    }

    serde_json::from_slice(payload).map_err(|e| MiNoteError::Serde(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_page_ink_rejects_oversized_and_corrupt_payload() {
        let mut header = Vec::with_capacity(16);
        header.extend_from_slice(MAGIC);
        header.extend_from_slice(&VERSION.to_le_bytes());
        header.extend_from_slice(&u32::MAX.to_le_bytes());
        header.extend_from_slice(&0u32.to_le_bytes());
        assert!(decode_page_ink(&header).is_err());

        let mut corrupt = Vec::with_capacity(18);
        corrupt.extend_from_slice(MAGIC);
        corrupt.extend_from_slice(&VERSION.to_le_bytes());
        corrupt.extend_from_slice(&2u32.to_le_bytes());
        corrupt.extend_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
        corrupt.extend_from_slice(b"[]");
        assert!(decode_page_ink(&corrupt).is_err());
    }
}
