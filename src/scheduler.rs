//! Scheduling of the outgoing traffic on the UR824 control port.
//!
//! The protocol has no acknowledgements and no flow control: parameter changes
//! are not confirmed, and under load the device silently drops replies (its
//! output queue overflows, most often while the meter stream runs or a bulk
//! dump is being sent). This module makes the link reliable from the host side.
//! It is pure logic without I/O, so it can be tested without a device;
//! `device.rs` drives it from the writer thread.
//!
//! * **Pacing**: at least [`CHANGE_GAP`] between two messages and
//!   [`REQUEST_GAP`] after a request (2 ms is the rate measured to be safe).
//! * **Request window**: at most [`WINDOW`] requests wait for their reply at
//!   any time, so a slow device is never flooded with requests.
//! * **Request tracking**: every request is matched with its reply. A request
//!   without a reply after [`REPLY_TIMEOUT`] is sent again, up to
//!   [`MAX_ATTEMPTS`] times. A request for a value that is already queued or
//!   waiting for its reply is not sent twice.
//! * **Stale replies**: a reply to a request that was sent *before* a change
//!   of the same parameter carries the old value. It is dropped instead of
//!   being shown, and a later request reads the new value.
//! * **Write verification**: [`VERIFY_DELAY`] after the last change of a
//!   parameter, the value is read back. If the device holds a different value,
//!   the change is sent once more ([`MAX_RESENDS`]); after that the device's
//!   value is accepted (it may have rejected the value). The reply is always
//!   passed on, so the UI shows what the device really has.
//! * **Bulk dump transaction**: before the dump request the meter stream is
//!   slowed down and the requests that are still waiting are answered. Until
//!   the dump has arrived, no requests are sent and the meter stream stays slow,
//!   so the 6.8 kB dump has the line to itself. A dump that does not arrive
//!   within [`DUMP_TIMEOUT`] is reported ([`Step::DumpLost`]).
//! * **Host session**: keepalive plus meter request every [`SESSION_INTERVAL`].

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use crate::params::id;
use crate::protocol::{self, MeterRate};

/// Parameter id and channel.
pub type Key = (u16, u8);

/// Keepalive and meter request interval.
pub const SESSION_INTERVAL: Duration = Duration::from_millis(1000);
/// Minimum gap after a parameter change or other message.
pub const CHANGE_GAP: Duration = Duration::from_micros(400);
/// Minimum gap after a parameter request (the device answers each one).
pub const REQUEST_GAP: Duration = Duration::from_millis(2);
/// Requests that may wait for their reply at the same time.
pub const WINDOW: usize = 4;
/// Time after which a request without reply counts as lost.
pub const REPLY_TIMEOUT: Duration = Duration::from_millis(300);
/// How often a request is sent before it is given up.
pub const MAX_ATTEMPTS: u8 = 3;
/// Time after the last change of a parameter before it is read back.
pub const VERIFY_DELAY: Duration = Duration::from_millis(300);
/// How often a change that the device did not take is sent again.
pub const MAX_RESENDS: u8 = 1;
/// Pause between slowing down the meter stream and the dump request, so that
/// the meter frames already on their way do not collide with the dump.
pub const DUMP_SETTLE: Duration = Duration::from_millis(60);
/// Time the bulk dump may take to arrive. Measured on the device: the first
/// byte of `F_All` comes after ~630 ms, the last after 830–890 ms (with the
/// meter stream at 5 or 20 Hz).
pub const DUMP_TIMEOUT: Duration = Duration::from_millis(2500);
/// Fast meters start this long after connecting, unless the first bulk dump
/// has arrived earlier, so that the initial dump arrives on a quiet line.
pub const INITIAL_QUIET: Duration = Duration::from_millis(1500);
/// Longest wait for the reader to discard stale input before sending.
pub const READY_TIMEOUT: Duration = Duration::from_millis(500);

/// What the writer has to do next.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// Write this message.
    Send(Vec<u8>),
    /// The requested bulk dump did not arrive.
    DumpLost,
    /// Nothing to do before this time (unless a new command arrives).
    Wait(Instant),
}

/// How a written parameter is checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verify {
    /// Not read back (read-only or driven by the device).
    Never,
    /// Read back so the UI shows the device's value, but never sent again:
    /// the line levels follow the OUTPUT LEVEL knob, and sending a level again
    /// could make an output louder than the knob says.
    ReadBack,
    /// Read back and sent again if the device holds a different value.
    Resend,
}

fn verify_policy(param: u16, value: i32) -> Verify {
    match param {
        id::SYS_FS | id::PHANTOM => Verify::Never,
        // The device does not answer requests for an inserted effect.
        p if crate::params::is_insert(p) && value != 0 => Verify::Never,
        p if (id::SYS_LINE_LEVEL_BASE..id::SYS_LINE_LEVEL_BASE + 4).contains(&p) => Verify::ReadBack,
        _ => Verify::Resend,
    }
}

/// Channel Strip values that the DSP recomputes when the morph position
/// (`FX_MORPH`) of the same strip changes.
fn morph_dependent(param: u16) -> bool {
    (id::FX_COMP_DRIVE..=id::FX_TOTAL_GAIN).contains(&param) && param != id::FX_MORPH
}

#[derive(Debug)]
struct Flight {
    sent: Instant,
    attempts: u8,
    /// A change of the parameter was sent after this request: the reply
    /// carries the old value.
    stale: bool,
}

#[derive(Debug)]
struct Check {
    value: i32,
    due: Instant,
    /// The read-back request has been queued.
    requested: bool,
    resends: u8,
    resend: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dump {
    Idle,
    /// Requested; waits until the outstanding replies have arrived.
    Queued,
    /// Meter stream slowed down; the dump request follows at the given time.
    Settling(Instant),
    /// Dump request sent at the given time.
    Waiting(Instant),
}

/// Outgoing traffic state of one connection.
pub struct Scheduler {
    /// Pending changes, coalesced per key but kept in arrival order.
    changes: VecDeque<(Key, i32)>,
    /// Keepalive and meter requests (sent before everything else).
    urgent: VecDeque<Vec<u8>>,
    raw: VecDeque<Vec<u8>>,
    queued: VecDeque<(Key, u8)>,
    queued_set: HashSet<Key>,
    in_flight: HashMap<Key, Flight>,
    checks: HashMap<Key, Check>,
    dump: Dump,
    fast_meters: bool,
    quiet_until: Instant,
    next_session: Instant,
    /// No message before this time.
    pace_until: Instant,
    /// No request before this time.
    next_request: Instant,
    /// The reader has discarded stale input (or `ready_by` has passed).
    ready: bool,
    ready_by: Instant,
}

impl Scheduler {
    pub fn new(now: Instant) -> Self {
        Self {
            changes: VecDeque::new(),
            urgent: VecDeque::new(),
            raw: VecDeque::new(),
            queued: VecDeque::new(),
            queued_set: HashSet::new(),
            in_flight: HashMap::new(),
            checks: HashMap::new(),
            dump: Dump::Idle,
            fast_meters: true,
            quiet_until: now + INITIAL_QUIET,
            next_session: now,
            pace_until: now,
            next_request: now,
            ready: false,
            ready_by: now + READY_TIMEOUT,
        }
    }

    /// The reader has discarded stale input; sending may start.
    pub fn reader_ready(&mut self) {
        self.ready = true;
    }

    /// Change a parameter. Rapid changes of the same parameter are coalesced.
    pub fn set(&mut self, param: u16, ch: u8, value: i32) {
        let key = (param, ch);
        match self.changes.iter_mut().find(|c| c.0 == key) {
            Some(c) => c.1 = value,
            None => self.changes.push_back((key, value)),
        }
    }

    /// Ask for the value of a parameter (not twice while one request is open).
    pub fn request(&mut self, param: u16, ch: u8) {
        let key = (param, ch);
        if self.queued_set.contains(&key) || self.in_flight.get(&key).is_some_and(|f| !f.stale) {
            return;
        }
        self.queued_set.insert(key);
        self.queued.push_back((key, 0));
    }

    pub fn raw(&mut self, msg: Vec<u8>) {
        self.raw.push_back(msg);
    }

    /// Read the complete state with a bulk dump (once, if requested again
    /// while one is in progress).
    pub fn bulk_dump(&mut self) {
        if self.dump == Dump::Idle {
            self.dump = Dump::Queued;
        }
    }

    /// Fast (20 Hz) or slow (5 Hz) meter stream; applied at once.
    pub fn metering(&mut self, fast: bool, now: Instant) {
        if fast != self.fast_meters {
            self.fast_meters = fast;
            self.next_session = now;
        }
    }

    /// A parameter value arrived. Returns false if it is a stale reply that
    /// must not be passed on.
    pub fn on_reply(&mut self, param: u16, ch: u8, value: i32) -> bool {
        let key = (param, ch);
        if self.in_flight.remove(&key).is_some_and(|f| f.stale) {
            return false;
        }
        if let Some(c) = self.checks.get_mut(&key) {
            if c.requested {
                let newer_change = self.changes.iter().any(|x| x.0 == key);
                if c.value == value || newer_change || !c.resend || c.resends >= MAX_RESENDS {
                    self.checks.remove(&key);
                } else {
                    // The device did not take the change: send it again.
                    c.resends += 1;
                    c.requested = false;
                    let v = c.value;
                    self.changes.push_back((key, v));
                }
            }
        }
        true
    }

    /// A bulk dump arrived (complete or not).
    pub fn on_dump(&mut self, now: Instant) {
        if self.dump != Dump::Idle {
            self.dump = Dump::Idle;
            // The line is quiet again: back to the normal meter rate.
            self.quiet_until = now;
            self.next_session = now;
        }
    }

    /// Everything that must still be written before the port is closed.
    pub fn flush(&mut self) -> Vec<Vec<u8>> {
        let mut out: Vec<Vec<u8>> =
            self.changes.drain(..).map(|((p, ch), v)| protocol::param_change(p, ch, v).to_vec()).collect();
        out.extend(self.raw.drain(..));
        out
    }

    /// Requests that have not been answered yet (queued or waiting).
    pub fn open_requests(&self) -> usize {
        self.queued.len() + self.in_flight.len()
    }

    /// Decide what to do next.
    pub fn next(&mut self, now: Instant) -> Step {
        if !self.ready {
            if now < self.ready_by {
                return Step::Wait(self.ready_by);
            }
            self.ready = true;
        }
        self.expire_requests(now);
        self.queue_checks(now);

        if let Dump::Waiting(since) = self.dump {
            if now >= since + DUMP_TIMEOUT {
                self.dump = Dump::Idle;
                self.quiet_until = now;
                self.next_session = now;
                return Step::DumpLost;
            }
        }

        if now >= self.next_session {
            self.next_session = now + SESSION_INTERVAL;
            let fast = self.fast_meters && self.dump == Dump::Idle && now >= self.quiet_until;
            self.urgent.push_back(protocol::KEEPALIVE.to_vec());
            self.urgent.push_back(protocol::meter_request(if fast { MeterRate::Fast } else { MeterRate::Slow }));
        }

        let paced = now >= self.pace_until;
        if paced {
            if let Some(m) = self.urgent.pop_front() {
                return self.sent(m, now);
            }
            if let Some((key, value)) = self.changes.pop_front() {
                self.change_sent(key, value, now);
                return self.sent(protocol::param_change(key.0, key.1, value).to_vec(), now);
            }
            if let Some(m) = self.raw.pop_front() {
                return self.sent(m, now);
            }
            match self.dump {
                Dump::Queued if self.in_flight.is_empty() => {
                    self.dump = Dump::Settling(now + DUMP_SETTLE);
                    return self.sent(protocol::meter_request(MeterRate::Slow), now);
                }
                Dump::Settling(at) if now >= at => {
                    self.dump = Dump::Waiting(now);
                    return self.sent(protocol::BULK_DUMP_REQUEST.to_vec(), now);
                }
                _ => {}
            }
        }

        let requests_open = self.dump == Dump::Idle && self.in_flight.len() < WINDOW;
        if paced && requests_open && now >= self.next_request {
            // The first queued key that has no (stale) request on its way.
            if let Some(pos) = self.queued.iter().position(|(k, _)| !self.in_flight.contains_key(k)) {
                let (key, attempts) = self.queued.remove(pos).expect("position is valid");
                self.queued_set.remove(&key);
                self.in_flight.insert(key, Flight { sent: now, attempts: attempts + 1, stale: false });
                self.next_request = now + REQUEST_GAP;
                let msg = protocol::param_request(key.0, key.1).to_vec();
                let step = self.sent(msg, now);
                self.pace_until = self.next_request;
                return step;
            }
        }

        Step::Wait(self.wake_time(now))
    }

    fn sent(&mut self, msg: Vec<u8>, now: Instant) -> Step {
        self.pace_until = now + CHANGE_GAP;
        Step::Send(msg)
    }

    fn change_sent(&mut self, key: Key, value: i32, now: Instant) {
        // A reply to an earlier request now carries an outdated value.
        if let Some(f) = self.in_flight.get_mut(&key) {
            f.stale = true;
        }
        if key.0 == id::FX_MORPH {
            // The DSP recomputes the strip's compressor/EQ values: earlier
            // requests and pending checks of those values are outdated.
            for (k, f) in self.in_flight.iter_mut() {
                if k.1 == key.1 && morph_dependent(k.0) {
                    f.stale = true;
                }
            }
            self.checks.retain(|k, _| !(k.1 == key.1 && morph_dependent(k.0)));
        }
        let policy = verify_policy(key.0, value);
        if policy == Verify::Never {
            self.checks.remove(&key);
            return;
        }
        let resends = self.checks.get(&key).filter(|c| c.value == value).map_or(0, |c| c.resends);
        self.checks.insert(
            key,
            Check { value, due: now + VERIFY_DELAY, requested: false, resends, resend: policy == Verify::Resend },
        );
    }

    /// Requests without reply: send again or give up.
    fn expire_requests(&mut self, now: Instant) {
        let expired: Vec<Key> =
            self.in_flight.iter().filter(|(_, f)| now >= f.sent + REPLY_TIMEOUT).map(|(k, _)| *k).collect();
        for key in expired {
            let f = self.in_flight.remove(&key).expect("key was just found");
            if f.attempts < MAX_ATTEMPTS && !self.queued_set.contains(&key) {
                self.queued_set.insert(key);
                self.queued.push_front((key, f.attempts));
            }
        }
    }

    /// Queue the read-back requests of changes that have settled.
    fn queue_checks(&mut self, now: Instant) {
        let due: Vec<Key> = self
            .checks
            .iter()
            .filter(|(k, c)| !c.requested && now >= c.due && !self.changes.iter().any(|x| x.0 == **k))
            .map(|(k, _)| *k)
            .collect();
        for key in due {
            if let Some(c) = self.checks.get_mut(&key) {
                c.requested = true;
            }
            self.request(key.0, key.1);
        }
    }

    /// The earliest time at which [`Scheduler::next`] may have work. Only
    /// events that can make progress count, so the writer never spins.
    fn wake_time(&self, now: Instant) -> Instant {
        let mut t = self.next_session;
        let mut at = |x: Instant| t = t.min(x);
        if !self.urgent.is_empty() || !self.changes.is_empty() || !self.raw.is_empty() {
            at(self.pace_until);
        }
        match self.dump {
            Dump::Queued if self.in_flight.is_empty() => at(self.pace_until),
            Dump::Settling(x) => at(x.max(self.pace_until)),
            Dump::Waiting(since) => at(since + DUMP_TIMEOUT),
            _ => {}
        }
        for f in self.in_flight.values() {
            at(f.sent + REPLY_TIMEOUT);
        }
        // Checks that are due already are queued, or wait for a pending
        // change of the same parameter (which wakes the writer by itself).
        for c in self.checks.values().filter(|c| !c.requested && c.due > now) {
            at(c.due);
        }
        let sendable = self.queued.iter().any(|(k, _)| !self.in_flight.contains_key(k));
        if self.dump == Dump::Idle && self.in_flight.len() < WINDOW && sendable {
            at(self.next_request.max(self.pace_until));
        }
        t.max(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{parse, Message};

    const MS: Duration = Duration::from_millis(1);

    /// A scheduler that is ready and has sent its first keepalive, with the
    /// initial quiet period over.
    fn started() -> (Scheduler, Instant) {
        let t0 = Instant::now();
        let mut s = Scheduler::new(t0);
        s.reader_ready();
        let mut t = t0 + INITIAL_QUIET;
        // Session messages.
        assert!(matches!(s.next(t), Step::Send(_)));
        t += MS;
        assert!(matches!(s.next(t), Step::Send(_)));
        t += MS;
        (s, t)
    }

    /// Run until the scheduler waits; return the sent messages (decoded).
    fn run(s: &mut Scheduler, t: &mut Instant) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        loop {
            match s.next(*t) {
                Step::Send(m) => {
                    out.push(m);
                    *t += REQUEST_GAP;
                }
                Step::DumpLost => out.push(b"DUMP LOST".to_vec()),
                Step::Wait(_) => return out,
            }
        }
    }

    /// Messages without the periodic session traffic (keepalive, meters).
    fn data(msgs: &[Vec<u8>]) -> Vec<Vec<u8>> {
        msgs.iter().filter(|m| m[..] != protocol::KEEPALIVE && !(m.len() <= 9 && m[5..7] == [0x02, 0x02])).cloned().collect()
    }

    fn requests(msgs: &[Vec<u8>]) -> Vec<Key> {
        msgs.iter()
            .filter(|m| m.len() == 14 && m[2] == protocol::ST_REQUEST && m[5] == 0x01)
            .map(|m| ((u16::from(m[8]) << 7) | u16::from(m[9]), m[12]))
            .collect()
    }

    fn changes(msgs: &[Vec<u8>]) -> Vec<(Key, i32)> {
        msgs.iter()
            .filter_map(|m| match parse(m) {
                Message::Param { id, ch, value } => Some(((id, ch), value)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn waits_for_the_reader() {
        let t0 = Instant::now();
        let mut s = Scheduler::new(t0);
        s.request(16, 0);
        assert_eq!(s.next(t0), Step::Wait(t0 + READY_TIMEOUT));
        // Starts by itself after the timeout.
        assert!(matches!(s.next(t0 + READY_TIMEOUT), Step::Send(_)));
    }

    #[test]
    fn session_messages_and_meter_rate() {
        let t0 = Instant::now();
        let mut s = Scheduler::new(t0);
        s.reader_ready();
        let mut t = t0;
        let first = run(&mut s, &mut t);
        assert_eq!(first[0], protocol::KEEPALIVE.to_vec());
        // Slow while the initial quiet period lasts.
        assert_eq!(first[1], protocol::meter_request(MeterRate::Slow));
        let mut t = t0 + INITIAL_QUIET.max(SESSION_INTERVAL);
        let second = run(&mut s, &mut t);
        assert_eq!(second, vec![protocol::KEEPALIVE.to_vec(), protocol::meter_request(MeterRate::Fast)]);
        s.metering(false, t);
        assert_eq!(run(&mut s, &mut t)[1], protocol::meter_request(MeterRate::Slow));
    }

    #[test]
    fn duplicate_requests_are_sent_once() {
        let (mut s, mut t) = started();
        s.request(16, 3);
        s.request(16, 3);
        assert_eq!(requests(&run(&mut s, &mut t)), vec![(16, 3)]);
        // Still waiting for the reply: not sent again.
        s.request(16, 3);
        assert!(data(&run(&mut s, &mut t)).is_empty());
        assert!(s.on_reply(16, 3, 103));
        s.request(16, 3);
        assert_eq!(requests(&run(&mut s, &mut t)), vec![(16, 3)]);
    }

    #[test]
    fn window_limits_open_requests() {
        let (mut s, mut t) = started();
        for ch in 0..10 {
            s.request(16, ch);
        }
        let sent = requests(&run(&mut s, &mut t));
        assert_eq!(sent.len(), WINDOW);
        s.on_reply(16, 0, 103);
        assert_eq!(requests(&run(&mut s, &mut t)), vec![(16, WINDOW as u8)]);
    }

    #[test]
    fn lost_replies_are_requested_again_then_given_up() {
        let (mut s, mut t) = started();
        s.request(48, 0);
        assert_eq!(requests(&run(&mut s, &mut t)), vec![(48, 0)]);
        for _ in 1..MAX_ATTEMPTS {
            t += REPLY_TIMEOUT;
            assert_eq!(requests(&run(&mut s, &mut t)), vec![(48, 0)]);
        }
        t += REPLY_TIMEOUT;
        assert!(requests(&run(&mut s, &mut t)).is_empty());
        assert_eq!(s.open_requests(), 0);
    }

    #[test]
    fn changes_are_coalesced_and_sent_before_requests() {
        let (mut s, mut t) = started();
        s.request(16, 0);
        s.set(48, 0, 90);
        s.set(48, 0, 95);
        let msgs = run(&mut s, &mut t);
        assert_eq!(changes(&msgs), vec![((48, 0), 95)]);
        assert_eq!(requests(&msgs), vec![(16, 0)]);
        assert!(parse(&msgs[0]) == Message::Param { id: 48, ch: 0, value: 95 });
    }

    #[test]
    fn writes_are_read_back_and_resent_once() {
        let (mut s, mut t) = started();
        s.set(68, 0, 2);
        assert_eq!(changes(&run(&mut s, &mut t)), vec![((68, 0), 2)]);
        // Nothing before the verify delay.
        assert!(data(&run(&mut s, &mut t)).is_empty());
        t += VERIFY_DELAY;
        assert_eq!(requests(&run(&mut s, &mut t)), vec![(68, 0)]);
        // The device still has the old value: the change is sent again.
        assert!(s.on_reply(68, 0, 0));
        assert_eq!(changes(&run(&mut s, &mut t)), vec![((68, 0), 2)]);
        t += VERIFY_DELAY;
        assert_eq!(requests(&run(&mut s, &mut t)), vec![(68, 0)]);
        // Still different: accepted, no further attempts.
        assert!(s.on_reply(68, 0, 0));
        t += VERIFY_DELAY;
        assert!(data(&run(&mut s, &mut t)).is_empty());
    }

    #[test]
    fn verified_write_needs_no_more_traffic() {
        let (mut s, mut t) = started();
        s.set(16, 2, 100);
        run(&mut s, &mut t);
        t += VERIFY_DELAY;
        run(&mut s, &mut t);
        assert!(s.on_reply(16, 2, 100));
        t += VERIFY_DELAY * 3;
        assert!(data(&run(&mut s, &mut t)).is_empty());
    }

    #[test]
    fn line_levels_are_read_back_but_never_resent() {
        let (mut s, mut t) = started();
        s.set(id::SYS_LINE_LEVEL_BASE, 0, 100);
        run(&mut s, &mut t);
        t += VERIFY_DELAY;
        assert_eq!(requests(&run(&mut s, &mut t)), vec![(id::SYS_LINE_LEVEL_BASE, 0)]);
        assert!(s.on_reply(id::SYS_LINE_LEVEL_BASE, 0, 60));
        t += VERIFY_DELAY;
        assert!(data(&run(&mut s, &mut t)).is_empty());
    }

    #[test]
    fn inserted_effects_are_not_read_back() {
        // The device never answers requests for an insert with a value != 0.
        let (mut s, mut t) = started();
        s.set(id::CH_FX_INS_POST, 0, 2);
        run(&mut s, &mut t);
        t += VERIFY_DELAY;
        assert!(requests(&run(&mut s, &mut t)).is_empty());
        // Removing it (0) is answered and checked.
        s.set(id::CH_FX_INS_POST, 0, 0);
        run(&mut s, &mut t);
        t += VERIFY_DELAY;
        assert_eq!(requests(&run(&mut s, &mut t)), vec![(id::CH_FX_INS_POST, 0)]);
    }

    #[test]
    fn verification_waits_until_a_drag_has_settled() {
        let (mut s, mut t) = started();
        for v in 90..100 {
            s.set(16, 0, v);
            run(&mut s, &mut t);
            t += VERIFY_DELAY / 3;
        }
        assert!(requests(&run(&mut s, &mut t)).is_empty());
        t += VERIFY_DELAY;
        assert_eq!(requests(&run(&mut s, &mut t)), vec![(16, 0)]);
        assert!(s.on_reply(16, 0, 99));
    }

    #[test]
    fn reply_older_than_a_change_is_dropped() {
        let (mut s, mut t) = started();
        s.request(16, 0);
        run(&mut s, &mut t);
        s.set(16, 0, 50);
        run(&mut s, &mut t);
        // Reply to the request sent before the change: old value, dropped.
        assert!(!s.on_reply(16, 0, 103));
        // The read-back later gets the real value.
        t += VERIFY_DELAY;
        assert_eq!(requests(&run(&mut s, &mut t)), vec![(16, 0)]);
        assert!(s.on_reply(16, 0, 50));
    }

    #[test]
    fn morph_makes_strip_requests_stale_and_cancels_their_checks() {
        let (mut s, mut t) = started();
        s.set(id::FX_EQ_LOW_GAIN, 2, 200);
        s.request(id::FX_EQ_MID_GAIN, 2);
        run(&mut s, &mut t);
        s.set(id::FX_MORPH, 2, 60);
        run(&mut s, &mut t);
        // The UI asks for the recomputed values; the old request is still on
        // its way, so the new one follows its reply.
        s.request(id::FX_EQ_MID_GAIN, 2);
        assert!(requests(&run(&mut s, &mut t)).is_empty());
        assert!(!s.on_reply(id::FX_EQ_MID_GAIN, 2, 180));
        assert_eq!(requests(&run(&mut s, &mut t)), vec![(id::FX_EQ_MID_GAIN, 2)]);
        assert!(s.on_reply(id::FX_EQ_MID_GAIN, 2, 190));
        // The EQ low gain written before the morph is not read back and
        // re-sent (the DSP replaced it); only the morph position is checked.
        t += VERIFY_DELAY;
        assert_eq!(requests(&run(&mut s, &mut t)), vec![(id::FX_MORPH, 2)]);
        assert!(s.on_reply(id::FX_MORPH, 2, 60));
        t += VERIFY_DELAY;
        assert!(changes(&run(&mut s, &mut t)).is_empty());
    }

    #[test]
    fn newer_change_wins_over_resend() {
        let (mut s, mut t) = started();
        s.set(69, 0, 1);
        run(&mut s, &mut t);
        t += VERIFY_DELAY;
        run(&mut s, &mut t);
        // The user changed it again before the read-back arrived.
        s.set(69, 0, 3);
        assert!(s.on_reply(69, 0, 0));
        assert_eq!(changes(&run(&mut s, &mut t)), vec![((69, 0), 3)]);
    }

    #[test]
    fn bulk_dump_gets_a_quiet_line() {
        let (mut s, mut t) = started();
        s.request(16, 0);
        run(&mut s, &mut t);
        s.bulk_dump();
        s.request(41, 0);
        // Waits for the outstanding reply.
        assert!(data(&run(&mut s, &mut t)).is_empty());
        s.on_reply(16, 0, 103);
        let msgs = run(&mut s, &mut t);
        assert_eq!(msgs, vec![protocol::meter_request(MeterRate::Slow)]);
        t += DUMP_SETTLE;
        assert_eq!(run(&mut s, &mut t), vec![protocol::BULK_DUMP_REQUEST.to_vec()]);
        // No requests and no fast meters while the dump is on its way ...
        t += SESSION_INTERVAL;
        let msgs = run(&mut s, &mut t);
        assert_eq!(msgs, vec![protocol::KEEPALIVE.to_vec(), protocol::meter_request(MeterRate::Slow)]);
        // ... but changes still go out.
        s.set(48, 0, 100);
        assert_eq!(changes(&run(&mut s, &mut t)), vec![((48, 0), 100)]);
        // Dump arrived: requests and fast meters resume.
        s.on_dump(t);
        let msgs = run(&mut s, &mut t);
        assert_eq!(msgs[..2], [protocol::KEEPALIVE.to_vec(), protocol::meter_request(MeterRate::Fast)]);
        assert_eq!(requests(&msgs), vec![(41, 0)]);
    }

    #[test]
    fn missing_bulk_dump_is_reported() {
        let (mut s, mut t) = started();
        s.bulk_dump();
        run(&mut s, &mut t);
        t += DUMP_SETTLE;
        run(&mut s, &mut t);
        s.bulk_dump(); // already in progress: ignored
        t += DUMP_TIMEOUT;
        let msgs = run(&mut s, &mut t);
        assert!(msgs.contains(&b"DUMP LOST".to_vec()));
        assert!(!msgs.contains(&protocol::BULK_DUMP_REQUEST.to_vec()));
    }

    #[test]
    fn wait_time_is_never_in_the_past_and_not_busy() {
        let (mut s, mut t) = started();
        for ch in 0..8 {
            s.request(16, ch);
        }
        run(&mut s, &mut t);
        match s.next(t) {
            Step::Wait(w) => {
                assert!(w >= t);
                // Next event: a reply timeout of the open requests.
                assert!(w <= t + REPLY_TIMEOUT);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn flush_returns_pending_changes() {
        let (mut s, _) = started();
        s.set(16, 0, 1);
        s.raw(protocol::meter_request(MeterRate::Slow));
        let out = s.flush();
        assert_eq!(out.len(), 2);
        assert_eq!(parse(&out[0]), Message::Param { id: 16, ch: 0, value: 1 });
    }
}
