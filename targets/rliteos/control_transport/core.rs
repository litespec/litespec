//! The control transport's framing (the real wire protocol's envelope, from
//! the repo's control_transport.rs): the 6-byte header — version (1) +
//! length (4, little-endian) + flags (1) — over the payload, with the size
//! and version validations. The payload stays opaque bytes here; the bincode
//! serialization is the deep port's next layer.

/// Maximum allowed frame size (16 MB) — the repo's DoS guard.
pub const MAX_FRAME_SIZE: usize = 16 * 1024 * 1024;
/// The protocol version (the header's first byte).
pub const PROTOCOL_VERSION: u8 = 1;
/// The header size: version + length + flags.
pub const HEADER_SIZE: usize = 6;
/// The compressed flag bit.
pub const FLAG_COMPRESSED: u8 = 0x01;
/// The batch flag bit.
pub const FLAG_BATCH: u8 = 0x02;

/// The framing errors (the repo's TransportError subset).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramingError {
    InvalidFrame,
    FrameTooLarge,
    UnsupportedVersion,
}

/// A decoded frame header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameHeader {
    pub version: u8,
    pub length: usize,
    pub flags: u8,
}

/// Encode one frame: the header + the payload. Returns the total bytes
/// written; the payload must fit the caller's buffer. The length is BIG-
/// endian — the repo's Decoder reads `u32::from_be_bytes` (verified R183).
pub fn encode_frame(payload: &[u8], out: &mut [u8], flags: u8) -> Result<usize, FramingError> {
    if payload.len() > MAX_FRAME_SIZE {
        return Err(FramingError::FrameTooLarge);
    }
    if out.len() < HEADER_SIZE + payload.len() {
        return Err(FramingError::InvalidFrame);
    }
    out[0] = PROTOCOL_VERSION;
    out[1..5].copy_from_slice(&(payload.len() as u32).to_be_bytes());
    out[5] = flags;
    out[HEADER_SIZE..HEADER_SIZE + payload.len()].copy_from_slice(payload);
    Ok(HEADER_SIZE + payload.len())
}

/// Decode a frame's header (the wire's first six bytes).
pub fn decode_header(frame: &[u8]) -> Result<FrameHeader, FramingError> {
    if frame.len() < HEADER_SIZE {
        return Err(FramingError::InvalidFrame);
    }
    let version = frame[0];
    if version != PROTOCOL_VERSION {
        return Err(FramingError::UnsupportedVersion);
    }
    let length = u32::from_be_bytes([frame[1], frame[2], frame[3], frame[4]]) as usize;
    if length > MAX_FRAME_SIZE {
        return Err(FramingError::FrameTooLarge);
    }
    Ok(FrameHeader { version, length, flags: frame[5] })
}

/// The control-message payload — the REAL bincode layout, byte-verified
/// against the repo's serialization on eco2 (Round 181): a u32 little-endian
/// discriminant in the enum's declaration order, then the LE fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Payload {
    RegionRegister { pid: u32, vaddr: u64, size: u64, flags: u32, owner: u64 },
    RegionDeregister { pid: u32, vaddr: u64 },
    LockAcquire { region_id: u64, offset: u64, len: u64, pid: u32 },
    LockRelease { region_id: u64, offset: u64, len: u64, pid: u32 },
    Heartbeat { node_id: u32, timestamp: u64 },
}

/// The bincode discriminants (the enum's declaration order).
pub const TAG_REGION_REGISTER: u32 = 0;
pub const TAG_REGION_DEREGISTER: u32 = 1;
pub const TAG_LOCK_ACQUIRE: u32 = 2;
pub const TAG_LOCK_RELEASE: u32 = 3;
pub const TAG_HEARTBEAT: u32 = 4;
/// ResponseAck's discriminant (after SharedReadAcquire=5 and PageWrite=6).
pub const TAG_RESPONSE_ACK: u32 = 7;

/// Encode a payload into the wire bytes (the bincode layout).
pub fn encode_payload(payload: &Payload, out: &mut [u8]) -> Result<usize, FramingError> {
    let need = match payload {
        Payload::RegionRegister { .. } => 4 + 4 + 8 + 8 + 4 + 8,
        Payload::RegionDeregister { .. } => 4 + 4 + 8,
        Payload::LockAcquire { .. } | Payload::LockRelease { .. } => 4 + 8 + 8 + 8 + 4,
        Payload::Heartbeat { .. } => 4 + 4 + 8,
    };
    if out.len() < need {
        return Err(FramingError::InvalidFrame);
    }
    match payload {
        Payload::RegionRegister { pid, vaddr, size, flags, owner } => {
            out[0..4].copy_from_slice(&TAG_REGION_REGISTER.to_le_bytes());
            out[4..8].copy_from_slice(&pid.to_le_bytes());
            out[8..16].copy_from_slice(&vaddr.to_le_bytes());
            out[16..24].copy_from_slice(&size.to_le_bytes());
            out[24..28].copy_from_slice(&flags.to_le_bytes());
            out[28..36].copy_from_slice(&owner.to_le_bytes());
        }
        Payload::RegionDeregister { pid, vaddr } => {
            out[0..4].copy_from_slice(&TAG_REGION_DEREGISTER.to_le_bytes());
            out[4..8].copy_from_slice(&pid.to_le_bytes());
            out[8..16].copy_from_slice(&vaddr.to_le_bytes());
        }
        Payload::LockAcquire { region_id, offset, len, pid } | Payload::LockRelease { region_id, offset, len, pid } => {
            let tag = if matches!(payload, Payload::LockAcquire { .. }) { TAG_LOCK_ACQUIRE } else { TAG_LOCK_RELEASE };
            out[0..4].copy_from_slice(&tag.to_le_bytes());
            out[4..12].copy_from_slice(&region_id.to_le_bytes());
            out[12..20].copy_from_slice(&offset.to_le_bytes());
            out[20..28].copy_from_slice(&len.to_le_bytes());
            out[28..32].copy_from_slice(&pid.to_le_bytes());
        }
        Payload::Heartbeat { node_id, timestamp } => {
            out[0..4].copy_from_slice(&TAG_HEARTBEAT.to_le_bytes());
            out[4..8].copy_from_slice(&node_id.to_le_bytes());
            out[8..16].copy_from_slice(&timestamp.to_le_bytes());
        }
    }
    Ok(need)
}

/// The daemon's response (the ResponseAck shape): the success flag and the
/// message (the length + the raw bytes — the no_std-friendly representation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Response {
    pub success: bool,
    pub message_len: u64,
}

/// Decode the daemon's ResponseAck: the u32 tag (7) + the bool + the u64
/// string length (+ the bytes the caller's buffer holds).
pub fn decode_response(bytes: &[u8]) -> Result<(Response, usize), FramingError> {
    if bytes.len() < 13 {
        return Err(FramingError::InvalidFrame);
    }
    let tag = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if tag != TAG_RESPONSE_ACK {
        return Err(FramingError::InvalidFrame);
    }
    let success = bytes[4] != 0;
    let message_len = u64::from_le_bytes(bytes[5..13].try_into().unwrap());
    Ok((Response { success, message_len }, 13 + message_len as usize))
}

/// Decode a payload from the wire bytes.
pub fn decode_payload(bytes: &[u8]) -> Result<(Payload, usize), FramingError> {
    if bytes.len() < 4 {
        return Err(FramingError::InvalidFrame);
    }
    let tag = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    match tag {
        TAG_REGION_REGISTER => {
            if bytes.len() < 36 {
                return Err(FramingError::InvalidFrame);
            }
            let pid = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
            let vaddr = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
            let size = u64::from_le_bytes(bytes[16..24].try_into().unwrap());
            let flags = u32::from_le_bytes(bytes[24..28].try_into().unwrap());
            let owner = u64::from_le_bytes(bytes[28..36].try_into().unwrap());
            Ok((Payload::RegionRegister { pid, vaddr, size, flags, owner }, 36))
        }
        TAG_REGION_DEREGISTER => {
            if bytes.len() < 16 {
                return Err(FramingError::InvalidFrame);
            }
            let pid = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
            let vaddr = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
            Ok((Payload::RegionDeregister { pid, vaddr }, 16))
        }
        TAG_LOCK_ACQUIRE | TAG_LOCK_RELEASE => {
            if bytes.len() < 32 {
                return Err(FramingError::InvalidFrame);
            }
            let region_id = u64::from_le_bytes(bytes[4..12].try_into().unwrap());
            let offset = u64::from_le_bytes(bytes[12..20].try_into().unwrap());
            let len = u64::from_le_bytes(bytes[20..28].try_into().unwrap());
            let pid = u32::from_le_bytes(bytes[28..32].try_into().unwrap());
            let payload = if tag == TAG_LOCK_ACQUIRE {
                Payload::LockAcquire { region_id, offset, len, pid }
            } else {
                Payload::LockRelease { region_id, offset, len, pid }
            };
            Ok((payload, 32))
        }
        TAG_HEARTBEAT => {
            if bytes.len() < 16 {
                return Err(FramingError::InvalidFrame);
            }
            let node_id = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
            let timestamp = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
            Ok((Payload::Heartbeat { node_id, timestamp }, 16))
        }
        _ => Err(FramingError::InvalidFrame),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The payload is BYTE-COMPATIBLE with the repo's bincode output (the
    /// exact hex captured on eco2, Round 181).
    #[test]
    fn the_payload_matches_the_real_bincode_bytes() {
        let p = Payload::RegionRegister { pid: 4242, vaddr: 0x7fff_3000_0000, size: 2097152, flags: 0, owner: 0 };
        let mut buf = [0u8; 64];
        let n = encode_payload(&p, &mut buf).unwrap();
        assert_eq!(n, 36);
        let expected = [0x00, 0x00, 0x00, 0x00, 0x92, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x30, 0xff, 0x7f, 0x00, 0x00,
                        0x00, 0x00, 0x20, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
                        0x00, 0x00, 0x00, 0x00];
        assert_eq!(&buf[..n], &expected, "the register bytes match the repo's bincode");
        let (back, used) = decode_payload(&buf).unwrap();
        assert_eq!((back, used), (p, 36));

        let hb = Payload::Heartbeat { node_id: 7, timestamp: 9 };
        let hn = encode_payload(&hb, &mut buf).unwrap();
        let hb_expected = [0x04, 0x00, 0x00, 0x00, 0x07, 0x00, 0x00, 0x00, 0x09, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        assert_eq!(&buf[..hn], &hb_expected, "the heartbeat bytes match");
    }

    /// The wire framing round-trips and the guards hold.
    #[test]
    fn the_framing_round_trips_and_guards_hold() {
        let payload = [0xDE, 0xAD, 0xBE, 0xEF];
        let mut out = [0u8; 64];
        let n = encode_frame(&payload, &mut out, FLAG_BATCH).unwrap();
        assert_eq!(n, HEADER_SIZE + 4);
        assert_eq!(decode_header(&out).unwrap(), FrameHeader { version: 1, length: 4, flags: FLAG_BATCH });
        assert_eq!(&out[HEADER_SIZE..n], &payload);
        // the guards
        let bad_version = [9u8, 0, 0, 0, 0, 0];
        assert_eq!(decode_header(&bad_version), Err(FramingError::UnsupportedVersion));
        let huge = [1u8, 0xFF, 0xFF, 0xFF, 0x7F, 0];
        assert_eq!(decode_header(&huge), Err(FramingError::FrameTooLarge));
        let short = [1u8, 0, 0];
        assert_eq!(decode_header(&short), Err(FramingError::InvalidFrame));
    }
}
