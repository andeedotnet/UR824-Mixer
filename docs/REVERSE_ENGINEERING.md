# Reverse engineering notes: UR824 dspMixFx protocol

This file describes how the protocol in [PROTOCOL.md](PROTOCOL.md) and the
table in [PARAMETERS.md](PARAMETERS.md) were found. For each finding it gives
the evidence, so later work can tell solid results from guesses.

Everything was done on Linux with only the UR824 attached through USB. No
Windows machine or USB sniffer was used. The Windows software was examined
statically and never executed.

## 1. Starting point

* `amixer -c UR824 contents` showed **no mixer controls at all**. ALSA treats
  the UR824 as a vendor-specific device. Its audio streams work (26 playback /
  24 capture channels at 48 kHz, S24_3LE), but nothing in ALSA exposes the DSP.
* `lsusb -v -d 0499:1505` showed four vendor-class (0xFF) interfaces:
  * 0: an audio-control-like interface with input/output terminals only (no
    feature or mixer units)
  * 1/2: isochronous playback and capture
  * 3: a MIDI-streaming-style interface (bulk EP 0x01/0x82) with one external
    IN jack and one external OUT jack
* ALSA created `hw:1,0,0` "Steinberg UR824 MIDI 1". The UR824 has **no MIDI
  jacks**, so this port was the obvious candidate for the control channel.
* Prior art: [askoriy/urcontrol](https://github.com/askoriy/urcontrol) for the
  UR44C. It says that the UR-C devices have a second, hidden MIDI port wired
  to the DSP, controlled by Yamaha SysEx. Its Wireshark dissector lists
  message shapes for model `0x14`: keepalive, parameter change/request/reply,
  meters, firmware, and the startup dump.

## 2. First contact (read-only)

1. Listening passively on the port for 2 s produced nothing.
2. The universal identity request `F0 7E 7F 06 01 F7` got no reply.
3. **Model scan:** `F0 43 30 3E <m> 00 70 02 F7` was sent for every
   `m = 00..7F`. Only `m = 14` answered:
   `BOOT V2.11 / MAIN V2.11 / DICE V1.50`. So the UR824 uses the same model id
   as the UR44C.
4. UR44C requests `00 03`, `02 03 32 7F` and the keepalive got no reply at
   first.
5. The UR44C parameter request `… 01 04 02 00 pp pp 00 00 cc F7` got **no
   reply**. urcontrol also lists an "unknown startup request" with address
   `01 01 00`. In that form, `F0 43 30 3E 14 01 01 00 <p1> <p0> 00 00 <ch> F7`
   **was answered** with a 19-byte change-format message. That is the UR824
   parameter request.
6. The UR44C "startup configure" message `F0 43 20 3E 14 01 01 00 00 00 00 03 F7`
   is a dump request (type `2n`). It returned a 6800-byte bulk dump named
   `F_All`.

The ALSA rawmidi node was used directly (`os.open("/dev/snd/midiC1D0", O_RDWR|O_NONBLOCK)`)
from small Python scripts. A reader thread split the byte stream into SysEx
messages.

## 3. Mapping the parameter space

* All ids 0..299 were queried on channels 0..47, about 1 ms apart. 221 ids
  (0..220) answered. Beyond each parameter's real channel range, the replies
  held junk (512, 4, 33636045, …). From the patterns, the channel counts are
  28 (input channels), 8 (channel strips), 72 (morph library), 4 (id 81),
  and 1 (everything else).
* The values gave first hints:
  * 103 is the default level (0 dB, as on the UR44C).
  * There are four level ids (16..19) and four pan ids (21..24), which means
    **4 mixes**.
  * Inputs 16/17 and 26/27 are panned −16/+16, which looks like stereo pairs.
  * Ids 82..103 match the UR44C channel-strip defaults (100, 184, 159, 30, …).
* The dump's 8-to-7 packing was found by trial: 7 data bytes followed by an
  MSB byte (bit 6 = first byte). This produced a clean directory of 4-byte
  entries (`00 pp 01 01`).

## 4. Meters

* A scan of `F0 43 30 3E 14 00 <x> F7` and `… 02 <x> F7` (x = 00..7F,
  read-only requests) produced 320-byte frames `F0 43 10 3E 14 02 02 …`. The
  first frame arrived ~0.2 s after the `02 02` request, so `02 02` is the
  meter request. A single request gave 10 frames over 2 s.
* Shortly afterwards the meter request stopped working completely, while
  parameter requests still worked. Looking back, the session's first probe
  batch had included the UR44C keepalive `F0 43 10 3E 14 00 04 02 F7`.
  Sending it again restored metering at once. So **the keepalive opens a host
  session that metering needs**.
* With a session open, the plain request runs at 5 Hz. Adding one argument
  byte (`00..08`) switches to 20 Hz, and `7F` to 10 Hz. Once started, the
  stream ran on for minutes. When nobody had the port open, frames seemed to
  pile up and were delivered in a burst on the next `open()`.
* **Layout:** the 312 payload bytes are 104 slots of 3 × 7 bit. A noisy
  analog input 3 showed up in slots 4/5, which suggests (current, peak) pairs
  per input channel. Spotify was playing through PipeWire on playback
  channels AUX0/AUX1. Its level followed slots 56..63, which were checked
  against `pw-record` of the sink monitor.
* **Calibration:** `PatchDawMeter` (70) was set to 4 (DAW 9/10), which is not
  routed to any physical output in the current setup. A 1 kHz sine was then
  played with `pw-cat --channel-map AUX8,AUX9` at known levels:

  | dBFS | −3 | −6 | −12 | −20 | −30 | −40 | −50 | −60 |
  |------|----|----|-----|-----|-----|-----|-----|-----|
  | value | 7497 | 7189 | 6574 | 5756 | 4732 | 3707 | 2683 | 1660 |

  The fit is exactly `value = 7804 + 102.4·dBFS`. Silence reads 0.

## 5. Semantics by experiment

Write experiments followed one rule: **only lower something** (level to 0 or
on-flag to 0), keep it there for ~0.35 s, read the meters, and restore the
original value at once. Every restore was then read back.

| experiment | result |
|------------|--------|
| ids 16..19 → 0 on channels 16/17 and 26/27 | no change on the DAW meters (these are input channels, not the DAW return) |
| id 16 → 0 for each channel 0..27 | no change on slots 56..63 |
| ids 25..56 → 0, one at a time (global) | 29, 33, 44 and 48 dropped the master meter (slots 60/62) to the decay level. The others had no visible effect, because their mix is not metered. |
| id 70 (DAW meter source) = 0..4 | only 0 (DAW 1/2) showed Spotify. 1..4 were silent. |
| id 71 (master meter source) = 0..3 | Mix 1 showed Spotify. Mix 2 was silent. Mix 3/4 showed analog noise. So DAW 1/2 feeds Mix 1 only. |
| tone on playback 9/10 + id 70 = 4 | visible on the meter: DAW 9/10 is a separate meterable source (the FX bus) |

One slip: an aborted calibration script (a broken pipe from `pw-cat`) left id
70 at 4. It was found when the values were read again and restored to 0.

## 6. The Windows software (static analysis)

* The user supplied the Operation Manual, the USB driver package
  (`YSUSB_V2111_Win.zip`, driver only) and the firmware updater. The mixer
  software comes as **TOOLS for UR824 V2.2.0**, which is
  `https://download.steinberg.net/downloads_hardware/UR824/PC/2.2.0/TOOLS_for_UR824_V220_Win.zip`.
* `setup.exe` is an Inno Setup 5.5.7 installer. `innoextract` (unpacked from
  the Ubuntu .deb without root) yields `URApComm.cab` / `URAp64.cab`, and
  `cabextract` turns those into `dspmixfx_ur824.exe` (Qt 4), `memapi_ur824.dll`
  (32-bit; `.dll1` = 64-bit), `ur824_extension.dll` (Cubase), and the effect
  DLLs (`channelstrip_ur824.dll`, `rev*_ur824.dll`, `ga_classics_*_ur824.dll`).
* `strings` on `memapi_ur824.dll` showed internal parameter names
  (`ChSendMixBus1Level`, `PatchHeadPhone1Output`, `SysOutputLevelKnob`, …) and
  option labels (`MIX 1 L/R`, `DAW OUT 1/2`, `DIRECT OUT 1/2`,
  `A:ADAT B:S/PDIF`, …).
* **Parameter table:** the code holds pointers to the name strings inside
  44-byte records in `.rdata`. Layout relative to the name pointer `N`:
  `N−40` id (u16) | 0xFFFF, `N−36` flags, `N−32` group, `N−28` ?, `N−24` 0x38,
  `N−20` mask, `N−16` max, `N−12` min, `N−8` default, `N−4` pointer to the live
  value, `N` name pointer.

  The first attempt took the id from `N+4`, which is the *next* record. That
  produced an off-by-one at group boundaries (for example "19 =
  ChFxInsPostPatch"). Live data contradicted it: id 19 holds level values of
  103. Reading the id at `N−40` makes every id match the experiments (16..19
  levels, 21..24 pans, 29 DAW on, 48 master level) and the ranges (85 attack
  57..283, 86 release 24..300).

  Searching for records structurally (id word `xxxx FFFF` plus `0x38` at +16)
  finds all 221 ids, including `HaP48VOnf` (81) and the `Morph*` library
  (125..143).
* The string pool lies in **reverse source order**: names in reverse table
  order, and option lists reversed. This fixes the order of lists such as
  HPF 40/60/80/100/120 Hz and the GUI routing labels.
* **Display tables:** arrays of pointers to value strings give the exact
  laws (file offsets in the 32-bit DLL):
  * 0x25560 fader `-INF, -74.00 … 0.00 (idx 103) … 6.00`
  * 0x26090 line level `-INF, -96.00, -90.00, -87.50 … 0.00 (idx 127)`
  * 0x234e8 pan `L16 … C … R16`
  * 0x262a0 `-INF, -84.2, -72.1 …`, which is `40·log10(v/127)` (guitar amp
    output; 64 → −11.9 dB as noted for the UR44C)
  * 0x26808 the patch option lists, the `A:ADAT B:ADAT …` modes, `44.1/48/88.2/96`,
    and the `ALL OFF, 1/2, 3/4, 1/2+3/4, …` knob bitmask labels
  * attack (0x236b4), release (0x23dd8), frequency, Q and REV-X frequency
    lists (indices matched to the UR44C notes)
* `dspmixfx_ur824.exe` contains the GUI labels: `Mix 1 L/R … Mix 4 L/R`,
  `DAW Out 1/2 … 15/16`, `ADAT A In 1/2 … 7/8`, `S/PDIF A In L/R`,
  `ADAT B In …`, `S/PDIF B In L/R`, `Analog In 1/2 … 7/8`, and the slot names
  `slotUpdateOutputRoutingLine12`, `…DigitalA12`, `slotHeadPhone1Changed`, ….
  The binaries only contain the SysEx header templates (`F0 43 10 3E 14`, …).
  Message bodies are built in code.

## 7. The manual

`pdftotext` handles the Operation Manual (2014) well, except for the block
diagram pages. Those use a font whose code points sit at a fixed offset:
character `c` is stored as `U+3A57 + c` ("㪤㪠㪯" = "MIX"). After subtracting
0x3A57, the block diagram yields:

* "8 Analog In/Out, 16 Digital In/Out, 26 DAW In/24 DAW Out, 8+2 BUS"
  (44.1/48 kHz)
* FROM DAW 1..10 into the mixer, FROM DAW 11/12..25/26 → DIRECT OUT
  9/10..23/24
* OUTPUT SELECT from MIX OUT 1..4 L/R and DIRECT OUT to the line and optical
  outputs, and PHONES 1/2 from MIX OUT 1..4
* the same diagrams for 88.2/96 kHz ("8 Digital, 18 DAW In/16 DAW Out") and
  176.4/192 kHz ("4 Digital, 12/12")

The dspMixFx chapter confirmed:

* 4 mixes
* per-channel link, HPF, phase, effect position (MON.FX / INS.FX), REV-X
  send, pan, mute and solo
* the DAW and master areas
* PHONES 1/2 = one of MIX 1..4
* the setup window (HPF frequency, DIGITAL MODE, LINE OUT / OPTICAL OUT
  selection, OUTPUT LEVEL knob assignment, master level, LOOPBACK, which
  returns Mix 1 to the computer)

## 8. Cross-validation of the bulk dump

With the directory format `80 01 <count>` plus entries `<id> <type> <size>
[<elements>]`, followed by the `D_All` header and the values, the
dump decodes completely. All 1533 values that were also read one by one
match. The checksum rule was found by brute force:
`(−sum(address … last data byte)) & 0x7F`. The byte count covers the same
range.

## 8a. Read-only scan of request messages

To look for more blocks and commands without risk, only *request* messages
(`F0 43 3n …` and `F0 43 2n …`) were sent, plus the known keepalive. No change
or bulk message was sent. An `F_All` dump was saved before and after the scan,
and both were byte-identical, so the scan changed nothing on the device.

| scanned | answers |
|---------|---------|
| `30 … 00 xx 02` (x = 00..7F) | only `00 70 02` (firmware) |
| `30 … f xx` for f = 01, 03..07 (x = 00..7F) | none (`00 xx` and `02 xx` were scanned earlier: only `02 02` = meters) |
| dump request `20 … 01 01 00 00 00 00 xx` | `01` `F_CurrentScene`, `02` `F_MorphingTable`, `03` `F_All` |
| dump request `20 … 01 xx 00 00 00 00 03` (x ≠ 01) | none |
| parameter request `30 … 01 xx 00 00 00 00 00 00` (x ≠ 01) | none |

The dumps answer only after ~0.5–0.65 s. A first pass with an 80 ms window
per request therefore attributed the answers to `01`/`02` to a later request;
single requests with a 2 s window settled it. The decoded blocks are described
in PROTOCOL.md section 9.1.

Single requests for all 1088 parameter/channel pairs, three times while the
20 Hz meter stream ran, lost no reply at 2 ms pacing. The only values that
never answered were the inserted effects (`ChFxInsPostPatch` 6 = 2 and 1 on
channels 0/1). A raw capture showed no reply in any format, while channel 2
(value 0) answered. This generalises the earlier observation for 219.

## 8b. Audio channel layout and gain-reduction meters

* `/proc/asound/card1/stream0` lists four capture alternate settings at 44.1/48 kHz
  with 24, 18, 18 and 12 channels (16/14/14/12 at 88.2/96 kHz, 12 at 176.4/192 kHz),
  while playback always has 26 (18, 12). With the optical format S/PDIF+S/PDIF,
  PipeWire opened capture with 12 channels: 8 analog + 2 + 2.
* `pw-record` of all 12 capture channels while reading the meters: channel 0 carried
  the Analog 1 signal (RMS −28.5 dBFS, peak −13.4; meter peak −10.4), channel 2 the
  noise of Analog 3 (−70.8 dBFS; meter −64), channels 8–11 were digital silence.
* The named PipeWire devices (`src/pipewire.rs`) were tested in a separate, temporary
  `pipewire -c` client process without touching the user's configuration: all 19
  devices appeared, and "UR824 Analog 1/2" and "UR824 Analog 3/4" delivered exactly the
  levels of the raw channels 0–3 (−101.6/−106.1/−87.3/−92.1 dBFS).
* Gain reduction: with Channel Strip 2 as MON.FX on Analog 1, meter slots 66/67 left
  `0x9FFF` whenever the input was loud (values 8031…8188, lower when louder) – see
  PROTOCOL.md §8.2.

## 9. Open questions / TODO

* Channel strip and guitar amp: confirm the value laws on the device (ratio,
  threshold/make-up offsets, morph position, REV-X time/HPF/LPF tables).
* `ChFxInsPrePatch`/`ChFxInsPostPatch` = INS.FX/MON.FX is verified with the
  meters (PROTOCOL.md section 6a). Still open: whether `ChGtrFxIns*` work the
  same way, and how dspMixFx enforces the "8 mono / 4 stereo" strip limits.
* `ChFaderLinkOnf`: does the DSP itself keep linked channels in sync, or must
  the host write both channels? `SysSoloOnf`: who sets it?
* The scale of the gain-reduction slots 64..79 and the meaning of 80..103 (82..85
  were active with a Channel Strip in use), and a command to stop the meter stream.
* The mapping of "DAW OUT 9/10 … 15/16" to physical playback channels.
* Channel layouts at 88.2/96/176.4/192 kHz and in S/PDIF modes.
* Scene store/recall commands (the current scene can be read as the
  `F_CurrentScene` dump), bulk-dump write, and the header fields `27 74`
  (the same in all three blocks).
* USB capture of real dspMixFx traffic, for example a Windows VM plus
  `usbmon` and the urcontrol Wireshark dissector, would settle most of the
  points above.

## 10. Tools used

`lsusb`, `amixer`, `amidi`, Python 3 (rawmidi via `os.open`), `pw-record` /
`pw-cat` (PipeWire), `numpy`, `pdftotext`, `innoextract`, `cabextract`,
`strings`, and small PE parsing scripts. These are now
[`tools/extract_param_table.py`](../tools/extract_param_table.py) and
[`tools/ur824_probe.py`](../tools/ur824_probe.py).
