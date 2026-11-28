//! The spectrum analyzer behind the EQ curve of the effect dialog.
//!
//! Only the input whose effect dialog is open is captured, and only while
//! the analyzer is switched on and a Channel Strip is inserted there (the
//! dialog shows no EQ otherwise). Closing the dialog stops the capture.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::glib;
use gtk::prelude::*;

use super::ctx::Ctx;
use super::persist;
use super::widgets::{register, Scope};
use ur824_mixer::analyzer::{Analyzer, Status};
use ur824_mixer::params::{self, id, Insert};
use ur824_mixer::pipewire;

/// What the EQ graph shows behind the curve.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpectrumView {
    /// Band levels in dBFS (`analyzer::band_center`); empty while there is
    /// nothing to show.
    pub bands: Vec<f32>,
    /// Source and signal point, or why there is no spectrum.
    pub label: String,
}

pub type SharedView = Rc<RefCell<Option<SpectrumView>>>;

/// Without new samples for this long the spectrum is taken down.
const STALE: Duration = Duration::from_millis(600);
const POLL: Duration = Duration::from_millis(33);

struct Running {
    aux: Vec<usize>,
    rate: u32,
    analyzer: Analyzer,
    generation: u64,
    last_data: Instant,
}

enum Want {
    Off,
    /// Nothing to capture; show why.
    Message(String),
    Capture { aux: Vec<usize>, rate: u32, label: String },
}

pub struct AnalyzerUi {
    ctx: Rc<Ctx>,
    enabled: Cell<bool>,
    /// Channels of the effect dialog that is open.
    open: RefCell<Option<Vec<u8>>>,
    running: RefCell<Option<Running>>,
    label: RefCell<String>,
    pub view: SharedView,
    graphs: RefCell<Vec<gtk::DrawingArea>>,
    toggles: RefCell<Vec<gtk::ToggleButton>>,
    timer: RefCell<Option<glib::SourceId>>,
}

impl AnalyzerUi {
    pub fn new(ctx: &Rc<Ctx>) -> Rc<Self> {
        let a = Rc::new(Self {
            ctx: ctx.clone(),
            enabled: Cell::new(persist::analyzer_enabled()),
            open: RefCell::new(None),
            running: RefCell::new(None),
            label: RefCell::new(String::new()),
            view: Rc::new(RefCell::new(None)),
            graphs: RefCell::new(Vec::new()),
            toggles: RefCell::new(Vec::new()),
            timer: RefCell::new(None),
        });
        // Follow insert position, digital mode, sample rate and connection.
        let w = Rc::downgrade(&a);
        register(
            ctx,
            Scope::Static,
            Box::new(move || {
                if let Some(a) = w.upgrade() {
                    a.update();
                }
            }),
        );
        a
    }

    /// A graph that draws [`Self::view`] and must be repainted with it.
    pub fn add_graph(&self, graph: &gtk::DrawingArea) {
        self.graphs.borrow_mut().push(graph.clone());
    }

    /// A switch for the analyzer. All switches stay in step.
    pub fn toggle(self: &Rc<Self>) -> gtk::ToggleButton {
        let b = gtk::ToggleButton::with_label("ANALYZER");
        b.add_css_class("graph-toggle");
        b.set_active(self.enabled.get());
        b.set_tooltip_text(Some(
            "Spectrum of this input behind the EQ curve. Only this channel is recorded \
             (through PipeWire), and only while the dialog is open. With INS.FX it shows \
             the signal after the Channel Strip, with MON.FX before it.",
        ));
        let w = Rc::downgrade(self);
        b.connect_toggled(move |t| {
            if let Some(a) = w.upgrade() {
                a.set_enabled(t.is_active());
            }
        });
        self.toggles.borrow_mut().push(b.clone());
        b
    }

    fn set_enabled(self: &Rc<Self>, on: bool) {
        if self.enabled.replace(on) == on {
            return;
        }
        persist::set_analyzer_enabled(on);
        for t in self.toggles.borrow().iter() {
            if t.is_active() != on {
                t.set_active(on);
            }
        }
        self.update();
    }

    /// The effect dialog of `chans` opened.
    pub fn open(self: &Rc<Self>, chans: &[u8]) {
        *self.open.borrow_mut() = Some(chans.to_vec());
        self.update();
    }

    /// The effect dialog of `chans` closed.
    pub fn close(self: &Rc<Self>, chans: &[u8]) {
        let ours = self.open.borrow().as_deref() == Some(chans);
        if ours {
            *self.open.borrow_mut() = None;
            self.update();
        }
    }

    fn want(&self) -> Want {
        if !self.enabled.get() {
            return Want::Off;
        }
        let Some(chans) = self.open.borrow().clone() else { return Want::Off };
        let c = &self.ctx;
        let ins = params::channel_insert(&c.getter(), chans[0]);
        if !matches!(ins, Insert::Strip { .. }) {
            return Want::Off;
        }
        if c.device.borrow().is_none() {
            return Want::Message("UR824 not connected".into());
        }
        let mode = c.get(id::SYS_DIGITAL_MODE, 0);
        let fs = if c.has(id::SYS_FS, 0) { c.get(id::SYS_FS, 0).clamp(0, 5) } else { 1 };
        let inputs = params::input_channels(mode);
        let names = chans
            .iter()
            .map(|&ch| inputs.iter().find(|i| i.ch == ch).map_or_else(|| format!("CH {}", ch + 1), |i| i.name.to_uppercase()))
            .collect::<Vec<_>>()
            .join(" + ");
        let Some(aux) = chans.iter().map(|&ch| pipewire::capture_aux(mode, fs, ch)).collect::<Option<Vec<_>>>() else {
            return Want::Message(format!("{names} is not recorded at {}", params::SAMPLE_RATES[fs as usize]));
        };
        let mut label = format!("{names} · {}", if ins.is_ins() { "POST FX" } else { "PRE FX" });
        if c.get(id::PATCH_LOOPBACK, 0) != 0 {
            label.push_str(" · LOOPBACK ON");
        }
        Want::Capture { aux, rate: params::SAMPLE_RATE_HZ[fs as usize], label }
    }

    /// Start, restart or stop the capture to match the current state.
    fn update(self: &Rc<Self>) {
        match self.want() {
            Want::Off => {
                self.stop();
                self.set_view(None);
            }
            Want::Message(m) => {
                self.stop();
                self.set_view(Some(SpectrumView { bands: Vec::new(), label: m }));
            }
            Want::Capture { aux, rate, label } => {
                *self.label.borrow_mut() = label;
                let same = self.running.borrow().as_ref().is_some_and(|r| r.aux == aux && r.rate == rate);
                if !same {
                    self.stop();
                    let analyzer = Analyzer::start(aux.clone(), rate);
                    *self.running.borrow_mut() =
                        Some(Running { aux, rate, analyzer, generation: 0, last_data: Instant::now() });
                    self.start_timer();
                }
                self.tick();
            }
        }
    }

    fn start_timer(self: &Rc<Self>) {
        if self.timer.borrow().is_some() {
            return;
        }
        let w = Rc::downgrade(self);
        let source = glib::timeout_add_local(POLL, move || {
            let Some(a) = w.upgrade() else { return glib::ControlFlow::Break };
            if a.tick() {
                glib::ControlFlow::Continue
            } else {
                a.timer.borrow_mut().take();
                glib::ControlFlow::Break
            }
        });
        *self.timer.borrow_mut() = Some(source);
    }

    /// Stop the capture (kills pw-record).
    fn stop(&self) {
        self.running.borrow_mut().take();
        if let Some(source) = self.timer.borrow_mut().take() {
            source.remove();
        }
    }

    /// Take new levels from the analyzer. Returns false when none runs.
    fn tick(&self) -> bool {
        let view = {
            let mut running = self.running.borrow_mut();
            let Some(r) = running.as_mut() else { return false };
            let label = self.label.borrow().clone();
            match r.analyzer.poll(r.generation) {
                Some((generation, bands)) => {
                    r.generation = generation;
                    r.last_data = Instant::now();
                    SpectrumView { bands, label }
                }
                None if r.last_data.elapsed() < STALE && self.view.borrow().is_some() => {
                    // Keep the picture, but follow label changes at once.
                    let mut v = self.view.borrow().clone().unwrap_or_default();
                    if v.bands.is_empty() {
                        return true;
                    }
                    v.label = label;
                    v
                }
                None => {
                    let why = match r.analyzer.status() {
                        Status::Failed(e) => e,
                        Status::Starting | Status::Running => "waiting for audio".into(),
                    };
                    SpectrumView { bands: Vec::new(), label: format!("{label} · {why}") }
                }
            }
        };
        self.set_view(Some(view));
        true
    }

    fn set_view(&self, view: Option<SpectrumView>) {
        if *self.view.borrow() == view {
            return;
        }
        *self.view.borrow_mut() = view;
        for g in self.graphs.borrow().iter() {
            g.queue_draw();
        }
    }
}
