//! Saving and restoring the mixer state.
//!
//! The UR824 forgets the DSP mixer settings when it is switched off unless
//! they were explicitly saved to the device (dspMixFx can do that; the
//! command is not known yet). The application therefore keeps the state in a
//! JSON file and writes it back to the device when needed.
//!
//! File format (JSON, one parameter per line):
//!
//! ```json
//! {
//!   "format": "UR824 Mixer settings",
//!   "version": 2,
//!   "parameters": [
//!     {"id": 16, "name": "ChSendMixBus1Level", "values": [103, 103, null]}
//!   ]
//! }
//! ```
//!
//! `values` holds one entry per channel (index = channel byte); `null` means
//! not stored. The name is informative only. Version 1 files (plain text
//! lines `id ch value name` after the header `# UR824 Mixer settings v1`)
//! are still read.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::params::{self, id, PARAMS};

/// `format` of a settings file.
pub const FORMAT: &str = "UR824 Mixer settings";
/// Current `version`; newer files are rejected.
pub const VERSION: u64 = 2;
/// First line of a version 1 (text) settings file.
pub const HEADER_V1: &str = "# UR824 Mixer settings v1";

/// A complete or partial mixer state: (parameter id, channel) → value.
pub type State = BTreeMap<(u16, u8), i32>;

/// Parameters that are part of a saved state. Excluded are values that are
/// read-only or derived: meter routing (70/71), sample rate (79, set by the
/// driver), the global solo flag (80, derived from the solo switches) and
/// the +48V state (81, a hardware button).
pub fn restorable(pid: u16) -> bool {
    !matches!(pid, id::PATCH_DAW_METER | id::PATCH_MASTER_METER | id::SYS_FS | id::SYS_SOLO | id::PHANTOM)
}

/// All (id, channel) pairs that make up a full saved state.
pub fn keys() -> impl Iterator<Item = (u16, u8)> {
    PARAMS.iter().filter(|p| restorable(p.id)).flat_map(|p| (0..p.channels).map(move |c| (p.id, c)))
}

/// The state as a settings file (JSON).
pub fn serialize(state: &State) -> String {
    // Values per parameter, indexed by channel.
    let mut by_id: BTreeMap<u16, Vec<Option<i32>>> = BTreeMap::new();
    for (&(pid, ch), &v) in state {
        let values = by_id.entry(pid).or_default();
        let ch = usize::from(ch);
        if values.len() <= ch {
            values.resize(ch + 1, None);
        }
        values[ch] = Some(v);
    }
    let mut out = String::with_capacity(by_id.len() * 120);
    out.push_str(&format!("{{\n  \"format\": {},\n  \"version\": {VERSION},\n  \"parameters\": [", Value::from(FORMAT)));
    for (i, (pid, values)) in by_id.iter().enumerate() {
        let name = Value::from(params::info(*pid).map_or("", |p| p.name));
        let values = values.iter().map(|v| v.map_or("null".to_string(), |v| v.to_string())).collect::<Vec<_>>().join(", ");
        out.push_str(if i == 0 { "\n" } else { ",\n" });
        out.push_str(&format!("    {{\"id\": {pid}, \"name\": {name}, \"values\": [{values}]}}"));
    }
    out.push_str("\n  ]\n}\n");
    out
}

/// Store a value read from a file unless the parameter is unknown, not
/// restorable or the value is out of range (such entries are ignored rather
/// than sent to the device).
fn insert_checked(state: &mut State, pid: u16, ch: u8, v: i32) {
    if let Some(p) = params::info(pid) {
        if restorable(pid) && ch < p.channels && (p.min..=p.max).contains(&v) {
            state.insert((pid, ch), v);
        }
    }
}

/// Read a settings file (JSON, or the version 1 text format).
pub fn parse(text: &str) -> Result<State, String> {
    if text.trim_start().starts_with('{') {
        parse_json(text)
    } else {
        parse_v1(text)
    }
}

fn parse_json(text: &str) -> Result<State, String> {
    let root: Value = serde_json::from_str(text).map_err(|e| format!("invalid JSON: {e}"))?;
    if root.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err("not a UR824 Mixer settings file".into());
    }
    match root.get("version").and_then(Value::as_u64) {
        Some(v) if v > VERSION => return Err(format!("made by a newer UR824 Mixer (format version {v})")),
        Some(_) => {}
        None => return Err("no format version".into()),
    }
    let list = root.get("parameters").and_then(Value::as_array).ok_or("no parameter list")?;
    let mut state = State::new();
    for (n, entry) in list.iter().enumerate() {
        let pid = entry
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|v| u16::try_from(v).ok())
            .ok_or_else(|| format!("parameter {}: missing or invalid id", n + 1))?;
        let values = entry.get("values").and_then(Value::as_array).ok_or_else(|| format!("parameter {pid}: no values"))?;
        for (ch, value) in values.iter().enumerate() {
            if value.is_null() {
                continue;
            }
            let Some(v) = value.as_i64().and_then(|v| i32::try_from(v).ok()) else {
                return Err(format!("parameter {pid}, channel {ch}: invalid value"));
            };
            if let Ok(ch) = u8::try_from(ch) {
                insert_checked(&mut state, pid, ch, v);
            }
        }
    }
    Ok(state)
}

fn parse_v1(text: &str) -> Result<State, String> {
    let mut lines = text.lines();
    match lines.next() {
        Some(h) if h.trim() == HEADER_V1 => {}
        _ => return Err("not a UR824 Mixer settings file".into()),
    }
    let mut state = State::new();
    for (n, line) in lines.enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut it = line.split_whitespace();
        let (Some(a), Some(b), Some(c)) = (it.next(), it.next(), it.next()) else {
            return Err(format!("line {}: expected `id ch value`", n + 2));
        };
        let parsed = (a.parse::<u16>(), b.parse::<u8>(), c.parse::<i32>());
        let (Ok(pid), Ok(ch), Ok(v)) = parsed else {
            return Err(format!("line {}: invalid number", n + 2));
        };
        insert_checked(&mut state, pid, ch, v);
    }
    Ok(state)
}

/// The writes needed to turn `current` into `target`, in a safe order:
/// the digital mode and stereo links first (they change the channel
/// layout), effect removals before effect assignments, the output knob mask
/// before the line levels, the Sweet Spot morph position before the
/// compressor/EQ values it would otherwise overwrite, everything else in id
/// order.
pub fn diff(current: &State, target: &State) -> Vec<(u16, u8, i32)> {
    let mut out: Vec<(u16, u8, i32)> = target
        .iter()
        .filter(|(k, v)| current.get(k) != Some(v))
        .map(|(&(pid, ch), &v)| (pid, ch, v))
        .collect();
    // Moving the morph position makes the DSP overwrite the strip's
    // compressor/EQ values, so after a morph change every saved value of
    // that strip has to be written again.
    let morphed: Vec<u8> = out.iter().filter(|w| w.0 == id::FX_MORPH).map(|w| w.1).collect();
    for strip in morphed {
        for pid in id::FX_COMP_DRIVE..=id::FX_TOTAL_GAIN {
            if pid == id::FX_MORPH || out.iter().any(|w| w.0 == pid && w.1 == strip) {
                continue;
            }
            if let Some(&v) = target.get(&(pid, strip)) {
                out.push((pid, strip, v));
            }
        }
    }
    // Line output levels that follow the OUTPUT LEVEL knob are set by the
    // hardware knob (the device reports its position in 73..76); writing a
    // saved value could make the output suddenly louder than the knob says.
    // Without a saved mask use the device's; if neither is known, treat all
    // outputs as following the knob (never write a level then).
    let knob_mask = target
        .get(&(id::SYS_OUTPUT_KNOB, 0))
        .or_else(|| current.get(&(id::SYS_OUTPUT_KNOB, 0)))
        .copied()
        .unwrap_or(0b1111);
    out.retain(|&(pid, _, _)| {
        !(id::SYS_LINE_LEVEL_BASE..id::SYS_LINE_LEVEL_BASE + 4).contains(&pid)
            || knob_mask & (1 << (pid - id::SYS_LINE_LEVEL_BASE)) == 0
    });
    // Order: layout first; effects are removed from their old channel before
    // they are assigned to a new one (a strip or the amp has one user); the
    // knob mask before the line levels it governs; the morph position before
    // the strip values it would overwrite.
    let rank = |pid: u16, v: i32| match pid {
        id::SYS_DIGITAL_MODE => 0,
        id::CH_PAIR => 1,
        id::CH_FX_INS_PRE | id::CH_FX_INS_POST | id::CH_GTR_INS_PRE | id::CH_GTR_INS_POST if v == 0 => 2,
        id::CH_FX_INS_PRE | id::CH_FX_INS_POST | id::CH_GTR_INS_PRE | id::CH_GTR_INS_POST => 3,
        id::SYS_OUTPUT_KNOB => 4,
        id::FX_MORPH => 5,
        _ => 6,
    };
    out.sort_by_key(|&(pid, ch, v)| (rank(pid, v), pid, ch));
    out
}

/// Parameters of a mix that "Copy Mix" transfers: per input channel the
/// level, pan and on switch, the DAW return's level, balance and on switch,
/// and the REV-X return. Kept are the solo switches (a solo while working on
/// one mix must not end up in a musician's headphone mix) and the mix master,
/// which is the listener's volume.
const MIX_COPY: [fn(usize) -> u16; 8] = [
    params::ch_level,
    params::ch_pan,
    params::ch_on,
    params::daw_level,
    params::daw_bal,
    params::daw_on,
    params::rev_return_on,
    params::rev_return_level,
];

/// The values that make mix `to` a copy of mix `from` (0..3), taken from
/// `state`. Apply them with [`diff`].
pub fn copy_mix(state: &State, from: usize, to: usize) -> State {
    let mut out = State::new();
    for f in MIX_COPY {
        let (src, dst) = (f(from), f(to));
        let Some(p) = params::info(src) else { continue };
        for ch in 0..p.channels {
            if let Some(&v) = state.get(&(src, ch)) {
                out.insert((dst, ch), v);
            }
        }
    }
    out
}

/// Whether a parameter belongs to a *scene*: the mixer and effect settings,
/// as in the device's own `F_CurrentScene` dump block. Not part of a scene are
/// the output routing (56..71, 220), the system settings (73..80) and the
/// head amp (81). The DAW FX bus (41..43), which no dump contains, is mixer
/// state and therefore part of the scene.
pub fn scene_param(pid: u16) -> bool {
    !matches!(pid, 56..=71 | 73..=81 | id::PATCH_LOOPBACK)
}

/// The scene part of a state.
pub fn scene(state: &State) -> State {
    state.iter().filter(|(k, _)| scene_param(k.0)).map(|(k, v)| (*k, *v)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full_state() -> State {
        let mut s = State::new();
        for (n, k) in keys().enumerate() {
            let p = params::info(k.0).unwrap();
            s.insert(k, p.min + (n as i32 % (p.max - p.min + 1)));
        }
        s
    }

    #[test]
    fn copy_mix_copies_the_balance_but_not_solo_or_master() {
        let s = full_state();
        let c = copy_mix(&s, 0, 2);
        // Every copied key belongs to Mix 3 and has the Mix 1 value.
        assert_eq!(c.get(&(params::ch_level(2), 5)), s.get(&(params::ch_level(0), 5)));
        assert_eq!(c.get(&(params::ch_pan(2), 27)), s.get(&(params::ch_pan(0), 27)));
        assert_eq!(c.get(&(params::ch_on(2), 0)), s.get(&(params::ch_on(0), 0)));
        assert_eq!(c.get(&(params::daw_level(2), 0)), s.get(&(params::daw_level(0), 0)));
        assert_eq!(c.get(&(params::rev_return_level(2), 0)), s.get(&(params::rev_return_level(0), 0)));
        assert_eq!(c.len(), 3 * 28 + 3 + 2);
        for &(pid, _) in c.keys() {
            assert!(pid != params::ch_solo(2) && pid != params::daw_solo(2), "solo copied");
            assert!(pid != params::master_level(2) && pid != params::master_on(2), "master copied");
            assert!(![params::ch_level(0), params::ch_level(1), params::ch_level(3)].contains(&pid), "other mix touched");
        }
        // Applied to the state, only Mix 3 changes.
        let mut target = s.clone();
        target.extend(c);
        for (pid, _, _) in diff(&s, &target) {
            assert!(MIX_COPY.iter().any(|f| f(2) == pid), "{pid} changed");
        }
    }

    #[test]
    fn scene_matches_the_devices_scene_block() {
        let msg = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tools/samples/f_current_scene_48k.syx")).unwrap();
        let in_dump: std::collections::HashSet<u16> =
            crate::protocol::decode_bulk(&msg).unwrap().into_iter().map(|v| v.0).collect();
        for p in PARAMS.iter().filter(|p| restorable(p.id)) {
            let fx_bus = (id::DAW_FX_ON..=id::DAW_FX_BAL).contains(&p.id);
            assert_eq!(scene_param(p.id), in_dump.contains(&p.id) || fx_bus, "{} ({})", p.name, p.id);
        }
        let s = scene(&full_state());
        assert!(s.contains_key(&(params::ch_level(0), 0)) && s.contains_key(&(id::CH_FX_INS_POST, 3)));
        assert!(!s.contains_key(&(id::PATCH_PHONES1, 0)) && !s.contains_key(&(id::SYS_DIGITAL_MODE, 0)));
    }

    #[test]
    fn roundtrip() {
        let mut s = State::new();
        s.insert((16, 2), 87);
        s.insert((21, 16), -16);
        s.insert((56, 0), 1);
        assert_eq!(parse(&serialize(&s)).unwrap(), s);
        let full = full_state();
        assert_eq!(parse(&serialize(&full)).unwrap(), full);
        assert_eq!(parse(&serialize(&State::new())).unwrap(), State::new());
    }

    #[test]
    fn file_is_json_with_one_parameter_per_line() {
        let mut s = State::new();
        s.insert((16, 0), 103);
        s.insert((16, 2), 87);
        let text = serialize(&s);
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["format"], FORMAT);
        assert_eq!(v["version"], VERSION);
        assert_eq!(v["parameters"][0]["name"], "ChSendMixBus1Level");
        assert!(text.contains("{\"id\": 16, \"name\": \"ChSendMixBus1Level\", \"values\": [103, null, 87]}"), "{text}");
    }

    #[test]
    fn reads_version_1_text_files() {
        let text = format!("{HEADER_V1}\n# id ch value   name\n16 2 87\tChSendMixBus1Level\n");
        assert_eq!(parse(&text).unwrap().get(&(16, 2)), Some(&87));
    }

    #[test]
    fn rejects_foreign_files_and_bad_values() {
        assert!(parse("hello\n1 2 3\n").is_err());
        assert!(parse("{\"format\": \"something else\", \"version\": 2, \"parameters\": []}").is_err());
        assert!(parse("{\"format\": \"UR824 Mixer settings\", \"version\": 3, \"parameters\": []}").is_err());
        assert!(parse("{\"format\": \"UR824 Mixer settings\", \"version\": 2").is_err());
        let bad = "{\"format\": \"UR824 Mixer settings\", \"version\": 2, \"parameters\": [{\"id\": 16, \"values\": [\"x\"]}]}";
        assert!(parse(bad).is_err());
        // Unknown parameters, excluded ones and out-of-range values are skipped.
        let text = format!("{HEADER_V1}\n16 0 999\n81 0 1\n9999 0 1\n16 40 5\n17 1 100\n");
        let s = parse(&text).unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(s.get(&(17, 1)), Some(&100));
        let json = "{\"format\": \"UR824 Mixer settings\", \"version\": 2, \"parameters\": [\
                    {\"id\": 16, \"values\": [999]}, {\"id\": 81, \"values\": [1]}, {\"id\": 9999, \"values\": [1]},\
                    {\"id\": 17, \"values\": [null, 100]}]}";
        let s = parse(json).unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(s.get(&(17, 1)), Some(&100));
    }

    #[test]
    fn diff_orders_layout_and_morph_first() {
        let current = State::new();
        let mut target = State::new();
        target.insert((id::FX_COMP_ATTACK, 0), 100);
        target.insert((id::FX_MORPH, 0), 30);
        target.insert((id::CH_PAIR, 4), 1);
        target.insert((id::SYS_DIGITAL_MODE, 0), 3);
        let d = diff(&current, &target);
        let order: Vec<u16> = d.iter().map(|w| w.0).collect();
        assert_eq!(order, vec![id::SYS_DIGITAL_MODE, id::CH_PAIR, id::FX_MORPH, id::FX_COMP_ATTACK]);
        let mut same = target.clone();
        same.insert((1, 1), 1);
        assert!(diff(&same, &target).is_empty());
    }

    #[test]
    fn effects_are_removed_before_they_are_reassigned() {
        let mut current = State::new();
        let mut target = State::new();
        current.insert((id::CH_FX_INS_PRE, 5), 3);
        target.insert((id::CH_FX_INS_PRE, 5), 0);
        current.insert((id::CH_FX_INS_PRE, 2), 0);
        target.insert((id::CH_FX_INS_PRE, 2), 3);
        current.insert((id::CH_GTR_INS_PRE, 1), 0);
        target.insert((id::CH_GTR_INS_PRE, 1), 1);
        current.insert((id::CH_GTR_INS_POST, 4), 1);
        target.insert((id::CH_GTR_INS_POST, 4), 0);
        let d = diff(&current, &target);
        let first_assign = d.iter().position(|w| w.2 != 0).unwrap();
        assert!(d[..first_assign].iter().all(|w| w.2 == 0));
        assert_eq!(first_assign, 2);
    }

    #[test]
    fn line_levels_respect_the_knob_mask() {
        let lvl = |n: u16| id::SYS_LINE_LEVEL_BASE + n;
        let mut current = State::new();
        let mut target = State::new();
        // No mask anywhere: never write a level.
        target.insert((lvl(0), 0), 100);
        assert!(diff(&current, &target).is_empty());
        // Mask only on the device: output 1 follows the knob, output 2 is fixed.
        current.insert((id::SYS_OUTPUT_KNOB, 0), 0b0001);
        target.insert((lvl(1), 0), 90);
        assert_eq!(diff(&current, &target), vec![(lvl(1), 0, 90)]);
        // Output 1 switches from knob to fixed: mask first, then its level.
        target.insert((id::SYS_OUTPUT_KNOB, 0), 0);
        let d = diff(&current, &target);
        assert_eq!(d, vec![(id::SYS_OUTPUT_KNOB, 0, 0), (lvl(0), 0, 100), (lvl(1), 0, 90)]);
    }

    #[test]
    fn morph_change_rewrites_strip_values() {
        let mut current = State::new();
        let mut target = State::new();
        current.insert((id::FX_MORPH, 2), 0);
        target.insert((id::FX_MORPH, 2), 60);
        // Same value on both sides, but the morph change would overwrite it.
        current.insert((id::FX_EQ_LOW_GAIN, 2), 180);
        target.insert((id::FX_EQ_LOW_GAIN, 2), 180);
        // Another strip is not affected.
        current.insert((id::FX_EQ_LOW_GAIN, 3), 180);
        target.insert((id::FX_EQ_LOW_GAIN, 3), 180);
        let d = diff(&current, &target);
        assert_eq!(d, vec![(id::FX_MORPH, 2, 60), (id::FX_EQ_LOW_GAIN, 2, 180)]);
    }

    #[test]
    fn knob_controlled_line_levels_are_not_restored() {
        let current = State::new();
        let mut target = State::new();
        target.insert((id::SYS_OUTPUT_KNOB, 0), 0b0001); // Line 1/2 follows the knob
        target.insert((id::SYS_LINE_LEVEL_BASE, 0), 100);
        target.insert((id::SYS_LINE_LEVEL_BASE + 1, 0), 90);
        let d = diff(&current, &target);
        assert!(!d.iter().any(|w| w.0 == id::SYS_LINE_LEVEL_BASE));
        assert!(d.contains(&(id::SYS_LINE_LEVEL_BASE + 1, 0, 90)));
    }

    #[test]
    fn excluded_parameters() {
        assert!(!restorable(id::PHANTOM));
        assert!(!restorable(id::SYS_FS));
        assert!(restorable(id::PATCH_PHONES1));
        assert!(keys().all(|(p, _)| restorable(p)));
    }
}
