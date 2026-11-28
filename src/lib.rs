//! Library part of UR824 Mixer: the reverse-engineered control protocol of the
//! Steinberg UR824 DSP mixer, its parameter map and raw-MIDI device access.
//!
//! The GUI lives in the binary (`src/main.rs`, `src/ui/`); this library can be
//! reused by other front ends or command line tools.

pub mod analyzer;
pub mod device;
pub mod fxtables;
pub mod params;
pub mod pipewire;
pub mod protocol;
pub mod scheduler;
pub mod settings;
