//! Zero-dependency Open Sound Control (OSC 1.0) binary packet encoder & decoder.
//!
//! Pure Rust (`#![forbid(unsafe_code)]`, WASM-safe) supporting standard 4-byte padded
//! OSC addresses, type-tag strings, and `i` (`i32`), `f` (`f32`), `s` (`String`), `b` (`Blob`)
//! arguments for real-time DAW, TouchOSC, Max/MSP, and SuperCollider harmonic telemetry.

use serde::{Deserialize, Serialize};

use crate::IoError;

/// Supported OSC 1.0 message argument types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum OscArg {
    Int(i32),
    Float(f32),
    String(String),
    Blob(Vec<u8>),
}

/// An OSC 1.0 message (`address` + typed arguments).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OscMessage {
    pub address: String,
    pub args: Vec<OscArg>,
}

impl OscMessage {
    pub fn new(address: impl Into<String>, args: Vec<OscArg>) -> Self {
        Self {
            address: address.into(),
            args,
        }
    }

    /// Encode this OSC message into a spec-compliant 4-byte-aligned OSC 1.0 packet.
    pub fn encode(&self) -> Result<Vec<u8>, IoError> {
        if !self.address.starts_with('/') {
            return Err(IoError::Midi(format!(
                "OSC address must start with '/': `{}`",
                self.address
            )));
        }
        if self.address.as_bytes().contains(&0) {
            return Err(IoError::Midi("OSC address must not contain NUL bytes".into()));
        }

        let mut out = Vec::with_capacity(64);
        write_osc_string(&mut out, &self.address);

        let mut tags = String::with_capacity(1 + self.args.len());
        tags.push(',');
        for arg in &self.args {
            match arg {
                OscArg::Int(_) => tags.push('i'),
                OscArg::Float(_) => tags.push('f'),
                OscArg::String(_) => tags.push('s'),
                OscArg::Blob(_) => tags.push('b'),
            }
        }
        write_osc_string(&mut out, &tags);

        for arg in &self.args {
            match arg {
                OscArg::Int(v) => out.extend_from_slice(&v.to_be_bytes()),
                OscArg::Float(v) => out.extend_from_slice(&v.to_be_bytes()),
                OscArg::String(s) => {
                    if s.as_bytes().contains(&0) {
                        return Err(IoError::Midi(
                            "OSC string argument must not contain NUL bytes".into(),
                        ));
                    }
                    write_osc_string(&mut out, s);
                }
                OscArg::Blob(data) => {
                    let len = i32::try_from(data.len())
                        .map_err(|_| IoError::Midi("OSC blob exceeds i32::MAX".into()))?;
                    out.extend_from_slice(&len.to_be_bytes());
                    out.extend_from_slice(data);
                    let pad = (4 - (data.len() % 4)) % 4;
                    out.resize(out.len() + pad, 0);
                }
            }
        }
        Ok(out)
    }

    /// Decode a binary OSC 1.0 packet back into an `OscMessage`.
    pub fn decode(bytes: &[u8]) -> Result<Self, IoError> {
        if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
            return Err(IoError::Midi(
                "OSC packet must be non-empty and 4-byte aligned".into(),
            ));
        }
        let mut cursor = 0usize;
        let address = read_osc_string(bytes, &mut cursor)?;
        if !address.starts_with('/') {
            return Err(IoError::Midi(format!(
                "invalid OSC address (missing leading '/'): `{address}`"
            )));
        }
        let tags = read_osc_string(bytes, &mut cursor)?;
        let Some(tag_chars) = tags.strip_prefix(',') else {
            return Err(IoError::Midi(format!(
                "invalid OSC type tag string: `{tags}`"
            )));
        };

        let mut args = Vec::with_capacity(tag_chars.len());
        for ch in tag_chars.chars() {
            match ch {
                'i' => {
                    let raw = read_bytes(bytes, &mut cursor, 4)?;
                    args.push(OscArg::Int(i32::from_be_bytes([
                        raw[0], raw[1], raw[2], raw[3],
                    ])));
                }
                'f' => {
                    let raw = read_bytes(bytes, &mut cursor, 4)?;
                    args.push(OscArg::Float(f32::from_be_bytes([
                        raw[0], raw[1], raw[2], raw[3],
                    ])));
                }
                's' => {
                    let s = read_osc_string(bytes, &mut cursor)?;
                    args.push(OscArg::String(s));
                }
                'b' => {
                    let raw_len = read_bytes(bytes, &mut cursor, 4)?;
                    let len = i32::from_be_bytes([raw_len[0], raw_len[1], raw_len[2], raw_len[3]]);
                    if len < 0 {
                        return Err(IoError::Midi("negative OSC blob length".into()));
                    }
                    let ulen = len as usize;
                    let data = read_bytes(bytes, &mut cursor, ulen)?.to_vec();
                    let pad = (4 - (ulen % 4)) % 4;
                    let _ = read_bytes(bytes, &mut cursor, pad)?;
                    args.push(OscArg::Blob(data));
                }
                other => {
                    return Err(IoError::Midi(format!("unsupported OSC type tag `{other}`")));
                }
            }
        }
        Ok(Self { address, args })
    }
}

fn write_osc_string(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(s.as_bytes());
    out.push(0);
    let pad = (4 - (out.len() % 4)) % 4;
    out.resize(out.len() + pad, 0);
}

fn read_bytes<'a>(bytes: &'a [u8], cursor: &mut usize, len: usize) -> Result<&'a [u8], IoError> {
    let end = cursor
        .checked_add(len)
        .ok_or_else(|| IoError::Midi("OSC packet cursor overflow".into()))?;
    if end > bytes.len() {
        return Err(IoError::Midi("truncated OSC packet".into()));
    }
    let slice = &bytes[*cursor..end];
    *cursor = end;
    Ok(slice)
}

fn read_osc_string(bytes: &[u8], cursor: &mut usize) -> Result<String, IoError> {
    let rem = &bytes[*cursor..];
    let Some(nul_pos) = rem.iter().position(|&b| b == 0) else {
        return Err(IoError::Midi("unterminated OSC string".into()));
    };
    let s = std::str::from_utf8(&rem[..nul_pos])
        .map_err(|e| IoError::Midi(format!("invalid UTF-8 in OSC string: {e}")))?
        .to_string();
    let total = ((nul_pos + 1) + 3) & !3;
    if *cursor + total > bytes.len() {
        return Err(IoError::Midi("truncated OSC string padding".into()));
    }
    *cursor += total;
    Ok(s)
}

/// Build an `/amadeus/tension` OSC message `(tensile_strain, cloud_diameter, cloud_momentum)`.
pub fn osc_tension_message(
    tensile_strain: f32,
    cloud_diameter: f32,
    cloud_momentum: f32,
) -> OscMessage {
    OscMessage::new(
        "/amadeus/tension",
        vec![
            OscArg::Float(tensile_strain),
            OscArg::Float(cloud_diameter),
            OscArg::Float(cloud_momentum),
        ],
    )
}

/// Build an `/amadeus/chord` OSC message `(symbol, root_midi)`.
pub fn osc_chord_message(symbol: impl Into<String>, root_midi: i32) -> OscMessage {
    OscMessage::new(
        "/amadeus/chord",
        vec![OscArg::String(symbol.into()), OscArg::Int(root_midi)],
    )
}

/// Build an `/amadeus/key` OSC message `(key_name, fifths)`.
pub fn osc_key_message(key_name: impl Into<String>, fifths: i32) -> OscMessage {
    OscMessage::new(
        "/amadeus/key",
        vec![OscArg::String(key_name.into()), OscArg::Int(fifths)],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn osc_message_encode_decode_roundtrip_all_types() {
        let msg = OscMessage::new(
            "/amadeus/telemetry",
            vec![
                OscArg::Int(42),
                OscArg::Float(1.618),
                OscArg::String("Dm9".into()),
                OscArg::Blob(vec![0xF0, 0x7E, 0x7F, 0x08, 0xF7]),
            ],
        );
        let pkt = msg.encode().unwrap();
        assert_eq!(pkt.len() % 4, 0);
        let decoded = OscMessage::decode(&pkt).unwrap();
        assert_eq!(decoded, msg);
    }

    #[test]
    fn osc_tension_and_malformed_packet_handling() {
        let t = osc_tension_message(0.75, 1.42, 0.31);
        let bytes = t.encode().unwrap();
        let dec = OscMessage::decode(&bytes).unwrap();
        assert_eq!(dec.address, "/amadeus/tension");
        assert_eq!(dec.args.len(), 3);

        // Malformed inputs must return Err, never panic
        assert!(OscMessage::decode(&[]).is_err());
        assert!(OscMessage::decode(&[1, 2, 3]).is_err());
        assert!(OscMessage::decode(&bytes[..bytes.len() - 4]).is_err());
        assert!(OscMessage::new("no_leading_slash", vec![]).encode().is_err());
    }
}
