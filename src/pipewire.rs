//! Named PipeWire devices for the audio channels of the UR824.
//!
//! PipeWire shows the UR824 as one multichannel source and sink whose
//! channels are called AUX0, AUX1, …. PipeWire cannot rename channels, so this
//! module writes a PipeWire configuration that adds named devices on top of
//! them ("UR824 Analog 1/2", "UR824 Mix 1 (DAW 1/2)", …) with
//! `libpipewire-module-loopback`. They appear in the sound settings and in
//! every application. The streams are passive: the UR824 only runs while
//! something uses one of the devices.
//!
//! Inputs follow the channel links of the mixer: a linked pair is one stereo
//! source ("UR824 Analog 1/2"), an unlinked channel a mono source
//! ("UR824 Analog 1"). The DAW outputs are always stereo (they feed the
//! stereo mixes).
//!
//! Channel order:
//! * Capture: Analog 1–8, then OPTICAL A, then OPTICAL B. Verified at 48 kHz
//!   (a signal on Analog 1 and noise on Analog 3 appeared on AUX0 and AUX2;
//!   the device offers 24/18/18/12 capture channels for the four optical
//!   modes, so an optical port has 8 channels as ADAT and 2 as S/PDIF). At
//!   88.2/96 kHz ADAT carries 4 channels (S/MUX) and at 176.4/192 kHz 2, which
//!   matches the USB channel counts (16/14/14/12 and 12) but is not verified.
//! * Playback (26/18/12 channels): DAW 1/2, 3/4, 5/6, 7/8 feed Mix 1–4, DAW
//!   9/10 the REV-X bus (both verified with the meters), the rest are direct
//!   outputs. Effects do not run at 176.4/192 kHz.

use std::io;
use std::path::PathBuf;
use std::process::Command;

use crate::params::{digital_mode, input_channels, DigitalFormat, DIGITAL_MODE_NAMES, INPUT_PAIRS};

/// What a configuration is made for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// `SysDigitalMode` 0..3.
    pub mode: i32,
    /// `SysFsCode` 0..5.
    pub fs_code: i32,
    /// Linked input pairs (`params::linked_pairs`).
    pub pairs: u32,
}

/// Every input pair linked. Configurations without a `pairs` entry in their
/// marker (UR824 Mixer 1.0.0) have this layout: only stereo devices.
pub const ALL_PAIRS: u32 = (1 << INPUT_PAIRS) - 1;

/// One named stereo (or mono) device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualDevice {
    /// Node name suffix, e.g. `analog-1-2`.
    pub id: String,
    /// Shown name, e.g. `UR824 Analog 1/2`.
    pub description: String,
    /// Channels (AUX index) of the UR824 node.
    pub channels: Vec<usize>,
}

/// 0 = 44.1/48 kHz, 1 = 88.2/96 kHz, 2 = 176.4/192 kHz (from `SysFsCode`).
pub fn rate_class(fs_code: i32) -> usize {
    match fs_code {
        2 | 3 => 1,
        4 | 5 => 2,
        _ => 0,
    }
}

const RATE_NAMES: [&str; 3] = ["44.1/48 kHz", "88.2/96 kHz", "176.4/192 kHz"];

fn optical_channels(fmt: DigitalFormat, class: usize) -> usize {
    match (fmt, class) {
        (DigitalFormat::Adat, 0) => 8,
        (DigitalFormat::Adat, 1) => 4,
        _ => 2,
    }
}

/// Capture channels the UR824 provides for a digital mode and rate.
pub fn capture_channel_count(mode: i32, fs_code: i32) -> usize {
    let (a, b) = digital_mode(mode);
    let class = rate_class(fs_code);
    8 + optical_channels(a, class) + optical_channels(b, class)
}

/// Playback channels the UR824 provides at a rate.
pub fn playback_channel_count(fs_code: i32) -> usize {
    [26, 18, 12][rate_class(fs_code)]
}

fn pairs(first: usize, count: usize) -> impl Iterator<Item = (usize, usize)> {
    (0..count / 2).map(move |k| (first + 2 * k, 2 * k + 1))
}

/// Capture channel (AUX index) that carries mixer input `ch` (0..27, see
/// `params::input_channels`), or `None` when the input is not recorded in
/// this digital mode and rate (e.g. ADAT 5–8 at 96 kHz).
pub fn capture_aux(mode: i32, fs_code: i32, ch: u8) -> Option<usize> {
    let (a, b) = digital_mode(mode);
    let class = rate_class(fs_code);
    let ch = usize::from(ch);
    if ch < 8 {
        return Some(ch);
    }
    let mut next = 8;
    for (fmt, adat_base, spdif_base) in [(a, 8, 16), (b, 18, 26)] {
        let count = optical_channels(fmt, class);
        let base = match fmt {
            DigitalFormat::Adat => adat_base,
            DigitalFormat::Spdif => spdif_base,
        };
        if (base..base + count).contains(&ch) {
            return Some(next + ch - base);
        }
        next += count;
    }
    None
}

/// Node name suffix and shown name of mixer input `ch` alone, or of the
/// stereo pair that starts at `ch`.
fn input_names(ch: u8, stereo: bool) -> (String, String) {
    match ch {
        0..=7 => {
            let n = ch + 1;
            if stereo {
                (format!("analog-{n}-{}", n + 1), format!("UR824 Analog {n}/{}", n + 1))
            } else {
                (format!("analog-{n}"), format!("UR824 Analog {n}"))
            }
        }
        16 | 17 | 26 | 27 => {
            let port = if ch < 26 { "A" } else { "B" };
            let p = port.to_lowercase();
            let side = if ch % 2 == 0 { "L" } else { "R" };
            if stereo {
                (format!("spdif-{p}"), format!("UR824 S/PDIF {port}"))
            } else {
                (format!("spdif-{p}-{}", side.to_lowercase()), format!("UR824 S/PDIF {port} {side}"))
            }
        }
        _ => {
            let (port, k) = if ch < 16 { ("A", ch - 7) } else { ("B", ch - 17) };
            let p = port.to_lowercase();
            if stereo {
                (format!("adat-{p}-{k}-{}", k + 1), format!("UR824 ADAT {port} {k}/{}", k + 1))
            } else {
                (format!("adat-{p}-{k}"), format!("UR824 ADAT {port} {k}"))
            }
        }
    }
}

/// The named capture devices (sources): a stereo device for each linked
/// pair, a mono device for each other recorded input – as the mixer shows
/// them.
pub fn capture_devices(layout: &Layout) -> Vec<VirtualDevice> {
    let inputs: Vec<(u8, usize)> = input_channels(layout.mode)
        .iter()
        .filter_map(|c| capture_aux(layout.mode, layout.fs_code, c.ch).map(|aux| (c.ch, aux)))
        .collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < inputs.len() {
        let (ch, aux) = inputs[i];
        let linked = layout.pairs & (1 << (ch / 2)) != 0;
        let partner = inputs.get(i + 1).filter(|&&(p, _)| ch % 2 == 0 && p == ch + 1 && linked);
        let (channels, stereo) = match partner {
            Some(&(_, aux2)) => (vec![aux, aux2], true),
            None => (vec![aux], false),
        };
        let (id, description) = input_names(ch, stereo);
        i += channels.len();
        out.push(VirtualDevice { id, description, channels });
    }
    out
}

/// The named playback devices (sinks).
pub fn playback_devices(fs_code: i32) -> Vec<VirtualDevice> {
    let class = rate_class(fs_code);
    pairs(0, playback_channel_count(fs_code))
        .map(|(aux, n)| {
            let (id, description) = match n {
                1 | 3 | 5 | 7 => {
                    let mix = n / 2 + 1;
                    (format!("mix-{mix}"), format!("UR824 Mix {mix} (DAW {n}/{})", n + 1))
                }
                9 if class < 2 => ("revx".to_string(), "UR824 REV-X Send (DAW 9/10)".to_string()),
                _ => (format!("daw-{n}-{}", n + 1), format!("UR824 DAW Out {n}/{}", n + 1)),
            };
            VirtualDevice { id, description, channels: vec![aux, aux + 1] }
        })
        .collect()
}

/// A PipeWire node of the UR824 (the multichannel source or sink).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub name: String,
    pub channels: Option<usize>,
    /// `object.serial`. A stream must name its target by serial to use
    /// `node.dont-fallback` (WirePlumber 0.5 does not find it by name then).
    pub serial: Option<u32>,
}

/// The UR824's multichannel nodes in the running PipeWire.
#[derive(Clone, Debug, Default)]
pub struct Nodes {
    pub input: Option<Node>,
    pub output: Option<Node>,
}

fn pw_cli(args: &[&str]) -> io::Result<String> {
    let out = Command::new("pw-cli").args(args).output()?;
    if !out.status.success() {
        return Err(io::Error::other(String::from_utf8_lossy(&out.stderr).trim().to_string()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Value of `key = "value"` lines as printed by `pw-cli`.
fn props<'a>(text: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    text.lines().filter_map(move |l| {
        let (k, v) = l.trim().trim_start_matches('*').trim().split_once(" = ")?;
        (k.trim() == key).then(|| v.trim().trim_matches('"'))
    })
}

/// Pick the UR824 nodes from `pw-cli ls Node` output. Prefers the
/// "multichannel" (or "pro") profile nodes of the card.
fn pick_nodes(list: &str) -> (Option<String>, Option<String>) {
    let names: Vec<&str> = props(list, "node.name").filter(|n| n.contains("UR824")).collect();
    let pick = |prefix: &str| {
        let mut c: Vec<&str> = names.iter().copied().filter(|n| n.starts_with(prefix)).collect();
        c.sort_by_key(|n| !(n.contains("multichannel") || n.contains("pro-")));
        c.first().map(|s| s.to_string())
    };
    (pick("alsa_input."), pick("alsa_output."))
}

/// Find the UR824 nodes (and their channel counts) with `pw-cli`.
pub fn find_nodes() -> io::Result<Nodes> {
    let list = pw_cli(&["ls", "Node"])?;
    let (input, output) = pick_nodes(&list);
    let node = |name: Option<String>| {
        name.map(|name| {
            let info = pw_cli(&["info", &name]).unwrap_or_default();
            let channels = props(&info, "audio.channels").next().and_then(|v| v.parse().ok());
            let serial = props(&info, "object.serial").next().and_then(|v| v.parse().ok());
            Node { name, channels, serial }
        })
    };
    Ok(Nodes { input: node(input), output: node(output) })
}

/// `$XDG_CONFIG_HOME/pipewire/pipewire.conf.d/ur824-mixer.conf`.
pub fn config_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    base.join("pipewire").join("pipewire.conf.d").join("ur824-mixer.conf")
}

const MARKER: &str = "# ur824-mixer:";

/// The layout an installed configuration was made for.
pub fn installed() -> Option<Layout> {
    let text = std::fs::read_to_string(config_path()).ok()?;
    parse_marker(&text)
}

fn parse_marker(text: &str) -> Option<Layout> {
    let line = text.lines().find(|l| l.starts_with(MARKER))?;
    let (mut mode, mut fs_code, mut pairs) = (None, None, ALL_PAIRS);
    for kv in line[MARKER.len()..].split_whitespace() {
        match kv.split_once('=') {
            Some(("mode", v)) => mode = v.parse().ok(),
            Some(("rate", v)) => fs_code = v.parse().ok(),
            Some(("pairs", v)) => pairs = v.parse().ok()?,
            _ => {}
        }
    }
    Some(Layout { mode: mode?, fs_code: fs_code?, pairs })
}

/// Short description of a configuration, e.g. "A:ADAT B:S/PDIF, 44.1/48 kHz".
pub fn describe(mode: i32, fs_code: i32) -> String {
    let m = DIGITAL_MODE_NAMES.get(mode.clamp(0, 3) as usize).copied().unwrap_or("?");
    format!("{m}, {}", RATE_NAMES[rate_class(fs_code)])
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn positions(channels: &[usize]) -> String {
    channels.iter().map(|c| format!("AUX{c}")).collect::<Vec<_>>().join(" ")
}

/// Positions of a device's own (playback or capture) side.
fn own_positions(channels: &[usize]) -> &'static str {
    if channels.len() == 1 {
        "MONO"
    } else {
        "FL FR"
    }
}

/// The PipeWire configuration (a `pipewire.conf.d` fragment).
pub fn config(layout: &Layout, input_node: &str, output_node: &str) -> String {
    let Layout { mode, fs_code, pairs } = *layout;
    let mut s = String::new();
    s.push_str("# Named devices for the Steinberg UR824 – generated by UR824 Mixer.\n");
    s.push_str(&format!("{MARKER} mode={mode} rate={fs_code} pairs={pairs}\n"));
    s.push_str(&format!(
        "# Made for: {}, inputs mono/stereo as linked in the mixer. Changes to this file are overwritten.\n",
        describe(mode, fs_code)
    ));
    s.push_str("# To remove the devices, delete this file and restart PipeWire:\n");
    s.push_str("#   systemctl --user restart pipewire.service pipewire-pulse.service wireplumber.service\n\n");
    s.push_str("context.modules = [\n");
    for d in capture_devices(layout) {
        s.push_str(&format!(
            "  {{ name = libpipewire-module-loopback\n    args = {{\n      node.description = {desc}\n      \
             capture.props = {{\n        node.name = \"ur824.capture.{id}.in\"\n        target.object = {target}\n        \
             audio.position = [ {pos} ]\n        stream.dont-remix = true\n        node.passive = true\n      }}\n      \
             playback.props = {{\n        node.name = \"ur824.capture.{id}\"\n        media.class = \"Audio/Source\"\n        \
             audio.position = [ {own} ]\n      }}\n    }}\n  }}\n",
            desc = quote(&d.description),
            id = d.id,
            target = quote(input_node),
            pos = positions(&d.channels),
            own = own_positions(&d.channels),
        ));
    }
    for d in playback_devices(fs_code) {
        s.push_str(&format!(
            "  {{ name = libpipewire-module-loopback\n    args = {{\n      node.description = {desc}\n      \
             capture.props = {{\n        node.name = \"ur824.playback.{id}\"\n        media.class = \"Audio/Sink\"\n        \
             audio.position = [ FL FR ]\n      }}\n      \
             playback.props = {{\n        node.name = \"ur824.playback.{id}.out\"\n        target.object = {target}\n        \
             audio.position = [ {pos} ]\n        stream.dont-remix = true\n        node.passive = true\n      }}\n    }}\n  }}\n",
            desc = quote(&d.description),
            id = d.id,
            target = quote(output_node),
            pos = positions(&d.channels),
        ));
    }
    s.push_str("]\n");
    s
}

/// Write the configuration. It takes effect when PipeWire is restarted.
pub fn install(text: &str) -> io::Result<PathBuf> {
    let path = config_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

/// Delete the configuration (if any). Returns whether a file was removed.
pub fn remove() -> io::Result<bool> {
    match std::fs::remove_file(config_path()) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Restart PipeWire so that it reads the configuration (audio stops for a
/// moment).
pub fn restart() -> io::Result<()> {
    let status = Command::new("systemctl")
        .args(["--user", "restart", "pipewire.service", "pipewire-pulse.service", "wireplumber.service"])
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("systemctl exited with {status}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[VirtualDevice]) -> Vec<&str> {
        v.iter().map(|d| d.description.as_str()).collect()
    }

    fn stereo(mode: i32, fs_code: i32) -> Layout {
        Layout { mode, fs_code, pairs: ALL_PAIRS }
    }

    #[test]
    fn capture_layout_follows_the_digital_mode() {
        // Channel counts as offered by the device at 48 kHz.
        assert_eq!([0, 1, 2, 3].map(|m| capture_channel_count(m, 1)), [24, 18, 18, 12]);
        assert_eq!([0, 1, 2, 3].map(|m| capture_channel_count(m, 3)), [16, 14, 14, 12]);
        assert_eq!(capture_channel_count(0, 5), 12);
        // S/PDIF on both ports (the test unit): 8 analog + 2 + 2.
        let d = capture_devices(&stereo(3, 1));
        assert_eq!(
            names(&d),
            ["UR824 Analog 1/2", "UR824 Analog 3/4", "UR824 Analog 5/6", "UR824 Analog 7/8", "UR824 S/PDIF A", "UR824 S/PDIF B"]
        );
        assert_eq!(d[0].channels, [0, 1]);
        assert_eq!(d[4].channels, [8, 9]);
        assert_eq!(d[5].channels, [10, 11]);
        // ADAT A, S/PDIF B.
        let d = capture_devices(&stereo(1, 1));
        assert_eq!(d.len(), 4 + 4 + 1);
        assert_eq!(d[4].description, "UR824 ADAT A 1/2");
        assert_eq!(d[7].channels, [14, 15]);
        assert_eq!(d[8].description, "UR824 S/PDIF B");
        assert_eq!(d[8].channels, [16, 17]);
        // Every capture channel belongs to exactly one device, in order, for
        // any channel links.
        for mode in 0..4 {
            for fs in 0..6 {
                let n = capture_channel_count(mode, fs);
                for pairs in [0, ALL_PAIRS, 0b01_0101_0101_0101, 0b10_1010_1010_1010] {
                    let used: Vec<usize> =
                        capture_devices(&Layout { mode, fs_code: fs, pairs }).into_iter().flat_map(|d| d.channels).collect();
                    assert_eq!(used, (0..n).collect::<Vec<_>>(), "mode {mode} fs {fs} pairs {pairs:b}");
                }
            }
        }
    }

    #[test]
    fn unlinked_inputs_are_mono_devices() {
        // Analog 1/2 and S/PDIF B unlinked, the rest linked (S/PDIF on both ports).
        let pairs = ALL_PAIRS & !(1 << 0) & !(1 << 13);
        let d = capture_devices(&Layout { mode: 3, fs_code: 1, pairs });
        assert_eq!(
            names(&d),
            [
                "UR824 Analog 1",
                "UR824 Analog 2",
                "UR824 Analog 3/4",
                "UR824 Analog 5/6",
                "UR824 Analog 7/8",
                "UR824 S/PDIF A",
                "UR824 S/PDIF B L",
                "UR824 S/PDIF B R"
            ]
        );
        assert_eq!((d[0].id.as_str(), d[0].channels.as_slice()), ("analog-1", &[0][..]));
        assert_eq!((d[7].id.as_str(), d[7].channels.as_slice()), ("spdif-b-r", &[11][..]));
        // ADAT A: pair 3/4 (bit 5) unlinked.
        let d = capture_devices(&Layout { mode: 1, fs_code: 1, pairs: ALL_PAIRS & !(1 << 5) });
        assert_eq!(names(&d)[4..8], ["UR824 ADAT A 1/2", "UR824 ADAT A 3", "UR824 ADAT A 4", "UR824 ADAT A 5/6"]);
        // Nothing linked: one device per capture channel.
        assert_eq!(capture_devices(&Layout { mode: 0, fs_code: 1, pairs: 0 }).len(), 24);
    }

    #[test]
    fn capture_aux_matches_the_named_devices() {
        use crate::params::input_channels;
        // S/PDIF on both ports at 48 kHz: 8 analog + A L/R + B L/R.
        assert_eq!(capture_aux(3, 1, 0), Some(0));
        assert_eq!(capture_aux(3, 1, 16), Some(8));
        assert_eq!(capture_aux(3, 1, 27), Some(11));
        assert_eq!(capture_aux(3, 1, 8), None); // ADAT A 1 does not exist
        // ADAT A, S/PDIF B at 48 kHz.
        assert_eq!(capture_aux(1, 1, 15), Some(15));
        assert_eq!(capture_aux(1, 1, 26), Some(16));
        // ADAT at 96 kHz carries 4 channels per port.
        assert_eq!(capture_aux(0, 3, 11), Some(11));
        assert_eq!(capture_aux(0, 3, 12), None);
        assert_eq!(capture_aux(0, 3, 18), Some(12));
        // Every mixer input that has a capture channel gets a distinct one
        // within the device's channel count.
        for mode in 0..4 {
            for fs in 0..6 {
                let n = capture_channel_count(mode, fs);
                let mut seen: Vec<usize> =
                    input_channels(mode).iter().filter_map(|c| capture_aux(mode, fs, c.ch)).collect();
                assert!(seen.iter().all(|&a| a < n), "mode {mode} fs {fs}");
                let len = seen.len();
                seen.sort_unstable();
                seen.dedup();
                assert_eq!(seen.len(), len, "mode {mode} fs {fs}");
                assert_eq!(len, n, "mode {mode} fs {fs}");
            }
        }
    }

    #[test]
    fn playback_layout() {
        let d = playback_devices(1);
        assert_eq!(d.len(), 13);
        assert_eq!(d[0].description, "UR824 Mix 1 (DAW 1/2)");
        assert_eq!(d[3].description, "UR824 Mix 4 (DAW 7/8)");
        assert_eq!(d[4].description, "UR824 REV-X Send (DAW 9/10)");
        assert_eq!(d[4].channels, [8, 9]);
        assert_eq!(d[12].description, "UR824 DAW Out 25/26");
        assert_eq!(d[12].channels, [24, 25]);
        // No REV-X at 176.4/192 kHz.
        let d = playback_devices(5);
        assert_eq!(d.len(), 6);
        assert_eq!(d[4].description, "UR824 DAW Out 9/10");
    }

    #[test]
    fn config_text() {
        let layout = Layout { mode: 3, fs_code: 1, pairs: ALL_PAIRS & !1 };
        let c = config(&layout, "alsa_input.usb-X_UR824-01.multichannel-input", "alsa_output.usb-X_UR824-01.multichannel-output");
        assert_eq!(parse_marker(&c), Some(layout));
        assert_eq!(c.matches("libpipewire-module-loopback").count(), 7 + 13);
        assert!(c.contains("node.description = \"UR824 Analog 1\""));
        assert!(c.contains("node.description = \"UR824 Analog 3/4\""));
        assert!(c.contains("audio.position = [ AUX10 AUX11 ]"));
        // Mono inputs are mono sources, stereo inputs and DAW outputs stereo.
        assert_eq!(c.matches("audio.position = [ MONO ]").count(), 2);
        assert_eq!(c.matches("audio.position = [ FL FR ]").count(), 5 + 13);
        assert!(c.contains("target.object = \"alsa_input.usb-X_UR824-01.multichannel-input\""));
        assert_eq!(c.matches('{').count(), c.matches('}').count());
        assert_eq!(c.matches('[').count(), c.matches(']').count());
    }

    #[test]
    fn markers_of_1_0_0_mean_all_stereo() {
        assert_eq!(parse_marker("# ur824-mixer: mode=3 rate=1\n"), Some(stereo(3, 1)));
        assert_eq!(parse_marker("# ur824-mixer: mode=3 rate=1 pairs=5\n").map(|l| l.pairs), Some(5));
        assert_eq!(parse_marker("# ur824-mixer: mode=3 rate=1 pairs=x\n"), None);
    }

    #[test]
    fn nodes_are_picked_from_pw_cli_output() {
        let list = "\tid 63, type PipeWire:Interface:Node/3\n \t\tnode.name = \"alsa_input.usb-Yamaha_Corporation_Steinberg_UR824-01.multichannel-input\"\n\
                    \tid 64, type PipeWire:Interface:Node/3\n \t\tnode.name = \"alsa_output.usb-Yamaha_Corporation_Steinberg_UR824-01.multichannel-output\"\n\
                    \tid 70, type PipeWire:Interface:Node/3\n \t\tnode.name = \"alsa_output.pci-0000_00_1f.3.analog-stereo\"\n\
                    \tid 90, type PipeWire:Interface:Node/3\n \t\tnode.name = \"ur824.capture.analog-1-2\"\n";
        let (i, o) = pick_nodes(list);
        assert_eq!(i.as_deref(), Some("alsa_input.usb-Yamaha_Corporation_Steinberg_UR824-01.multichannel-input"));
        assert_eq!(o.as_deref(), Some("alsa_output.usb-Yamaha_Corporation_Steinberg_UR824-01.multichannel-output"));
        assert_eq!(props("*\t\taudio.channels = \"12\"", "audio.channels").next(), Some("12"));
    }
}
