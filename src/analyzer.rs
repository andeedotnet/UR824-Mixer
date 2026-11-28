//! Spectrum analyzer for one input of the UR824 (mono or a stereo pair).
//!
//! The DSP's meter stream only carries levels, so the spectrum is computed
//! from the recorded audio. `pw-record` captures just the wanted channels of
//! the UR824's multichannel PipeWire source and writes raw float samples to a
//! pipe. A thread reads them, runs a Hann-windowed FFT and reduces it to
//! 1/24-octave bands, which the UI polls.
//!
//! Found while testing with PipeWire 1.6 / WirePlumber 0.5:
//! * `--channel-map AUX3` is read as a layout of three AUX channels; a single
//!   channel has to be written `AUX3,`.
//! * With `stream.dont-remix` the stream's `input_AUXn` port is linked to the
//!   source's `capture_AUXn`, so exactly the wanted channels are captured.
//! * `node.dont-fallback` only works when the target is given by serial (by
//!   name the target is reported as not found). Without it a missing target
//!   silently falls back to the default source.
//! * Without `--raw`, pw-record writes an AU header before the samples.

use std::f64::consts::PI;
use std::io::{self, Read};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use crate::pipewire;

pub const BANDS_PER_OCTAVE: usize = 24;
/// Ten octaves from 20 Hz.
pub const BANDS: usize = 10 * BANDS_PER_OCTAVE;
const F_LOW: f64 = 20.0;
/// Level of a band without signal (dBFS).
pub const FLOOR_DB: f32 = -140.0;
/// Fall speed of the bands.
const RELEASE_DB_PER_S: f32 = 36.0;
/// Share of a rise applied per analysis step (smooths flicker).
const ATTACK: f32 = 0.6;
/// Pause before a failed capture is tried again.
const RETRY: Duration = Duration::from_secs(2);

const STREAM_PROPS: &str = "{ node.name = \"ur824-mixer.analyzer\" node.description = \"UR824 Mixer Analyzer\" \
                            stream.dont-remix = true node.dont-fallback = true node.dont-reconnect = true \
                            node.dont-move = true }";

/// Centre frequency of band `i`.
pub fn band_center(i: usize) -> f64 {
    F_LOW * 2f64.powf((i as f64 + 0.5) / BANDS_PER_OCTAVE as f64)
}

/// FFT length for a sample rate: about 6 Hz resolution (170 ms) at any rate.
fn fft_size(rate: u32) -> usize {
    match rate {
        0..=48_000 => 8192,
        48_001..=96_000 => 16384,
        _ => 32768,
    }
}

// ---------------------------------------------------------------------------
// FFT

/// Iterative radix-2 FFT of a fixed power-of-two length.
pub struct Fft {
    n: usize,
    rev: Vec<usize>,
    twiddle: Vec<(f64, f64)>,
}

impl Fft {
    pub fn new(n: usize) -> Self {
        assert!(n.is_power_of_two() && n >= 2, "FFT length must be a power of two");
        let bits = n.trailing_zeros();
        let rev = (0..n).map(|i| i.reverse_bits() >> (usize::BITS - bits)).collect();
        let twiddle = (0..n / 2)
            .map(|k| {
                let a = -2.0 * PI * k as f64 / n as f64;
                (a.cos(), a.sin())
            })
            .collect();
        Self { n, rev, twiddle }
    }

    /// Transform `re` + i·`im` in place.
    pub fn run(&self, re: &mut [f64], im: &mut [f64]) {
        let n = self.n;
        assert!(re.len() == n && im.len() == n);
        for i in 0..n {
            let j = self.rev[i];
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let half = len / 2;
            let step = n / len;
            for start in (0..n).step_by(len) {
                for k in 0..half {
                    let (wr, wi) = self.twiddle[k * step];
                    let (a, b) = (start + k, start + k + half);
                    let tr = re[b] * wr - im[b] * wi;
                    let ti = re[b] * wi + im[b] * wr;
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            len *= 2;
        }
    }
}

// ---------------------------------------------------------------------------
// Analysis of one block

/// Windowed FFT and reduction to bands for one or two channels.
pub struct Engine {
    rate: f64,
    fft: Fft,
    window: Vec<f64>,
    re: Vec<f64>,
    im: Vec<f64>,
    power: Vec<f64>,
}

impl Engine {
    pub fn new(rate: u32) -> Self {
        let n = fft_size(rate);
        Self {
            rate: f64::from(rate),
            fft: Fft::new(n),
            // Periodic Hann window (coherent gain 0.5).
            window: (0..n).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / n as f64).cos()).collect(),
            re: vec![0.0; n],
            im: vec![0.0; n],
            power: vec![0.0; n / 2 + 1],
        }
    }

    /// Block length in samples.
    pub fn size(&self) -> usize {
        self.fft.n
    }

    /// Band levels (dBFS, a full-scale sine reads 0 dB) of one block per
    /// channel. Each of `rings` holds `size()` samples, the oldest at
    /// `start`. For two channels the louder one counts in every bin; both are
    /// transformed in a single complex FFT.
    pub fn analyse(&mut self, rings: &[Vec<f32>], start: usize, out: &mut [f32]) {
        let n = self.fft.n;
        for i in 0..n {
            let j = (start + i) % n;
            let w = self.window[i];
            self.re[i] = f64::from(rings[0][j]) * w;
            self.im[i] = rings.get(1).map_or(0.0, |r| f64::from(r[j]) * w);
        }
        self.fft.run(&mut self.re, &mut self.im);
        // |X| of a sine of amplitude A is A·n/4 with the Hann window.
        let scale = (4.0 / n as f64).powi(2);
        for k in 0..=n / 2 {
            let (a, b) = (self.re[k], self.im[k]);
            self.power[k] = if rings.len() > 1 {
                // Split the packed spectra: X = (Z[k] + conj Z[n-k]) / 2 and
                // Y = (Z[k] - conj Z[n-k]) / 2i.
                let m = (n - k) % n;
                let (c, d) = (self.re[m], self.im[m]);
                let x = (a + c).powi(2) + (b - d).powi(2);
                let y = (b + d).powi(2) + (a - c).powi(2);
                x.max(y) / 4.0
            } else {
                a * a + b * b
            } * scale;
        }
        self.bands(out);
    }

    /// Reduce the power spectrum to bands: the loudest bin of a band, or the
    /// interpolated value where a band is narrower than a bin.
    fn bands(&self, out: &mut [f32]) {
        let bin_hz = self.rate / self.fft.n as f64;
        let half = 2f64.powf(0.5 / BANDS_PER_OCTAVE as f64);
        let last = self.power.len() - 1;
        for (i, o) in out.iter_mut().enumerate().take(BANDS) {
            let fc = band_center(i);
            let (lo, hi) = (fc / half / bin_hz, fc * half / bin_hz);
            let p = if hi >= last as f64 {
                0.0 // above the Nyquist frequency
            } else if hi.floor() >= lo.ceil() {
                self.power[lo.ceil() as usize..=hi.floor() as usize].iter().copied().fold(0.0, f64::max)
            } else {
                let x = fc / bin_hz;
                let k = x.floor() as usize;
                let t = x - k as f64;
                self.power[k] * (1.0 - t) + self.power[k + 1] * t
            };
            *o = if p > 0.0 { ((10.0 * p.log10()) as f32).max(FLOOR_DB) } else { FLOOR_DB };
        }
    }
}

// ---------------------------------------------------------------------------
// Capture

/// State of the capture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Started, no samples yet.
    Starting,
    Running,
    /// Could not be started or ended; it is tried again.
    Failed(String),
}

struct Shared {
    bands: Vec<f32>,
    generation: u64,
    status: Status,
    child: Option<Child>,
}

fn lock(m: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A running analysis. Dropping it stops the capture.
pub struct Analyzer {
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
}

impl Analyzer {
    /// Analyse capture channels `aux` (AUX indices of the UR824 source, one
    /// or two) at `rate` Hz.
    pub fn start(aux: Vec<usize>, rate: u32) -> Self {
        let shared = Arc::new(Mutex::new(Shared {
            bands: vec![FLOOR_DB; BANDS],
            generation: 0,
            status: Status::Starting,
            child: None,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (sh, st) = (shared.clone(), stop.clone());
        if let Err(e) = thread::Builder::new().name("analyzer".into()).spawn(move || run(&sh, &st, &aux, rate)) {
            lock(&shared).status = Status::Failed(format!("Cannot start the analyzer thread: {e}"));
        }
        Self { shared, stop }
    }

    /// The latest band levels (dBFS) if they are newer than `generation`.
    pub fn poll(&self, generation: u64) -> Option<(u64, Vec<f32>)> {
        let s = lock(&self.shared);
        (s.generation != generation).then(|| (s.generation, s.bands.clone()))
    }

    pub fn status(&self) -> Status {
        lock(&self.shared).status.clone()
    }
}

impl Drop for Analyzer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Killing pw-record ends the thread's read with EOF.
        if let Some(mut c) = lock(&self.shared).child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

fn run(shared: &Mutex<Shared>, stop: &AtomicBool, aux: &[usize], rate: u32) {
    while !stop.load(Ordering::SeqCst) {
        let failure = match spawn(aux, rate) {
            Err(e) => e,
            Ok(mut child) => {
                let stdout = child.stdout.take();
                {
                    let mut s = lock(shared);
                    if stop.load(Ordering::SeqCst) {
                        let _ = child.kill();
                        let _ = child.wait();
                        return;
                    }
                    s.child = Some(child);
                }
                if let Some(out) = stdout {
                    analyse_stream(out, shared, stop, aux.len(), rate);
                }
                let child = lock(shared).child.take();
                if stop.load(Ordering::SeqCst) {
                    return; // Drop has reaped the child
                }
                child.map_or_else(|| "The capture ended".to_string(), finish)
            }
        };
        lock(shared).status = Status::Failed(failure);
        let mut waited = Duration::ZERO;
        while waited < RETRY && !stop.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(100));
            waited += Duration::from_millis(100);
        }
    }
}

/// Start `pw-record` for the given channels of the UR824 source.
fn spawn(aux: &[usize], rate: u32) -> Result<Child, String> {
    let nodes = pipewire::find_nodes().map_err(|e| format!("PipeWire is not available ({e})"))?;
    let node = nodes.input.ok_or("The UR824 is not in PipeWire")?;
    let serial = node.serial.ok_or("The UR824 source has no serial")?;
    if let Some(n) = node.channels {
        if aux.iter().any(|&a| a >= n) {
            return Err(format!("The UR824 source has only {n} channels"));
        }
    }
    let mut map = aux.iter().map(|a| format!("AUX{a}")).collect::<Vec<_>>().join(",");
    if aux.len() == 1 {
        map.push(','); // "AUX3" alone would mean three AUX channels
    }
    Command::new("pw-record")
        .args(["--raw", "--format", "f32", "--latency", "20ms"])
        .args(["--target", &serial.to_string(), "--rate", &rate.to_string()])
        .args(["--channels", &aux.len().to_string(), "--channel-map", &map])
        .args(["-P", STREAM_PROPS, "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => "pw-record is not installed".to_string(),
            _ => format!("Cannot start pw-record: {e}"),
        })
}

/// Reap a finished pw-record and say why it stopped.
fn finish(mut child: Child) -> String {
    let _ = child.kill();
    let _ = child.wait();
    let mut err = String::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut err);
    }
    match err.lines().find(|l| l.contains("error")) {
        Some(l) if l.contains("target not found") => "The UR824 is not in PipeWire".to_string(),
        Some(l) => l.rsplit("error:").next().unwrap_or(l).trim().to_string(),
        None => "No audio from the UR824".to_string(),
    }
}

/// Read interleaved f32 frames until EOF and publish band levels every
/// eighth of a block (about 47 times per second).
fn analyse_stream(mut out: ChildStdout, shared: &Mutex<Shared>, stop: &AtomicBool, channels: usize, rate: u32) {
    let mut engine = Engine::new(rate);
    let n = engine.size();
    let hop = n / 8;
    let dt = hop as f32 / rate as f32;
    let mut rings = vec![vec![0.0f32; n]; channels];
    let mut pos = 0;
    let mut since = 0;
    let mut level = vec![FLOOR_DB; BANDS];
    let mut fresh = vec![FLOOR_DB; BANDS];
    let frame = 4 * channels;
    let mut buf = vec![0u8; frame * 2048];
    let mut have = 0;
    while !stop.load(Ordering::SeqCst) {
        match out.read(&mut buf[have..]) {
            Ok(0) => return,
            Ok(k) => have += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return,
        }
        let frames = have / frame;
        for f in 0..frames {
            for (c, ring) in rings.iter_mut().enumerate() {
                let o = f * frame + c * 4;
                ring[pos] = f32::from_ne_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3]]);
            }
            pos = (pos + 1) % n;
            since += 1;
            if since == hop {
                since = 0;
                engine.analyse(&rings, pos, &mut fresh);
                for (l, &v) in level.iter_mut().zip(&fresh) {
                    *l = if v > *l { *l + (v - *l) * ATTACK } else { (*l - RELEASE_DB_PER_S * dt).max(v) };
                }
                let mut s = lock(shared);
                s.bands.copy_from_slice(&level);
                s.generation += 1;
                s.status = Status::Running;
            }
        }
        buf.copy_within(frames * frame..have, 0);
        have -= frames * frame;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(n: usize, rate: f64, f: f64, amp: f64) -> Vec<f32> {
        (0..n).map(|i| (amp * (2.0 * PI * f * i as f64 / rate).sin()) as f32).collect()
    }

    fn band_of(f: f64) -> usize {
        (0..BANDS).min_by(|&a, &b| (band_center(a) / f).ln().abs().total_cmp(&(band_center(b) / f).ln().abs())).unwrap()
    }

    #[test]
    fn fft_matches_a_plain_dft() {
        let n = 16;
        let x: Vec<f64> = (0..n).map(|i| ((i * 7) % 5) as f64 - 2.0).collect();
        let (mut re, mut im) = (x.clone(), vec![0.0; n]);
        Fft::new(n).run(&mut re, &mut im);
        for k in 0..n {
            let (mut r, mut i) = (0.0, 0.0);
            for (t, v) in x.iter().enumerate() {
                let a = -2.0 * PI * (k * t) as f64 / n as f64;
                r += v * a.cos();
                i += v * a.sin();
            }
            assert!((re[k] - r).abs() < 1e-9 && (im[k] - i).abs() < 1e-9, "bin {k}");
        }
    }

    #[test]
    fn a_sine_reads_its_level_in_its_band() {
        let rate = 48_000;
        let mut e = Engine::new(rate);
        let n = e.size();
        let mut out = vec![0.0; BANDS];
        // −6 dBFS at 1 kHz (between two bins: scalloping is at most 1.5 dB).
        e.analyse(&[sine(n, 48_000.0, 1000.0, 0.5)], 0, &mut out);
        let b = band_of(1000.0);
        assert!((out[b] + 6.0).abs() < 1.6, "1 kHz band reads {}", out[b]);
        assert!(out[band_of(100.0)] < -80.0);
        assert!(out[band_of(10_000.0)] < -80.0);
        // Low bands narrower than a bin are interpolated.
        e.analyse(&[sine(n, 48_000.0, 40.0, 1.0)], 0, &mut out);
        assert!(out[band_of(40.0)] > -2.0, "40 Hz band reads {}", out[band_of(40.0)]);
    }

    #[test]
    fn stereo_takes_the_louder_channel() {
        let mut e = Engine::new(96_000);
        let n = e.size();
        let mut out = vec![0.0; BANDS];
        let left = sine(n, 96_000.0, 200.0, 1.0);
        let right = sine(n, 96_000.0, 5000.0, 0.1);
        e.analyse(&[left, right], 0, &mut out);
        assert!(out[band_of(200.0)] > -1.6, "200 Hz reads {}", out[band_of(200.0)]);
        assert!((out[band_of(5000.0)] + 20.0).abs() < 1.6, "5 kHz reads {}", out[band_of(5000.0)]);
        assert!(out[band_of(1000.0)] < -80.0);
    }

    #[test]
    fn silence_reads_the_floor() {
        let mut e = Engine::new(44_100);
        let mut out = vec![0.0; BANDS];
        e.analyse(&[vec![0.0; e.size()]], 0, &mut out);
        assert!(out.iter().all(|&v| v == FLOOR_DB));
    }
}
