//! Wire protocol of the Steinberg UR824 DSP mixer.
//!
//! The UR824 exposes a vendor-specific USB MIDI interface (no physical MIDI
//! ports exist on the device). Everything the Windows "dspMixFx UR824"
//! application does is done with Yamaha-style System Exclusive messages on
//! that port. See `docs/PROTOCOL.md` for the full specification.

/// Yamaha manufacturer id.
pub const YAMAHA: u8 = 0x43;
/// Yamaha "digital mixer" group id.
pub const GROUP_MIXER: u8 = 0x3E;
/// Model id of the UR824 (shared with the UR-C series).
pub const MODEL_UR824: u8 = 0x14;

/// Sub-status nibbles (high nibble of the byte after the manufacturer id).
pub const ST_BULK: u8 = 0x00;
pub const ST_CHANGE: u8 = 0x10;
pub const ST_DUMP_REQUEST: u8 = 0x20;
pub const ST_REQUEST: u8 = 0x30;

/// Number of 3-byte slots in one meter frame.
pub const METER_SLOTS: usize = 104;

/// Host keepalive. Opens/maintains the "host session"; metering only works
/// while a session is active.
pub const KEEPALIVE: [u8; 9] = [0xF0, YAMAHA, ST_CHANGE, GROUP_MIXER, MODEL_UR824, 0x00, 0x04, 0x02, 0xF7];

/// Firmware version request.
pub const FIRMWARE_REQUEST: [u8; 9] = [0xF0, YAMAHA, ST_REQUEST, GROUP_MIXER, MODEL_UR824, 0x00, 0x70, 0x02, 0xF7];

/// Bulk dump blocks (last address byte of the dump request).
/// `F_CurrentScene`: the mixer and effect settings (everything except the
/// routing/system setup 56..71, 73..81 and 220).
pub const BLOCK_CURRENT_SCENE: u8 = 0x01;
/// `F_MorphingTable`: the Sweet Spot morph library (125..143).
pub const BLOCK_MORPHING_TABLE: u8 = 0x02;
/// `F_All`: the complete state (current scene plus setup).
pub const BLOCK_ALL: u8 = 0x03;

/// Bulk dump request for one block. Requests are read-only; the device
/// answers after about 0.5–0.65 s.
pub const fn bulk_dump_request(block: u8) -> [u8; 13] {
    [0xF0, YAMAHA, ST_DUMP_REQUEST, GROUP_MIXER, MODEL_UR824, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, block & 0x7F, 0xF7]
}

/// Bulk dump request for the complete current state ("F_All").
pub const BULK_DUMP_REQUEST: [u8; 13] = bulk_dump_request(BLOCK_ALL);

/// Meter streaming rates understood by the device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeterRate {
    /// `F0 43 30 3E 14 02 02 F7` – 5 frames per second.
    Slow,
    /// `F0 43 30 3E 14 02 02 7F F7` – 10 frames per second.
    Medium,
    /// `F0 43 30 3E 14 02 02 00 F7` – 20 frames per second.
    Fast,
}

/// Build a meter streaming request.
pub fn meter_request(rate: MeterRate) -> Vec<u8> {
    let mut m = vec![0xF0, YAMAHA, ST_REQUEST, GROUP_MIXER, MODEL_UR824, 0x02, 0x02];
    match rate {
        MeterRate::Slow => {}
        MeterRate::Medium => m.push(0x7F),
        MeterRate::Fast => m.push(0x00),
    }
    m.push(0xF7);
    m
}

/// Encode a signed 32-bit value as five 7-bit bytes, most significant first.
pub fn encode_value(value: i32) -> [u8; 5] {
    let v = value as u32;
    [
        ((v >> 28) & 0x7F) as u8,
        ((v >> 21) & 0x7F) as u8,
        ((v >> 14) & 0x7F) as u8,
        ((v >> 7) & 0x7F) as u8,
        (v & 0x7F) as u8,
    ]
}

/// Decode five 7-bit bytes into a signed 32-bit value (two's complement).
pub fn decode_value(b: &[u8]) -> i32 {
    let mut v: u64 = 0;
    for &x in b.iter().take(5) {
        v = (v << 7) | u64::from(x & 0x7F);
    }
    (v as u32) as i32
}

/// "Parameter change" message: sets parameter `id` of channel `ch` to `value`.
pub fn param_change(id: u16, ch: u8, value: i32) -> [u8; 19] {
    let v = encode_value(value);
    [
        0xF0, YAMAHA, ST_CHANGE, GROUP_MIXER, MODEL_UR824, 0x01, 0x01, 0x00,
        ((id >> 7) & 0x7F) as u8, (id & 0x7F) as u8, 0x00, 0x00, ch & 0x7F,
        v[0], v[1], v[2], v[3], v[4], 0xF7,
    ]
}

/// "Parameter request" message; the device answers with a change message.
pub fn param_request(id: u16, ch: u8) -> [u8; 14] {
    [
        0xF0, YAMAHA, ST_REQUEST, GROUP_MIXER, MODEL_UR824, 0x01, 0x01, 0x00,
        ((id >> 7) & 0x7F) as u8, (id & 0x7F) as u8, 0x00, 0x00, ch & 0x7F, 0xF7,
    ]
}

/// A decoded message coming from the device.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    /// Current value of a parameter (reply to a request; changes are not
    /// echoed by the device).
    Param { id: u16, ch: u8, value: i32 },
    /// One meter frame (104 raw 21-bit slots).
    Meters(Box<[u32; METER_SLOTS]>),
    /// Firmware versions as (component, version) pairs, e.g. ("MAIN", "V2.11").
    Firmware(Vec<(String, String)>),
    /// A bulk dump (raw message, including F0/F7).
    BulkDump(Vec<u8>),
    /// Anything else.
    Unknown(Vec<u8>),
}

const HDR_REPLY: [u8; 5] = [0xF0, YAMAHA, ST_CHANGE, GROUP_MIXER, MODEL_UR824];

/// Decode one complete SysEx message (`F0 ... F7`).
pub fn parse(msg: &[u8]) -> Message {
    if msg.len() >= 7 && msg[..5] == HDR_REPLY {
        // Parameter value: F0 43 10 3E 14 01 01 00 pH pL 00 00 cc v4 v3 v2 v1 v0 F7
        if msg.len() == 19 && msg[5..8] == [0x01, 0x01, 0x00] {
            let id = (u16::from(msg[8]) << 7) | u16::from(msg[9]);
            return Message::Param { id, ch: msg[12], value: decode_value(&msg[13..18]) };
        }
        // Meter frame: F0 43 10 3E 14 02 02 <312 bytes> F7
        if msg.len() == 7 + METER_SLOTS * 3 + 1 && msg[5..7] == [0x02, 0x02] {
            let d = &msg[7..7 + METER_SLOTS * 3];
            let mut slots = Box::new([0u32; METER_SLOTS]);
            for (i, s) in slots.iter_mut().enumerate() {
                let b = &d[i * 3..i * 3 + 3];
                *s = (u32::from(b[0]) << 14) | (u32::from(b[1]) << 7) | u32::from(b[2]);
            }
            return Message::Meters(slots);
        }
        // Firmware: F0 43 10 3E 14 00 70 02 00 {name[8] version[8]}* F7
        if msg.len() > 10 && msg[5..8] == [0x00, 0x70, 0x02] {
            let body = &msg[9..msg.len() - 1];
            let text = |b: &[u8]| {
                String::from_utf8_lossy(b).trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_string()
            };
            let parts = body
                .chunks(16)
                .filter(|c| c.len() == 16)
                .map(|c| (text(&c[..8]), text(&c[8..])))
                .collect();
            return Message::Firmware(parts);
        }
    }
    if msg.len() > 6 && msg[1] == YAMAHA && msg[2] & 0xF0 == ST_BULK && msg[3] == GROUP_MIXER {
        return Message::BulkDump(msg.to_vec());
    }
    Message::Unknown(msg.to_vec())
}

/// Incremental splitter turning a raw MIDI byte stream into SysEx messages.
#[derive(Default)]
pub struct SysexSplitter {
    buf: Vec<u8>,
    inside: bool,
}

impl SysexSplitter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed raw bytes; complete messages are passed to `out`.
    pub fn feed(&mut self, data: &[u8], mut out: impl FnMut(&[u8])) {
        for &b in data {
            match b {
                0xF0 => {
                    self.buf.clear();
                    self.buf.push(b);
                    self.inside = true;
                }
                0xF7 if self.inside => {
                    self.buf.push(b);
                    out(&self.buf);
                    self.buf.clear();
                    self.inside = false;
                }
                // Real-time bytes may be interleaved and are ignored.
                0xF8..=0xFF => {}
                _ if self.inside => {
                    if b & 0x80 != 0 {
                        // Unexpected status byte: abort this message.
                        self.inside = false;
                        self.buf.clear();
                    } else if self.buf.len() < 64 * 1024 {
                        self.buf.push(b);
                    }
                }
                _ => {}
            }
        }
    }
}

/// Meter calibration: 102.4 units per dB, a 0 dBFS sine reads ~7804.
pub const METER_UNITS_PER_DB: f32 = 102.4;
pub const METER_ZERO_DBFS: f32 = 7804.0;

/// Convert a raw meter slot to dBFS. Returns `None` for silence or for slots
/// flagged as inactive (bit 15 set, e.g. `0x9FFF`).
pub fn meter_db(raw: u32) -> Option<f32> {
    if raw == 0 || raw & 0x8000 != 0 {
        return None;
    }
    Some((raw as f32 - METER_ZERO_DBFS) / METER_UNITS_PER_DB)
}

/// Unpack Yamaha 8-to-7 packed bulk data: groups of 7 data bytes followed by
/// one byte carrying their most significant bits (bit 6 = first byte).
pub fn unpack_8to7(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() * 7 / 8);
    for chunk in data.chunks(8) {
        if chunk.len() < 8 {
            out.extend_from_slice(chunk);
            break;
        }
        let msb = chunk[7];
        for (i, &b) in chunk[..7].iter().enumerate() {
            let hi = (msb >> (6 - i)) & 1;
            out.push(b | (hi << 7));
        }
    }
    out
}

/// Decode a bulk dump ("F_All" as the reply to [`BULK_DUMP_REQUEST`], or
/// any other block from [`bulk_dump_request`]) into
/// (parameter id, channel, value) triples. String entries (Sweet Spot
/// preset names) are skipped.
///
/// Message: `F0 43 0n 3E <count:2×7 bit> 14 <address:7> <packed data> <checksum> F7`
/// where `count` covers address and data and the checksum makes the sum of
/// those bytes zero (mod 128). The unpacked data holds a 32-byte header, a
/// directory of sections (`80 01 <count:u16>` followed by entries
/// `<id:u16> <type:u8> <size:u8> [<elements:u16> if type & 0x40]`), a
/// second 32-byte header and the values in directory order, big endian.
/// See docs/PROTOCOL.md section 9.
pub fn decode_bulk(msg: &[u8]) -> Result<Vec<(u16, u8, i32)>, String> {
    if msg.len() < 12 || msg[0] != 0xF0 || msg[1] != YAMAHA || msg[2] & 0xF0 != ST_BULK || msg[3] != GROUP_MIXER {
        return Err("not a bulk dump".into());
    }
    if *msg.last().unwrap() != 0xF7 {
        return Err("unterminated bulk dump".into());
    }
    let count = (usize::from(msg[4]) << 7) | usize::from(msg[5]);
    if msg[6] != MODEL_UR824 {
        return Err("unexpected model id".into());
    }
    let body = &msg[7..msg.len() - 2];
    if body.len() != count {
        return Err(format!("incomplete bulk dump ({} of {count} bytes)", body.len()));
    }
    if body.len() < 7 + 64 {
        return Err("bulk dump too short".into());
    }
    let sum: u32 = body.iter().map(|&b| u32::from(b)).sum();
    if (sum + u32::from(msg[msg.len() - 2])) & 0x7F != 0 {
        return Err("bulk dump checksum mismatch".into());
    }
    let u = unpack_8to7(&body[7..]);
    let be = |o: usize, n: usize| -> Result<u32, String> {
        u.get(o..o + n).map(|b| b.iter().fold(0u32, |a, &x| (a << 8) | u32::from(x))).ok_or("truncated".to_string())
    };
    let dir_len = be(28, 4)? as usize;
    struct Entry {
        id: u16,
        signed: bool,
        size: usize,
        elements: Option<usize>,
    }
    let mut sections: Vec<(usize, Vec<Entry>)> = Vec::new();
    let mut i = 32;
    while i < 32 + dir_len {
        if *u.get(i).ok_or("truncated directory")? == 0x80 {
            sections.push((be(i + 2, 2)? as usize, Vec::new()));
            i += 4;
            continue;
        }
        let id = be(i, 2)? as u16;
        let (typ, size) = match u.get(i + 2..i + 4) {
            Some(b) => (b[0], usize::from(b[1])),
            None => return Err("truncated directory".into()),
        };
        i += 4;
        let elements = if typ & 0x40 != 0 {
            let e = be(i, 2)? as usize;
            i += 2;
            Some(e)
        } else {
            None
        };
        let sec = sections.last_mut().ok_or("directory without section")?;
        sec.1.push(Entry { id, signed: typ == 0x00, size, elements });
    }
    let mut v = i + 32; // skip the "D_All" header
    let mut out = Vec::new();
    for (count, entries) in &sections {
        for e in entries {
            let n = e.size * e.elements.unwrap_or(1);
            for ch in 0..*count {
                let raw = u.get(v..v + n).ok_or("truncated values")?;
                v += n;
                if e.elements.is_some() || n > 4 || ch > usize::from(u8::MAX) {
                    continue;
                }
                let mut x: i64 = raw.iter().fold(0i64, |a, &b| (a << 8) | i64::from(b));
                if e.signed && n > 0 && raw[0] & 0x80 != 0 {
                    x -= 1i64 << (8 * n);
                }
                out.push((e.id, ch as u8, x as i32));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_roundtrip() {
        for v in [0, 1, 103, 127, -16, 16, -1, i32::MIN, i32::MAX, 360] {
            assert_eq!(decode_value(&encode_value(v)), v);
        }
    }

    #[test]
    fn change_message_layout() {
        let m = param_change(16, 9, 102);
        assert_eq!(
            m,
            [0xF0, 0x43, 0x10, 0x3E, 0x14, 0x01, 0x01, 0x00, 0x00, 0x10, 0x00, 0x00, 0x09, 0, 0, 0, 0, 102, 0xF7]
        );
        assert_eq!(parse(&m), Message::Param { id: 16, ch: 9, value: 102 });
    }

    #[test]
    fn request_message_layout() {
        assert_eq!(
            param_request(220, 0),
            [0xF0, 0x43, 0x30, 0x3E, 0x14, 0x01, 0x01, 0x00, 0x01, 0x5C, 0x00, 0x00, 0x00, 0xF7]
        );
    }

    #[test]
    fn negative_pan_value() {
        let m = param_change(21, 16, -16);
        assert_eq!(&m[13..18], &[0x0F, 0x7F, 0x7F, 0x7F, 0x70]);
        assert_eq!(parse(&m), Message::Param { id: 21, ch: 16, value: -16 });
    }

    #[test]
    fn firmware_reply() {
        let hex = "F0 43 10 3E 14 00 70 02 00 42 4F 4F 54 00 00 00 00 56 32 2E 31 31 20 00 00 4D 41 49 4E 00 00 00 00 56 32 2E 31 31 20 00 00 44 49 43 45 00 00 00 00 56 31 2E 35 30 20 00 00 F7";
        let bytes: Vec<u8> = hex.split(' ').map(|h| u8::from_str_radix(h, 16).unwrap()).collect();
        match parse(&bytes) {
            Message::Firmware(p) => {
                assert_eq!(p[0], ("BOOT".into(), "V2.11".into()));
                assert_eq!(p[1], ("MAIN".into(), "V2.11".into()));
                assert_eq!(p[2], ("DICE".into(), "V1.50".into()));
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn meter_frame() {
        let mut m = vec![0xF0, 0x43, 0x10, 0x3E, 0x14, 0x02, 0x02];
        let mut body = vec![0u8; METER_SLOTS * 3];
        body[0..3].copy_from_slice(&[0x00, 0x3C, 0x7C]); // 7804 -> 0 dBFS
        body[192..195].copy_from_slice(&[0x02, 0x3F, 0x7F]); // inactive
        m.extend(body);
        m.push(0xF7);
        match parse(&m) {
            Message::Meters(s) => {
                assert_eq!(s[0], 7804);
                assert_eq!(meter_db(s[0]), Some(0.0));
                assert_eq!(meter_db(s[64]), None);
                assert_eq!(meter_db(s[1]), None);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn splitter_handles_fragments() {
        let mut sp = SysexSplitter::new();
        let msg = param_change(1, 2, 3);
        let mut got = Vec::new();
        sp.feed(&msg[..5], |m| got.push(m.to_vec()));
        sp.feed(&[0xF8], |m| got.push(m.to_vec()));
        sp.feed(&msg[5..], |m| got.push(m.to_vec()));
        assert_eq!(got, vec![msg.to_vec()]);
    }

    #[test]
    fn bulk_dump_sample() {
        let msg = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tools/samples/f_all_48k.syx")).unwrap();
        let vals = decode_bulk(&msg).unwrap();
        let get = |id: u16, ch: u8| vals.iter().find(|v| v.0 == id && v.1 == ch).map(|v| v.2);
        // Values read one by one from the same device state.
        assert_eq!(get(16, 9), Some(102)); // Mix 1 fader, channel 10
        assert_eq!(get(21, 16), Some(-16)); // signed pan
        assert_eq!(get(0, 16), Some(1)); // S/PDIF A stereo link
        assert_eq!(get(85, 0), Some(184)); // 16-bit value
        assert_eq!(get(79, 0), Some(1)); // 48 kHz
        assert_eq!(get(41, 0), None); // FX bus is not part of the dump
        // A damaged dump is rejected.
        let mut bad = msg.clone();
        bad[100] ^= 0x01;
        assert!(decode_bulk(&bad).is_err());
        assert!(decode_bulk(&msg[..300]).is_err());
    }

    #[test]
    fn other_dump_blocks() {
        let read = |f: &str| std::fs::read(format!("{}/tools/samples/{f}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        // Requested with the block number in the last address byte; the
        // reply carries the same address.
        let scene = read("f_current_scene_48k.syx");
        assert_eq!(scene[13], BLOCK_CURRENT_SCENE);
        assert_eq!(bulk_dump_request(BLOCK_CURRENT_SCENE)[11], BLOCK_CURRENT_SCENE);
        let vals = decode_bulk(&scene).unwrap();
        let has = |id: u16| vals.iter().any(|v| v.0 == id);
        // Mixer and effects are part of a scene ...
        for id in [0, 16, 25, 48, 72, 85, 104, 144, 218, 219] {
            assert!(has(id), "scene lacks {id}");
        }
        // ... the routing and system setup is not.
        for id in [56, 63, 68, 70, 73, 77, 79, 81, 220] {
            assert!(!has(id), "scene has {id}");
        }
        let morph = read("f_morphing_table_48k.syx");
        assert_eq!(morph[13], BLOCK_MORPHING_TABLE);
        let vals = decode_bulk(&morph).unwrap();
        assert!(vals.iter().all(|v| (127..=143).contains(&v.0)));
        assert_eq!(vals.iter().filter(|v| v.0 == 127).count(), 72);
    }

    #[test]
    fn short_and_malformed_messages_do_not_panic() {
        for msg in [
            vec![0xF0, 0x43, 0x10, 0x3E, 0x14, 0x00, 0xF7],
            vec![0xF0, 0x43, 0x10, 0x3E, 0x14, 0x02, 0x02],
            vec![0xF0, 0x43, 0x10, 0x3E, 0x14, 0x00, 0x70, 0xF7],
            vec![0xF0, 0x43, 0x00, 0x3E, 0x00, 0x03, 0x14, 1, 2, 3, 0x7A, 0xF7],
            vec![0xF0, 0xF7],
        ] {
            let _ = parse(&msg);
            let _ = decode_bulk(&msg);
        }
        // A dump whose directory points past the end of the data.
        let mut body = vec![0x14, 0x01, 0x01, 0x00, 0x00, 0x00, 0x03];
        let mut data = vec![0u8; 80];
        data[28..32].copy_from_slice(&[0, 0, 0x40, 0]); // huge directory length
        data[32] = 0x80;
        for chunk in data.chunks(7) {
            body.extend_from_slice(chunk);
            body.extend(std::iter::repeat_n(0, 7 - chunk.len()));
            body.push(0);
        }
        let sum: u32 = body.iter().map(|&b| u32::from(b)).sum();
        let mut msg = vec![0xF0, 0x43, 0x00, 0x3E, (body.len() >> 7) as u8, (body.len() & 0x7F) as u8];
        msg.extend(&body[..]);
        msg.push(((128 - (sum % 128)) % 128) as u8);
        msg.push(0xF7);
        // (count/model framing is approximate here; only "no panic" matters)
        let _ = decode_bulk(&msg);
    }

    #[test]
    fn unpack() {
        // "F_Curre" + msb 0 -> unchanged
        let d = [0x46, 0x5F, 0x43, 0x75, 0x72, 0x72, 0x65, 0x00];
        assert_eq!(unpack_8to7(&d), b"F_Curre".to_vec());
        // msb bit 6 sets the high bit of the first byte
        let d = [0x5A, 0, 0, 0, 0, 0, 0, 0x40];
        assert_eq!(unpack_8to7(&d)[0], 0xDA);
    }
}
