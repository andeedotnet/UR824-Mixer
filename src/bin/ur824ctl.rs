//! `ur824ctl` – command line access to the UR824 DSP mixer.
//!
//! ```text
//! ur824ctl info                 firmware versions and control port
//! ur824ctl get <id> [ch]        read a parameter
//! ur824ctl set <id> <ch> <val>  write a parameter (and read it back)
//! ur824ctl dump                 read every known parameter
//! ur824ctl meters [seconds]     print input/DAW/master levels in dBFS
//! ur824ctl pipewire [--install | --remove] [--mode M --rate R [--pairs P]]
//!                               named PipeWire devices (print, install, remove);
//!                               without --mode/--rate the layout is read from the
//!                               device. P: bit mask of linked input pairs (default:
//!                               all linked, i.e. stereo devices)
//! ```

use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use ur824_mixer::device::{Device, DeviceEvent};
use ur824_mixer::params::{self, PARAMS};
use ur824_mixer::protocol::meter_db;

fn wait_param(rx: &Receiver<DeviceEvent>, id: u16, ch: u8, timeout: Duration) -> Option<i32> {
    let end = Instant::now() + timeout;
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(DeviceEvent::Param { id: i, ch: c, value }) if i == id && c == ch => return Some(value),
            Ok(DeviceEvent::Disconnected(r)) => {
                eprintln!("disconnected: {r}");
                return None;
            }
            Ok(_) => {}
            Err(_) => return None,
        }
    }
    None
}

fn name(id: u16) -> &'static str {
    params::info(id).map(|p| p.name).unwrap_or("?")
}

fn usage() -> ExitCode {
    eprintln!(
        "usage: ur824ctl info | get <id> [ch] | set <id> <ch> <value> | dump | meters [seconds]\n       \
         ur824ctl pipewire [--install | --remove] [--mode 0-3 --rate 0-5 [--pairs 0-16383]]"
    );
    ExitCode::from(2)
}

/// Parse and check `<id> [ch] [value]` against the parameter table.
fn param_args(args: &[String], need_value: bool) -> Result<(u16, u8, i32), String> {
    let field = |i: usize, what: &str| -> Result<Option<i64>, String> {
        match args.get(i) {
            None => Ok(None),
            Some(s) => s.parse::<i64>().map(Some).map_err(|_| format!("invalid {what}: {s}")),
        }
    };
    let id = field(1, "parameter id")?.ok_or("missing parameter id")?;
    let p = u16::try_from(id).ok().and_then(params::info).ok_or(format!("unknown parameter id {id}"))?;
    let ch = field(2, "channel")?.unwrap_or(0);
    if !(0..i64::from(p.channels)).contains(&ch) {
        return Err(format!("{} ({}) has channels 0..{}, not {ch}", p.id, p.name, p.channels - 1));
    }
    let value = if need_value {
        let v = field(3, "value")?.ok_or("missing value")?;
        if !(i64::from(p.min)..=i64::from(p.max)).contains(&v) {
            return Err(format!("{} ({}) takes {}..{}, not {v}", p.id, p.name, p.min, p.max));
        }
        v as i32
    } else {
        0
    };
    Ok((p.id, ch as u8, value))
}

/// Read the digital mode (77), the sample rate code (79) and the channel
/// links (0) from the device.
fn device_layout() -> Result<ur824_mixer::pipewire::Layout, String> {
    let (tx, rx) = mpsc::channel();
    let dev = Device::open(tx).map_err(|e| format!("{e}\n(or give --mode and --rate)"))?;
    let get = |id: u16, ch: u8| {
        dev.request(id, ch);
        wait_param(&rx, id, ch, Duration::from_secs(2)).ok_or(format!("no reply for parameter {id} [{ch}]"))
    };
    let mode = get(params::id::SYS_DIGITAL_MODE, 0)?;
    let fs_code = get(params::id::SYS_FS, 0)?;
    let mut links = std::collections::HashMap::new();
    for p in 0..params::INPUT_PAIRS {
        links.insert(p * 2, get(params::id::CH_PAIR, p * 2)?);
    }
    let pairs = params::linked_pairs(|_, ch| links.get(&ch).copied().unwrap_or(0));
    Ok(ur824_mixer::pipewire::Layout { mode, fs_code, pairs })
}

/// `ur824ctl pipewire`: print, install or remove the named PipeWire devices.
fn pipewire(args: &[String]) -> ExitCode {
    use ur824_mixer::pipewire as pw;
    let flag = |f: &str| args.iter().any(|a| a == f);
    let opt = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).and_then(|v| v.parse::<i32>().ok());
    if flag("--remove") {
        return match pw::remove() {
            Ok(true) => {
                println!("Removed {}. Restart PipeWire to apply:", pw::config_path().display());
                println!("  systemctl --user restart pipewire.service pipewire-pulse.service wireplumber.service");
                ExitCode::SUCCESS
            }
            Ok(false) => {
                println!("Nothing installed.");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("ur824ctl: {e}");
                ExitCode::FAILURE
            }
        };
    }
    let layout = match (opt("--mode"), opt("--rate"), opt("--pairs")) {
        (Some(mode), Some(fs_code), pairs) if (0..=3).contains(&mode) && (0..=5).contains(&fs_code) => {
            let pairs = pairs.map_or(Some(pw::ALL_PAIRS), |p| u32::try_from(p).ok().filter(|&p| p <= pw::ALL_PAIRS));
            let Some(pairs) = pairs else { return usage() };
            pw::Layout { mode, fs_code, pairs }
        }
        (None, None, None) => match device_layout() {
            Ok(v) => v,
            Err(e) => {
                eprintln!("ur824ctl: {e}");
                return ExitCode::FAILURE;
            }
        },
        _ => return usage(),
    };
    let (mode, rate) = (layout.mode, layout.fs_code);
    let nodes = match pw::find_nodes() {
        Ok(n) => n,
        Err(e) => {
            eprintln!("ur824ctl: cannot ask PipeWire (pw-cli): {e}");
            return ExitCode::FAILURE;
        }
    };
    let (Some(input), Some(output)) = (nodes.input, nodes.output) else {
        eprintln!("ur824ctl: PipeWire shows no UR824 source and sink (is the card profile switched off?)");
        return ExitCode::FAILURE;
    };
    let need = pw::capture_channel_count(mode, rate);
    if input.channels.is_some_and(|n| n != need) {
        eprintln!(
            "ur824ctl: warning: PipeWire opened the UR824 with {} capture channels, but {} needs {need}. \
             Restart PipeWire after changing the optical format.",
            input.channels.unwrap_or(0),
            pw::describe(mode, rate)
        );
    }
    let text = pw::config(&layout, &input.name, &output.name);
    if !flag("--install") {
        print!("{text}");
        return ExitCode::SUCCESS;
    }
    match pw::install(&text) {
        Ok(path) => {
            println!("Installed {} ({}).", path.display(), pw::describe(mode, rate));
            println!("Restart PipeWire to apply (audio stops for a moment):");
            println!("  systemctl --user restart pipewire.service pipewire-pulse.service wireplumber.service");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("ur824ctl: {e}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else { return usage() };
    if cmd == "pipewire" {
        return pipewire(&args[1..]);
    }
    // Check the arguments before touching the device.
    let target = match cmd.as_str() {
        "get" | "set" => match param_args(&args, cmd == "set") {
            Ok(t) => Some(t),
            Err(e) => {
                eprintln!("ur824ctl: {e}");
                return usage();
            }
        },
        "info" | "dump" | "meters" => None,
        _ => return usage(),
    };
    let (tx, rx) = mpsc::channel();
    let dev = match Device::open(tx) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let num = |i: usize| args.get(i).and_then(|s| s.parse::<i64>().ok());

    match cmd.as_str() {
        "info" => {
            let end = Instant::now() + Duration::from_secs(2);
            while let Some(left) = end.checked_duration_since(Instant::now()) {
                if let Ok(DeviceEvent::Firmware(f)) = rx.recv_timeout(left) {
                    println!("port:     {} (ALSA card {})", dev.path.display(), dev.card);
                    for (n, v) in f {
                        println!("{n:9} {v}");
                    }
                    return ExitCode::SUCCESS;
                }
            }
            eprintln!("no firmware reply");
            ExitCode::FAILURE
        }
        "get" => {
            let Some((id, ch, _)) = target else { return usage() };
            dev.request(id, ch);
            match wait_param(&rx, id, ch, Duration::from_secs(1)) {
                Some(v) => {
                    println!("{id} {} [{ch}] = {v}", name(id));
                    ExitCode::SUCCESS
                }
                None => {
                    eprintln!("no reply");
                    ExitCode::FAILURE
                }
            }
        }
        "set" => {
            let Some((id, ch, v)) = target else { return usage() };
            dev.set(id, ch, v);
            dev.request(id, ch);
            match wait_param(&rx, id, ch, Duration::from_secs(1)) {
                Some(r) => {
                    println!("{id} {} [{ch}] = {r}{}", name(id), if r == v { "" } else { "  (device kept a different value)" });
                    if r == v { ExitCode::SUCCESS } else { ExitCode::FAILURE }
                }
                None => {
                    eprintln!("no reply");
                    ExitCode::FAILURE
                }
            }
        }
        "dump" => {
            let total: usize = PARAMS.iter().map(|p| usize::from(p.channels)).sum();
            let mut got = std::collections::BTreeMap::new();
            // Fast path: one bulk dump (up to three attempts) plus params 41..43.
            for _ in 0..3 {
                dev.request_state();
                let end = Instant::now() + Duration::from_secs(3);
                let mut done = false;
                while let Some(left) = end.checked_duration_since(Instant::now()) {
                    match rx.recv_timeout(left) {
                        Ok(DeviceEvent::Bulk(vals)) => {
                            for (id, ch, v) in vals {
                                if params::info(id).is_some_and(|p| ch < p.channels) {
                                    got.insert((id, ch), v);
                                }
                            }
                            done = true;
                        }
                        Ok(DeviceEvent::Param { id, ch, value }) => {
                            got.insert((id, ch), value);
                        }
                        Ok(DeviceEvent::BulkError(e)) => {
                            eprintln!("{e}");
                            break;
                        }
                        _ => {}
                    }
                    if done && (41..=43).all(|id| got.contains_key(&(id, 0))) {
                        break;
                    }
                }
                if done {
                    break;
                }
            }
            // The device may drop a few replies while streaming meters: retry.
            for attempt in 0..4 {
                if got.len() == total {
                    break;
                }
                {
                    for p in PARAMS {
                        for c in 0..p.channels {
                            if !got.contains_key(&(p.id, c)) {
                                dev.request(p.id, c);
                            }
                        }
                    }
                }
                let end = Instant::now() + Duration::from_secs(if attempt == 0 { 3 } else { 2 });
                while got.len() < total {
                    let Some(left) = end.checked_duration_since(Instant::now()) else { break };
                    if let Ok(DeviceEvent::Param { id, ch, value }) = rx.recv_timeout(left) {
                        got.insert((id, ch), value);
                    }
                }
                if got.len() == total {
                    break;
                }
            }
            for p in PARAMS {
                let vals: Vec<String> =
                    (0..p.channels).map(|c| got.get(&(p.id, c)).map_or("?".into(), |v| v.to_string())).collect();
                println!("{:3} {:24} {}", p.id, p.name, vals.join(" "));
            }
            if got.len() < total {
                eprintln!("{} of {total} values received", got.len());
            }
            ExitCode::SUCCESS
        }
        "meters" => {
            let secs = num(1).unwrap_or(5).max(1) as u64;
            let end = Instant::now() + Duration::from_secs(secs);
            let fmt = |raw: u32| meter_db(raw).map_or("  -inf".into(), |d| format!("{d:6.1}"));
            let mut last = Instant::now() - Duration::from_secs(1);
            while let Some(left) = end.checked_duration_since(Instant::now()) {
                if let Ok(DeviceEvent::Meters(m)) = rx.recv_timeout(left) {
                    if last.elapsed() < Duration::from_millis(250) {
                        continue;
                    }
                    last = Instant::now();
                    let inputs: Vec<String> = (0..8).map(|c| fmt(m[c * 2])).collect();
                    println!(
                        "in1-8 {} | DAW {} {} | master {} {}",
                        inputs.join(""),
                        fmt(m[56]),
                        fmt(m[58]),
                        fmt(m[60]),
                        fmt(m[62])
                    );
                }
            }
            ExitCode::SUCCESS
        }
        _ => usage(),
    }
}
