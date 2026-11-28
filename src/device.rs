//! Device access over the ALSA raw MIDI node of the UR824's control port.
//!
//! Two background threads are used:
//! * the **writer** owns all outgoing traffic. It drives the
//!   [`Scheduler`](crate::scheduler::Scheduler), which coalesces rapid
//!   parameter changes (e.g. while a fader is dragged), paces and tracks
//!   requests (window, timeout and retry), reads back written values, keeps
//!   the line quiet for bulk dumps and sends the keepalive plus the meter
//!   stream request once per second. Parameter replies pass through the
//!   writer, which drops replies that are older than a change.
//! * the **reader** splits the incoming byte stream into SysEx messages. Meter
//!   frames and bulk dumps go to the UI thread directly, parameter replies to
//!   the writer. On start it discards input that was queued before this
//!   connection asked for anything.
//!
//! The raw MIDI node is opened with `O_NONBLOCK`: ALSA raw MIDI devices are
//! exclusive, and a blocking `open()` of a busy port would wait until the
//! other user closes it. Both threads poll with a timeout so that dropping the
//! [`Device`] releases the port within a fraction of a second.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::params::PARAMS;
use crate::protocol::{self, Message, MeterRate, SysexSplitter, METER_SLOTS};
use crate::scheduler::{Scheduler, Step};

/// Events delivered to the UI thread.
#[derive(Debug)]
pub enum DeviceEvent {
    Param { id: u16, ch: u8, value: i32 },
    Meters(Box<[u32; METER_SLOTS]>),
    Firmware(Vec<(String, String)>),
    /// Complete state from a bulk dump: (id, channel, value).
    Bulk(Vec<(u16, u8, i32)>),
    /// A bulk dump arrived but could not be decoded (e.g. incomplete), or
    /// it did not arrive at all.
    BulkError(String),
    Disconnected(String),
}

enum Command {
    Set { id: u16, ch: u8, value: i32 },
    Request { id: u16, ch: u8 },
    Raw(Vec<u8>),
    BulkDump,
    Metering(bool),
    Shutdown,
    // From the reader thread:
    /// Stale input has been discarded; the writer may start.
    ReaderReady,
    Reply { id: u16, ch: u8, value: i32 },
    DumpArrived,
}

/// Handle to an opened UR824. Dropping it closes the port.
pub struct Device {
    tx: Sender<Command>,
    /// Stops the reader thread.
    stop: Arc<AtomicBool>,
    /// Disconnects when the writer thread has finished.
    writer_done: Receiver<()>,
    pub path: PathBuf,
    pub card: u32,
}

/// Locate the ALSA card number of the UR824 by scanning `/proc/asound/cards`.
pub fn find_card() -> io::Result<u32> {
    let cards = std::fs::read_to_string("/proc/asound/cards")?;
    for line in cards.lines() {
        if line.contains("UR824") {
            if let Some(num) = line.split_whitespace().next() {
                if let Ok(n) = num.parse() {
                    return Ok(n);
                }
            }
        }
    }
    Err(io::Error::new(io::ErrorKind::NotFound, "No Steinberg UR824 found (is it connected and powered on?)"))
}

/// Wait until `fd` is ready for `events` or `timeout_ms` elapsed.
/// Returns the reported `revents` (0 on timeout).
fn wait_fd(fd: i32, events: i16, timeout_ms: i32) -> io::Result<i16> {
    let mut pfd = libc::pollfd { fd, events, revents: 0 };
    // SAFETY: `pfd` is a valid pollfd for the duration of the call.
    let r = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
    if r < 0 {
        let e = io::Error::last_os_error();
        if e.kind() == io::ErrorKind::Interrupted {
            return Ok(0);
        }
        return Err(e);
    }
    Ok(if r == 0 { 0 } else { pfd.revents })
}

/// Raise the kernel's raw MIDI input buffer (default 4 kB) so that a bulk
/// dump (6.8 kB, sent in one burst) cannot overflow it if the reader thread
/// is scheduled a little late. Failure is harmless.
fn enlarge_input_buffer(file: &File) {
    // struct snd_rawmidi_params (48 bytes on 64-bit Linux).
    #[repr(C)]
    struct RawmidiParams {
        stream: libc::c_int,
        buffer_size: libc::size_t,
        avail_min: libc::size_t,
        flags: libc::c_uint, // no_active_sensing:1
        mode: libc::c_uint,
        reserved: [u8; 12],
    }
    const SNDRV_RAWMIDI_STREAM_INPUT: libc::c_int = 1;
    // _IOWR('W', 0x10, struct snd_rawmidi_params)
    let request = (3u64 << 30) | ((std::mem::size_of::<RawmidiParams>() as u64) << 16) | (u64::from(b'W') << 8) | 0x10;
    let mut p = RawmidiParams {
        stream: SNDRV_RAWMIDI_STREAM_INPUT,
        buffer_size: 64 * 1024,
        avail_min: 1,
        flags: 0,
        mode: 0,
        reserved: [0; 12],
    };
    // SAFETY: valid fd and a correctly sized, initialised struct.
    let r = unsafe { libc::ioctl(file.as_raw_fd(), request as _, &mut p as *mut RawmidiParams) };
    if r != 0 {
        eprintln!("ur824-mixer: could not enlarge the MIDI input buffer: {}", io::Error::last_os_error());
    }
}

/// `write_all` for a non-blocking descriptor, giving up after `timeout`.
fn write_all_nb(file: &mut File, mut buf: &[u8], timeout: Duration) -> io::Result<()> {
    let deadline = Instant::now() + timeout;
    while !buf.is_empty() {
        match file.write(buf) {
            Ok(0) => return Err(io::Error::new(io::ErrorKind::WriteZero, "device accepted no data")),
            Ok(n) => buf = &buf[n..],
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err(io::Error::new(io::ErrorKind::TimedOut, "device does not accept data"));
                }
                wait_fd(file.as_raw_fd(), libc::POLLOUT, 50)?;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

impl Device {
    /// Open the device and start the I/O threads. Events are sent to `events`.
    pub fn open(events: Sender<DeviceEvent>) -> io::Result<Device> {
        let (card, path) = match std::env::var_os("UR824_MIDI_DEVICE") {
            Some(p) => (0, PathBuf::from(p)),
            None => {
                let card = find_card()?;
                (card, PathBuf::from(format!("/dev/snd/midiC{card}D0")))
            }
        };
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&path)
            .map_err(|e| {
                let hint = match e.raw_os_error() {
                    Some(libc::EBUSY) => " – the MIDI port is in use by another program",
                    Some(libc::EACCES) => " – permission denied (check access to /dev/snd)",
                    _ => "",
                };
                io::Error::new(e.kind(), format!("Cannot open {}: {e}{hint}", path.display()))
            })?;
        enlarge_input_buffer(&file);
        let reader = file.try_clone()?;
        let stop = Arc::new(AtomicBool::new(false));

        let (tx, rx) = mpsc::channel();
        let (ev, link, st) = (events.clone(), tx.clone(), stop.clone());
        thread::Builder::new().name("ur824-reader".into()).spawn(move || reader_loop(reader, ev, link, st))?;
        // The writer drops `writer_done` when it exits (see `Drop`).
        let (writer_done_tx, writer_done) = mpsc::channel::<()>();
        thread::Builder::new().name("ur824-writer".into()).spawn(move || {
            let _done = writer_done_tx;
            writer_loop(file, rx, events)
        })?;

        // The writer opens the host session (keepalive) by itself.
        let dev = Device { tx, stop, writer_done, path, card };
        dev.raw(protocol::FIRMWARE_REQUEST.to_vec());
        Ok(dev)
    }

    /// Change a parameter.
    pub fn set(&self, id: u16, ch: u8, value: i32) {
        let _ = self.tx.send(Command::Set { id, ch, value });
    }

    /// Ask the device for the current value of a parameter.
    pub fn request(&self, id: u16, ch: u8) {
        let _ = self.tx.send(Command::Request { id, ch });
    }

    /// Fast (20 Hz) metering while the window is visible, slow (5 Hz)
    /// while the app runs in the background.
    pub fn set_metering(&self, fast: bool) {
        let _ = self.tx.send(Command::Metering(fast));
    }

    /// Send a raw SysEx message.
    pub fn raw(&self, msg: Vec<u8>) {
        let _ = self.tx.send(Command::Raw(msg));
    }

    /// Read the complete state: one bulk dump plus the few parameters that
    /// are not part of it (41..43, the DAW FX bus). The writer slows the
    /// meter stream down and holds back requests until the dump has arrived,
    /// so that the 6.8 kB dump has the line to itself. If it does not
    /// arrive, a [`DeviceEvent::BulkError`] is sent.
    pub fn request_state(&self) {
        let _ = self.tx.send(Command::BulkDump);
        for id in 41..=43 {
            self.request(id, 0);
        }
    }

    /// Request every known parameter one by one (fallback when the bulk
    /// dump cannot be used).
    pub fn request_all(&self) {
        for p in PARAMS {
            for ch in 0..p.channels {
                self.request(p.id, ch);
            }
        }
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // Drop the meter stream back to the slow rate and let the writer
        // flush the pending changes (Shutdown is processed after everything
        // queued before it). Wait for it, so that a quitting app does not
        // lose the last change, then stop the reader.
        let _ = self.tx.send(Command::Raw(protocol::meter_request(MeterRate::Slow)));
        let _ = self.tx.send(Command::Shutdown);
        let _ = self.writer_done.recv_timeout(Duration::from_millis(1000));
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// At most this long, input that arrives right after opening is discarded.
const STALE_INPUT_MAX: Duration = Duration::from_millis(300);
/// Input is stale until the line has been quiet this long.
const STALE_INPUT_QUIET_MS: i32 = 30;

/// Discard input that was queued while nobody read the port (meter frames,
/// replies to an earlier session's requests). It ends at the first gap of
/// [`STALE_INPUT_QUIET_MS`], or after [`STALE_INPUT_MAX`].
fn discard_stale_input(file: &mut File, stop: &AtomicBool) {
    let start = Instant::now();
    let mut buf = [0u8; 4096];
    let fd = file.as_raw_fd();
    while start.elapsed() < STALE_INPUT_MAX && !stop.load(Ordering::SeqCst) {
        match wait_fd(fd, libc::POLLIN, STALE_INPUT_QUIET_MS) {
            Ok(r) if r & libc::POLLIN != 0 => {
                if !matches!(file.read(&mut buf), Ok(n) if n > 0) {
                    return;
                }
            }
            // Quiet, or an error that the main loop reports.
            _ => return,
        }
    }
}

fn reader_loop(mut file: File, events: Sender<DeviceEvent>, link: Sender<Command>, stop: Arc<AtomicBool>) {
    discard_stale_input(&mut file, &stop);
    let _ = link.send(Command::ReaderReady);
    let mut splitter = SysexSplitter::new();
    let mut buf = [0u8; 4096];
    let fd = file.as_raw_fd();
    let lost = |events: &Sender<DeviceEvent>, why: String| {
        let _ = events.send(DeviceEvent::Disconnected(why));
    };
    while !stop.load(Ordering::SeqCst) {
        let revents = match wait_fd(fd, libc::POLLIN, 200) {
            Ok(r) => r,
            Err(e) => return lost(&events, format!("Poll error: {e}")),
        };
        if revents == 0 {
            continue;
        }
        if revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 && revents & libc::POLLIN == 0 {
            return lost(&events, "Device was disconnected".into());
        }
        match file.read(&mut buf) {
            Ok(0) => return lost(&events, "Device closed".into()),
            Ok(n) => {
                let mut stop_now = false;
                splitter.feed(&buf[..n], |msg| {
                    let ev = match protocol::parse(msg) {
                        // The writer matches replies with its requests and
                        // passes them on.
                        Message::Param { id, ch, value } => {
                            let _ = link.send(Command::Reply { id, ch, value });
                            None
                        }
                        Message::Meters(m) => Some(DeviceEvent::Meters(m)),
                        Message::Firmware(f) => Some(DeviceEvent::Firmware(f)),
                        Message::BulkDump(raw) => {
                            let _ = link.send(Command::DumpArrived);
                            Some(match protocol::decode_bulk(&raw) {
                                Ok(v) => DeviceEvent::Bulk(v),
                                Err(e) => DeviceEvent::BulkError(e),
                            })
                        }
                        _ => None,
                    };
                    if let Some(ev) = ev {
                        stop_now |= events.send(ev).is_err();
                    }
                });
                if stop_now {
                    return;
                }
            }
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => {}
            Err(e) => return lost(&events, format!("Read error: {e}")),
        }
    }
}

const WRITE_TIMEOUT: Duration = Duration::from_secs(2);

/// Apply one command to the scheduler. Returns false on shutdown.
fn apply(cmd: Command, sched: &mut Scheduler, file: &mut File, events: &Sender<DeviceEvent>) -> bool {
    match cmd {
        Command::Set { id, ch, value } => sched.set(id, ch, value),
        Command::Request { id, ch } => sched.request(id, ch),
        Command::Raw(m) => sched.raw(m),
        Command::BulkDump => sched.bulk_dump(),
        Command::Metering(fast) => sched.metering(fast, Instant::now()),
        Command::ReaderReady => sched.reader_ready(),
        Command::Reply { id, ch, value } => {
            if sched.on_reply(id, ch, value) {
                let _ = events.send(DeviceEvent::Param { id, ch, value });
            }
        }
        Command::DumpArrived => sched.on_dump(Instant::now()),
        Command::Shutdown => {
            // Flush pending changes so that nothing the user did is lost.
            for m in sched.flush() {
                let _ = write_all_nb(file, &m, WRITE_TIMEOUT);
            }
            return false;
        }
    }
    true
}

fn writer_loop(mut file: File, rx: Receiver<Command>, events: Sender<DeviceEvent>) {
    let mut sched = Scheduler::new(Instant::now());
    loop {
        // Take everything that has arrived, so that changes are coalesced and
        // replies are known before the next decision.
        while let Ok(cmd) = rx.try_recv() {
            if !apply(cmd, &mut sched, &mut file, &events) {
                return;
            }
        }
        match sched.next(Instant::now()) {
            Step::Send(msg) => {
                if let Err(e) = write_all_nb(&mut file, &msg, WRITE_TIMEOUT) {
                    let _ = events.send(DeviceEvent::Disconnected(format!("Write error: {e}")));
                    return;
                }
            }
            Step::DumpLost => {
                let _ = events.send(DeviceEvent::BulkError("the bulk dump did not arrive".into()));
            }
            Step::Wait(until) => match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(cmd) => {
                    if !apply(cmd, &mut sched, &mut file, &events) {
                        return;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            },
        }
    }
}
