# UR824 Mixer

A native GNOME control panel for the built-in DSP mixer of the **Steinberg UR824**
USB audio interface – a Linux replacement for Steinberg's *dspMixFx UR824*, with a
dark broadcast-console look: aligned channel columns, rotary knobs, EQ and dynamics
thumbnails, tally bars, peak readouts and metal-cap faders.

Written in Rust with GTK 4 and libadwaita. It talks directly to the interface over
its USB MIDI control port. No kernel driver, no Wine, no Windows tools are needed.

![Mixer](docs/screenshots/mixer.png)

| Channel Strip (FX dialog) | Guitar Amp (FX dialog) | REV-X settings |
|---|---|---|
| ![Channel Strip](docs/screenshots/effects.png) | ![Guitar Amp](docs/screenshots/amp.png) | ![REV-X](docs/screenshots/reverb.png) |

| Outputs | Settings |
|---|---|
| ![Outputs](docs/screenshots/outputs.png) | ![Settings](docs/screenshots/settings.png) |

## Features

- **Header navigation**: app icon, MIX 1–4 and the PHONES buttons on the left; OUTPUTS and
  SETTINGS on the right
- **Four independent monitor mixes** (Mix 1–4), as on the hardware
  - per input: fader (−∞ … +6 dB, dspMixFx fader law), pan, mute, solo
  - stereo link, phase invert, high-pass filter, REV-X send
  - DAW return of each mix (DAW Out 1/2 → Mix 1, 3/4 → Mix 2, …), master fader/balance/mute
  - a large output-level knob in the master column for the line output the mix plays on. It
    follows the front-panel OUTPUT LEVEL knob live, or sets the fixed level when the output
    does not follow the knob.
  - double click resets a fader to 0 dB and a pan to centre
- **Live level meters** at 20 Hz for every input, for the DAW return and for the master
  of the shown mix, with peak hold
- **Clip indicators**: the peak readout above a fader turns into a red lamp after an over
  (≥ −0.5 dBFS) and stays lit until you click it (*Reset Clip Indicators* in the menu clears
  all)
- **Scenes** (SCENES button): store the mixer and effect settings under a name and recall them
  with a click or **Ctrl+1 … Ctrl+9**, with Undo. A scene holds exactly what the UR824 itself
  counts as a scene: inputs, DAW returns, masters, effects and REV-X – recalling one never
  changes the output routing or the system settings.
- **Copy Mix** (menu → *Copy This Mix To…*): copies the levels, pans and on switches of all
  inputs, the DAW return and the REV-X return of the shown mix to another mix, with Undo.
  Solo switches and the target's master level stay as they are.
- **Headphones**: assign any mix to PHONES 1 / PHONES 2 (from the mixer page or the
  Outputs page)
- **Output routing**: LINE OUT 1/2 … 7/8 and OPTICAL OUT A/B (Mix 1–4, DAW outs,
  direct inputs). Includes the OUTPUT LEVEL knob assignment and fixed line levels.
- **Effects**, all in the FX dialog of each input column (no separate page)
  - insert a **Sweet Spot Morphing Channel Strip** or **Guitar Amp Classics** as INS.FX
    (recorded and monitored) or MON.FX (monitor only). Free strips are allocated
    automatically, and stereo channels get a strip pair.
  - Channel Strip: EQ and compressor curves, morph, total gain, compressor (drive, attack,
    release, ratio, knee, side-chain F/G/Q, on/off) and 3-band EQ (F/G/Q, on/off) with real
    units. Clicking the EQ or dynamics thumbnail of a column opens the dialog.
  - **Spectrum analyzer** behind the EQ curve, switched with ANALYZER in the corner of the graph
    (the setting is remembered). Only the input whose dialog is open is recorded, through PipeWire
    (`pw-record`), and only while the dialog is open. With INS.FX it shows the signal after the
    Channel Strip, with MON.FX before it.
  - Guitar Amp Classics: Clean / Crunch / Lead / Drive with each model's controls, speaker
    cabinet and microphone position
- **REV-X reverb** in the REV-X column, laid out like an input channel: on/off at the top,
  thumbnails of the reverb tail and the filter band, a TIME knob, FEED (which mix feeds it)
  and the return fader and ON switch. Clicking a thumbnail opens all settings: type, feed,
  time, room size, decay, diffusion, filters, return levels and the DAW FX bus
  (DAW Out 9/10).
- **Settings memory**: the UR824 forgets changes when it is switched off, unless they were
  saved to the device (dspMixFx can do that; the command is not known yet). UR824 Mixer
  saves every change to `~/.config/ur824-mixer/state.json` and writes it back when the device
  connects, with an *Undo* button. "Save Settings As…" and "Load Settings…" store named setups.
- **Settings page**: firmware, sample rate, optical format (ADAT / S/PDIF), HPF frequency,
  settings memory, background mode and autostart
- **Named audio devices for PipeWire** (Settings page or `ur824ctl pipewire`): PipeWire shows the
  UR824 as one device with the channels AUX0 … AUX25. UR824 Mixer can add named devices
  – “UR824 Analog 1/2”, “UR824 S/PDIF A”, “UR824 Mix 1 (DAW 1/2)”, “UR824 REV-X Send
  (DAW 9/10)”, … – for the sound settings and every application. Inputs are mono or stereo as
  linked in the mixer (“UR824 Analog 1” and “UR824 Analog 2” when 1/2 are not linked). The
  devices follow the optical format and the channel links and take effect after a PipeWire
  restart; after a change the app offers to update them.
- **Runs in the background**: closing the window keeps the app running with a monochrome icon
  in the top bar (StatusNotifierItem / AppIndicator). The icon opens the window again or
  quits the app. In the background it keeps restoring your settings when the UR824 is
  switched on. Optional **start at login** (Settings page).
- The window opens wide enough for all channels on the first start and keeps the size
  (and maximized state) you choose
- Automatic reconnect when the interface is switched off or unplugged
- `ur824ctl` command line tool for scripting (get/set/dump/meters)

## Requirements

- Steinberg UR824 connected via USB. Linux drives it class-compliant with `snd-usb-audio`,
  which provides audio and the control port.
- GTK ≥ 4.14 and libadwaita ≥ 1.7 (developed on Ubuntu 26.04 with GTK 4.22 / libadwaita 1.9)
- Rust ≥ 1.80 to build

```sh
sudo apt install cargo libgtk-4-dev libadwaita-1-dev     # Debian / Ubuntu
```

## Build, run, install

```sh
cargo build --release
./target/release/ur824-mixer          # run from the source tree
./install.sh                          # install to ~/.local (binary, .desktop, icon)
```

After `./install.sh` the app appears as **UR824 Mixer** in the GNOME app grid.

### Debian / Ubuntu package

A ready-made package for Ubuntu 26.04 (amd64) is attached to each
[release](https://github.com/andeedotnet/UR824-Mixer/releases):

```sh
sudo apt install ./ur824-mixer_1.0.0_amd64.deb
```

To build the package yourself:

```sh
packaging/build-deb.sh                      # → target/debian/ur824-mixer_1.0.0_amd64.deb
sudo apt install ./target/debian/ur824-mixer_1.0.0_amd64.deb
```

The top-bar icon needs a StatusNotifierItem host. Ubuntu includes one
(`gnome-shell-extension-appindicator`); on other GNOME systems install the
AppIndicator extension.

`ur824-mixer --background` starts with only the icon in the top bar. The autostart
entry uses it.

Your user needs read/write access to `/dev/snd/midiC<card>D0`. On a normal desktop
session, logind grants this automatically.

## Command line tool

```sh
ur824ctl info                 # control port and firmware versions
ur824ctl get 68               # PHONES 1 source (0..3 = Mix 1..4)
ur824ctl set 68 0 1           # PHONES 1 ← Mix 2
ur824ctl get 16 2             # Mix 1 fader of analog input 3
ur824ctl dump                 # every parameter the app knows
ur824ctl meters 10            # input / DAW / master levels in dBFS for 10 s
ur824ctl pipewire             # print the PipeWire configuration for named devices
ur824ctl pipewire --install   # … install it (then restart PipeWire); --remove to undo
```

Parameter ids are listed in [docs/PARAMETERS.md](docs/PARAMETERS.md).

## How it works

The UR824 has no MIDI jacks, but it exposes a vendor USB MIDI interface. Linux shows it as
the raw MIDI device "Steinberg UR824 MIDI 1". dspMixFx controls the DSP through this port
with Yamaha-style SysEx messages: parameter change, parameter request, a keepalive that
opens a host session, a meter stream and bulk dumps. The protocol was reverse engineered
on the device and from the parameter tables in the Windows software:

- [docs/PROTOCOL.md](docs/PROTOCOL.md) – complete protocol specification
- [docs/PARAMETERS.md](docs/PARAMETERS.md) – all 221 parameters with ranges, value laws
  and verification status
- [docs/REVERSE_ENGINEERING.md](docs/REVERSE_ENGINEERING.md) – method, evidence and open
  questions
- [tools/](tools/) – Python probe and extraction tools used during the analysis

### Source layout

```
src/protocol.rs   SysEx encoding/decoding, meter frames, 8-to-7 unpacking (unit tested)
src/params.rs     parameter ids, ranges, value laws, routing option lists, channel layout
src/settings.rs   saved-state file format and the ordered diff used to restore it
src/scheduler.rs  outgoing traffic: coalescing, pacing, request window, reply
                  matching with retry, write verification, bulk dump on a quiet
                  line, keepalive + meter stream (pure logic, unit tested)
src/device.rs     raw MIDI access: non-blocking I/O, writer and reader threads
src/lib.rs        library crate (protocol + params + device)
src/main.rs       GTK application
src/fxtables.rs   display tables of the Channel Strip (attack, release, ratio, Q, frequency)
src/pipewire.rs   PipeWire configuration for named devices (channel layout per optical format)
src/ui/           window, mixer strips, meters, scenes, effects editors, preference pages, stylesheet
src/bin/ur824ctl.rs  command line tool
src/ui/tray.rs    status icon in the top bar (StatusNotifierItem via ksni)
data/             .desktop file, AppStream metainfo, app icon and symbolic tray icon
packaging/        build-deb.sh – builds the .deb package
```

Rapid fader movements are coalesced, so only the latest value per parameter is sent, and
requests are paced so that the device is never flooded. The protocol has no
acknowledgements and the device drops replies under load, so every request is matched
with its reply and sent again if the reply does not come, and every change is read back
once it has settled and sent again if the device did not take it
([docs/PROTOCOL.md §5.3](docs/PROTOCOL.md#53-pacing-and-lost-replies)). When widgets are
updated from the device, their change handlers are suppressed, so values are never echoed
back.

## Safety notes

- Every change is applied **live** to the DSP, and the device has no undo. Changing routing,
  masters or the optical format can make outputs suddenly louder or silent. Keep monitor
  levels low while experimenting.
- The UR824 only keeps settings over a power cycle that dspMixFx saved to the device. Changes
  made with this app are restored by the app when the device connects. Keep "Restore saved
  settings when the UR824 connects" on (Settings page) to do this automatically. Without the app,
  the device starts with its last saved state.
- When you select a mix, the app switches the device's meter source to that mix
  (`PatchDawMeter` / `PatchMasterMeter`). dspMixFx does the same.
- Only one program can open the control port at a time. A DAW that opens the
  "Steinberg UR824 MIDI 1" port blocks the app, and the app tells you so.

## Status and limitations

Verified on a UR824 with firmware MAIN V2.11 / DICE V1.50 at 48 kHz.

- Not implemented yet: loading other **Sweet Spot Data** presets into a Channel Strip (the
  morph library format is documented) and the gain-reduction meters (their meter slots are
  known, the scale is not). Scenes are stored on the computer; the device's own scene
  memory is not used (its commands are unknown).
- The Channel Strip pairing for stereo channels (1/2, 3/4, …) is inferred from the manual's
  limitation table. dspMixFx was not observed doing it.
- REV-X advanced parameters are shown as raw steps, because their value scaling is not
  decoded.
- The input channel layout in ADAT mode and the 88.2–192 kHz channel counts come from
  the parameter structure and the manual. They were not tested with ADAT gear.
- No "stop" command is known for the meter stream. On exit the app lowers it to the
  slowest rate.

## Credits

- Protocol prior art for the UR44C: [askoriy/urcontrol](https://github.com/askoriy/urcontrol)
- Steinberg / Yamaha for the hardware. This project is not affiliated with them.

## License

MIT
