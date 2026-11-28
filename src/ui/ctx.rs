//! Shared UI state: the parameter cache, the selected mix, the device handle
//! and the registries of widgets that must be refreshed when values change.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::time::Instant;

use ur824_mixer::device::{Device, DeviceEvent};
use ur824_mixer::params::{self, id};
use ur824_mixer::protocol::{meter_db, METER_SLOTS};

/// Lowest level shown by the meters.
pub const METER_FLOOR_DB: f32 = -60.0;
/// Fall-back speed of the meter bars in dB per second.
const METER_FALL_DB_PER_S: f32 = 30.0;

pub type Refresher = Box<dyn Fn()>;
pub type MeterSink = Box<dyn Fn(&MeterState)>;

/// A level at or above this (dBFS) counts as clipping. It is the same
/// threshold at which the meters draw the peak hold red.
pub const CLIP_DB: f32 = -0.5;
/// Level meter slots (inputs, DAW return, master); the slots above are
/// gain-reduction and other meters.
const LEVEL_SLOTS: usize = 64;
/// Meter slots of the DAW return and of the master of the metered mix.
pub const DAW_SLOTS: [usize; 4] = [56, 57, 58, 59];
pub const MASTER_SLOTS: [usize; 4] = [60, 61, 62, 63];

/// Meter slots (level, peak hold) of input channel `ch`.
pub fn input_slots(ch: u8) -> [usize; 2] {
    let s = usize::from(ch) * 2;
    [s, s + 1]
}

/// Smoothed meter values (dBFS) for every meter slot.
pub struct MeterState {
    pub level: [f32; METER_SLOTS],
    /// Latched clip indicators per slot, cleared by the user.
    clipped: [bool; METER_SLOTS],
    last: Instant,
}

impl MeterState {
    fn new() -> Self {
        Self { level: [METER_FLOOR_DB; METER_SLOTS], clipped: [false; METER_SLOTS], last: Instant::now() }
    }

    /// Whether any of `slots` has clipped since it was last reset.
    pub fn clipped(&self, slots: &[usize]) -> bool {
        slots.iter().any(|&s| self.clipped.get(s).copied().unwrap_or(false))
    }

    /// Clear the clip indicators of `slots`.
    pub fn reset_clip(&mut self, slots: &[usize]) {
        for &s in slots {
            if let Some(c) = self.clipped.get_mut(s) {
                *c = false;
            }
        }
    }

    pub fn reset_all_clips(&mut self) {
        self.clipped = [false; METER_SLOTS];
    }

    /// Apply decay towards `target` (raw slots from the latest frame).
    fn update(&mut self, target: Option<&[u32; METER_SLOTS]>) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(0.2);
        self.last = now;
        for i in 0..METER_SLOTS {
            let fallen = (self.level[i] - METER_FALL_DB_PER_S * dt).max(METER_FLOOR_DB);
            let t = target.and_then(|t| meter_db(t[i])).unwrap_or(METER_FLOOR_DB);
            self.level[i] = if t > fallen { t } else { fallen };
            // Raw values, so that a short over is caught even between two
            // repaints.
            if i < LEVEL_SLOTS && t >= CLIP_DB {
                self.clipped[i] = true;
            }
        }
    }

    /// Level and peak hold of input channel `ch` (0..27).
    pub fn input(&self, ch: u8) -> (f32, f32) {
        let s = usize::from(ch) * 2;
        (self.level[s], self.level[s + 1])
    }

    /// DAW return of the metered mix: [(level, peak) left, right].
    pub fn daw(&self) -> [(f32, f32); 2] {
        [(self.level[56], self.level[57]), (self.level[58], self.level[59])]
    }

    /// Master of the metered mix.
    pub fn master(&self) -> [(f32, f32); 2] {
        [(self.level[60], self.level[61]), (self.level[62], self.level[63])]
    }
}

pub struct Ctx {
    values: RefCell<HashMap<(u16, u8), i32>>,
    pub mix: Cell<usize>,
    pub device: RefCell<Option<Device>>,
    pub events: RefCell<Option<Receiver<DeviceEvent>>>,
    pub firmware: RefCell<Vec<(String, String)>>,
    /// Set while widgets are being updated from the cache, so that their
    /// change handlers do not write back to the device.
    suppress: Cell<bool>,
    /// Refreshers of widgets that live as long as the window.
    static_refreshers: RefCell<Vec<Refresher>>,
    /// Refreshers of the mixer strips (rebuilt when the layout changes).
    strip_refreshers: RefCell<Vec<Refresher>>,
    strip_meters: RefCell<Vec<MeterSink>>,
    static_meters: RefCell<Vec<MeterSink>>,
    pub meters: RefCell<MeterState>,
    latest_frame: RefCell<Option<(Instant, Box<[u32; METER_SLOTS]>)>>,
    /// Called (deferred) when the channel layout must be rebuilt.
    pub on_layout_change: RefCell<Option<Box<dyn Fn()>>>,
    /// Shows a short message (toast) to the user.
    pub notify: RefCell<Option<Box<dyn Fn(&str)>>>,
    /// Popovers by name (effect dialogs "fx<ch>", "reverb"), e.g. to open
    /// them from elsewhere.
    pub popovers: RefCell<HashMap<String, gtk::Popover>>,
    /// Toast overlay of the window (for messages with buttons).
    pub toasts: RefCell<Option<adw::ToastOverlay>>,
    /// Values changed since the state was last saved.
    pub dirty: Cell<bool>,
    /// Do not overwrite the saved settings file: the user has not yet
    /// decided whether to restore it (cleared by Restore or by any change
    /// made in the app).
    pub hold_autosave: Cell<bool>,
    /// The device has reported every parameter since the last connect.
    pub synced: Cell<bool>,
    /// When the current connection was opened.
    pub connected_at: Cell<Option<Instant>>,
    /// Failed bulk dumps since connecting.
    pub bulk_failures: Cell<u32>,
    layout_key: Cell<(i32, u32)>,
}

impl Ctx {
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            values: RefCell::new(HashMap::new()),
            mix: Cell::new(0),
            device: RefCell::new(None),
            events: RefCell::new(None),
            firmware: RefCell::new(Vec::new()),
            suppress: Cell::new(false),
            static_refreshers: RefCell::new(Vec::new()),
            strip_refreshers: RefCell::new(Vec::new()),
            strip_meters: RefCell::new(Vec::new()),
            static_meters: RefCell::new(Vec::new()),
            meters: RefCell::new(MeterState::new()),
            latest_frame: RefCell::new(None),
            on_layout_change: RefCell::new(None),
            notify: RefCell::new(None),
            popovers: RefCell::new(HashMap::new()),
            toasts: RefCell::new(None),
            dirty: Cell::new(false),
            hold_autosave: Cell::new(false),
            synced: Cell::new(false),
            connected_at: Cell::new(None),
            bulk_failures: Cell::new(0),
            layout_key: Cell::new((-1, 0)),
        })
    }

    /// Current value of a parameter (the table default until the device answered).
    pub fn get(&self, id: u16, ch: u8) -> i32 {
        if let Some(v) = self.values.borrow().get(&(id, ch)) {
            return *v;
        }
        params::info(id).map(|p| p.default).unwrap_or(0)
    }

    pub fn has(&self, id: u16, ch: u8) -> bool {
        self.values.borrow().contains_key(&(id, ch))
    }

    pub fn is_suppressed(&self) -> bool {
        self.suppress.get()
    }

    /// Write a parameter (from a user action). Ignored while refreshing.
    pub fn write(&self, id: u16, ch: u8, value: i32) {
        if self.suppress.get() {
            return;
        }
        let changed = self.values.borrow_mut().insert((id, ch), value) != Some(value);
        if !changed {
            return;
        }
        self.dirty.set(true);
        self.hold_autosave.set(false);
        if let Some(dev) = self.device.borrow().as_ref() {
            dev.set(id, ch, value);
            if id == params::id::FX_MORPH {
                // The DSP recomputes the compressor/EQ values from the Sweet
                // Spot library; read them back.
                for p in params::id::FX_COMP_DRIVE..=params::id::FX_TOTAL_GAIN {
                    if p != params::id::FX_MORPH {
                        dev.request(p, ch);
                    }
                }
            }
        }
        if params::id::CH_SOLO_BASE <= id && id < params::id::CH_SOLO_BASE + 4
            || params::id::DAW_SOLO_BASE <= id && id < params::id::DAW_SOLO_BASE + 4
        {
            self.update_global_solo();
        }
        self.refresh_all();
    }

    /// Write the same value to a channel and, if linked, to its partner.
    pub fn write_ch(&self, id: u16, chans: &[u8], value: i32) {
        if self.suppress.get() {
            return;
        }
        for &c in chans {
            self.write(id, c, value);
        }
    }

    /// Keep `SysSoloOnf` in line with the individual solo switches.
    fn update_global_solo(&self) {
        let any = {
            let v = self.values.borrow();
            v.iter().any(|(&(id, _), &val)| {
                val != 0
                    && ((id::CH_SOLO_BASE..id::CH_SOLO_BASE + 4).contains(&id)
                        || (id::DAW_SOLO_BASE..id::DAW_SOLO_BASE + 4).contains(&id))
            })
        };
        let want = i32::from(any);
        if self.get(id::SYS_SOLO, 0) != want {
            self.values.borrow_mut().insert((id::SYS_SOLO, 0), want);
            if let Some(dev) = self.device.borrow().as_ref() {
                dev.set(id::SYS_SOLO, 0, want);
            }
        }
    }

    /// Select the mix shown in the mixer and route the meters to it.
    pub fn select_mix(&self, mix: usize) {
        if mix != self.mix.get() {
            // The DAW and master meters now show another mix.
            let mut m = self.meters.borrow_mut();
            m.reset_clip(&DAW_SLOTS);
            m.reset_clip(&MASTER_SLOTS);
        }
        self.mix.set(mix);
        let m = mix as i32;
        // PatchDawMeter 0..3 = DAW 1/2..7/8, which feed Mix 1..4.
        self.write(id::PATCH_DAW_METER, 0, m);
        self.write(id::PATCH_MASTER_METER, 0, m);
        self.refresh_all();
    }

    /// Show a message to the user.
    pub fn message(&self, text: &str) {
        if let Some(f) = self.notify.borrow().as_ref() {
            f(text);
        }
    }

    /// Getter usable with the pure helpers in `params`.
    pub fn getter(&self) -> impl Fn(u16, u8) -> i32 + '_ {
        move |id, ch| self.get(id, ch)
    }

    pub fn add_static_refresher(&self, f: Refresher) {
        self.static_refreshers.borrow_mut().push(f);
    }

    pub fn add_strip_refresher(&self, f: Refresher) {
        self.strip_refreshers.borrow_mut().push(f);
    }

    pub fn add_strip_meter(&self, f: MeterSink) {
        self.strip_meters.borrow_mut().push(f);
    }

    pub fn add_static_meter(&self, f: MeterSink) {
        self.static_meters.borrow_mut().push(f);
    }

    pub fn clear_strips(&self) {
        self.strip_refreshers.borrow_mut().clear();
        self.strip_meters.borrow_mut().clear();
        // The effect pop-ups belong to the input columns being rebuilt.
        self.popovers.borrow_mut().retain(|k, _| !k.starts_with("fx"));
    }

    /// Push the cached values into every registered widget.
    pub fn refresh_all(&self) {
        if self.suppress.replace(true) {
            return; // already refreshing
        }
        for f in self.static_refreshers.borrow().iter() {
            f();
        }
        for f in self.strip_refreshers.borrow().iter() {
            f();
        }
        self.suppress.set(false);
        self.check_layout();
    }

    /// Rebuild the strips when the digital mode or the channel pairing changed.
    fn check_layout(&self) {
        let mode = self.get(id::SYS_DIGITAL_MODE, 0);
        let mut pairs = 0u32;
        for pair in 0..14u8 {
            if self.get(id::CH_PAIR, pair * 2) != 0 {
                pairs |= 1 << pair;
            }
        }
        let key = (mode, pairs);
        if self.layout_key.replace(key) != key {
            if let Some(cb) = self.on_layout_change.borrow().as_ref() {
                cb();
            }
        }
    }

    /// Store a value reported by the device. Returns true if it changed.
    pub fn store_from_device(&self, id: u16, ch: u8, value: i32) -> bool {
        let changed = self.values.borrow_mut().insert((id, ch), value) != Some(value);
        if changed {
            self.dirty.set(true);
        }
        changed
    }

    /// Forget all cached values (on connect, so that a fresh device state
    /// is read).
    pub fn clear_values(&self) {
        self.values.borrow_mut().clear();
        self.synced.set(false);
    }

    /// Parameters the device has not reported yet.
    pub fn missing(&self) -> Vec<(u16, u8)> {
        let v = self.values.borrow();
        params::PARAMS
            .iter()
            .flat_map(|p| (0..p.channels).map(move |c| (p.id, c)))
            .filter(|k| !v.contains_key(k))
            .collect()
    }

    /// True when the state is complete enough to be saved or compared: every
    /// parameter reported, or – a few seconds after connecting – all but a
    /// handful. The device never answers single requests for an inserted
    /// effect (up to 8 Channel Strips plus the Guitar Amp), so those may be
    /// missing when the bulk dump could not be used.
    pub fn state_complete(&self) -> bool {
        let missing = self.missing();
        missing.is_empty()
            || ((missing.len() <= 8 || missing.iter().all(|k| params::is_insert(k.0)))
                && self.connected_at.get().is_some_and(|t| t.elapsed().as_secs() >= 8))
    }

    /// Current values of everything that belongs to a saved state.
    pub fn snapshot(&self) -> ur824_mixer::settings::State {
        let v = self.values.borrow();
        ur824_mixer::settings::keys().filter_map(|k| v.get(&k).map(|val| (k, *val))).collect()
    }

    /// Write many values at once (one refresh at the end).
    pub fn write_batch(&self, writes: &[(u16, u8, i32)]) {
        {
            let mut v = self.values.borrow_mut();
            for &(id, ch, val) in writes {
                v.insert((id, ch), val);
            }
        }
        if let Some(dev) = self.device.borrow().as_ref() {
            for &(id, ch, val) in writes {
                dev.set(id, ch, val);
            }
            if writes.iter().any(|w| w.0 == params::id::FX_MORPH) {
                // Morph made the DSP recompute the strip values that may
                // have been sent before it; read them back.
                for &(id, ch, _) in writes.iter().filter(|w| (params::id::FX_COMP_DRIVE..=params::id::FX_TOTAL_GAIN).contains(&w.0)) {
                    dev.request(id, ch);
                }
            }
        }
        self.dirty.set(true);
        self.update_global_solo();
        self.refresh_all();
    }

    pub fn store_meter_frame(&self, frame: Box<[u32; METER_SLOTS]>) {
        *self.latest_frame.borrow_mut() = Some((Instant::now(), frame));
    }

    /// Advance meter ballistics and repaint the meters. The latest frame stays
    /// the target until it is older than 250 ms (frames arrive at 20 Hz).
    pub fn tick_meters(&self) {
        {
            let latest = self.latest_frame.borrow();
            let target = latest
                .as_ref()
                .filter(|(t, _)| t.elapsed().as_millis() < 250)
                .map(|(_, f)| &**f);
            self.meters.borrow_mut().update(target);
        }
        let m = self.meters.borrow();
        for f in self.strip_meters.borrow().iter().chain(self.static_meters.borrow().iter()) {
            f(&m);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ur824_mixer::protocol::{METER_UNITS_PER_DB, METER_ZERO_DBFS};

    fn raw(db: f32) -> u32 {
        (METER_ZERO_DBFS + db * METER_UNITS_PER_DB).round() as u32
    }

    #[test]
    fn clip_indicator_latches_until_reset() {
        let mut m = MeterState::new();
        let mut frame = [0u32; METER_SLOTS];
        frame[input_slots(2)[0]] = raw(-6.0);
        m.update(Some(&frame));
        assert!(!m.clipped(&input_slots(2)));
        // An over on input 3 (peak slot) …
        frame[input_slots(2)[1]] = raw(0.0);
        // … and a gain-reduction value, which is not a level.
        frame[66] = 8100;
        m.update(Some(&frame));
        assert!(m.clipped(&input_slots(2)));
        assert!(!m.clipped(&[66]));
        assert!(!m.clipped(&input_slots(3)));
        // Stays lit when the level falls again, until it is reset.
        m.update(Some(&[0u32; METER_SLOTS]));
        assert!(m.clipped(&input_slots(2)));
        m.reset_clip(&input_slots(2));
        assert!(!m.clipped(&input_slots(2)));
        // Master clip, reset all.
        let mut frame = [0u32; METER_SLOTS];
        frame[MASTER_SLOTS[2]] = raw(0.3);
        m.update(Some(&frame));
        assert!(m.clipped(&MASTER_SLOTS));
        m.reset_all_clips();
        assert!(!m.clipped(&MASTER_SLOTS));
    }
}
