# Steinberg UR824 DSP control protocol

This document describes how a host controls the DSP mixer of the Steinberg
UR824 USB audio interface, the "dspMixFx" functionality. The mixer is the
zero-latency monitor mixer with 4 mixes, REV-X, Channel Strip and Guitar Amp
Classics. The protocol was reverse-engineered on Linux with the unit described
below. [REVERSE_ENGINEERING.md](REVERSE_ENGINEERING.md) explains how each fact
was established. [PARAMETERS.md](PARAMETERS.md) lists all 221 parameters.

Certainty markers used in this document:

| marker | meaning |
|--------|---------|
| **verified** | effect observed or measured on the device |
| *consistent* | values read back from the device match the interpretation |
| *DLL* | taken from the Windows software (`memapi_ur824.dll`, `dspmixfx_ur824.exe`) only |
| *inferred* | reasoned from indirect evidence; treat as a hypothesis |

Test unit: USB id `0499:1505` (Yamaha Corp. / Steinberg UR824), `bcdDevice`
2.11, firmware BOOT V2.11, MAIN V2.11, DICE V1.50. The host ran Linux 7.0,
PipeWire 1.6, at 48 kHz.

---

## 1. Transport

The UR824 has **no physical MIDI jacks**. It does, however, expose one
vendor-specific USB-MIDI interface (interface 3, bulk EP 0x01 OUT / 0x82 IN,
class 0xFF but MIDI-streaming-style descriptors). That port carries all DSP
control traffic. With no Steinberg driver involved (class-compliant use on
Linux), `snd-usb-audio` binds the port and it shows up as:

* ALSA rawmidi `hw:<card>,0,0`, device node `/dev/snd/midiC<card>D0`, named
  "Steinberg UR824 MIDI 1"
* ALSA sequencer client "Steinberg UR824"

Find the card number in `/proc/asound/cards`, on the line that contains
`UR824`. Plain `open(O_RDWR)` on the rawmidi node is enough. No ioctls are
needed. Only one process can have the rawmidi input open at a time. Reading
through the sequencer also works, but SysEx then arrives in chunks.

**Open the node with `O_NONBLOCK`.** ALSA rawmidi devices are exclusive, and
a *blocking* `open()` of a busy port does not fail with `EBUSY` but sleeps in
`snd_rawmidi_open` until the other user closes it (observed: a GUI froze
because its own reader thread still held the port while it tried to
reconnect). With `O_NONBLOCK` a busy port fails immediately with `EBUSY`;
use `poll()` for reading and for back-pressure when writing.

The Steinberg Windows driver hides this port and only dspMixFx uses it. The
UR44C works the same way, see [askoriy/urcontrol](https://github.com/askoriy/urcontrol).

Audio runs on separate vendor-specific interfaces (1: playback, 2: capture),
which ALSA drives as normal USB audio:

| rate | playback ("FROM DAW") | capture ("TO DAW"), by optical format ADAT+ADAT / ADAT+S/PDIF / S/PDIF+ADAT / S/PDIF+S/PDIF |
|------|-----------------------|--------------------|
| 44.1 / 48 kHz | 26 ch | 24 / 18 / 18 / 12 ch |
| 88.2 / 96 kHz | 18 ch | 16 / 14 / 14 / 12 ch |
| 176.4 / 192 kHz | 12 ch | 12 ch |

All samples are S24_3LE. The capture channel counts are the USB alternate settings
(`/proc/asound/card*/stream0`). With `SysDigitalMode` = 3 (S/PDIF on both ports) PipeWire
opened the capture device with 12 channels, so the count follows the optical format: an
optical port carries 8 channels as ADAT and 2 as S/PDIF at 44.1/48 kHz.

**Capture channel order** (**verified** at 48 kHz in S/PDIF+S/PDIF mode): Analog 1–8
on channels 0–7 (a signal on Analog 1 and noise on Analog 3 appeared on channels 0 and 2
at the levels of the input meters), then OPTICAL A, then OPTICAL B (channels 8–11 were
silent with nothing connected). At 88.2/96 kHz an ADAT port presumably carries 4 channels
(S/MUX), which matches the counts above (*inferred*).

**Playback**: DAW 1/2 … 7/8 feed Mix 1–4 and DAW 9/10 the REV-X bus (**verified**, §6.2);
the remaining channels are direct outputs.

## 2. Message framing

Every DSP message is a Yamaha System Exclusive message:

```
F0 43 <type|dev> 3E 14 <payload ...> F7
```

| byte | value | meaning |
|------|-------|---------|
| 0 | `F0` | SysEx start |
| 1 | `43` | Yamaha manufacturer id |
| 2 | `1n` | parameter change, or reply to a request |
|   | `3n` | parameter request |
|   | `2n` | bulk dump request |
|   | `0n` | bulk dump |
|   |  | `n` = device number. Always 0 here. |
| 3 | `3E` | Yamaha "digital mixer" group id |
| 4 | `14` | model id. The UR824 answers to `14`, the same id as the UR44C (**verified**: a scan of `00..7F` with the firmware request got an answer only for `14`). |
| … | … | payload, all bytes `00..7F` |
| last | `F7` | SysEx end |

In bulk dumps the byte count goes between `3E` and `14` (see §9).

No messages are sent unsolicited, except meter frames once the meter stream
is enabled. A parameter change is **not** echoed back.

## 3. Firmware version

Request: `F0 43 30 3E 14 00 70 02 F7`

Reply: `F0 43 10 3E 14 00 70 02 00` followed by three 16-byte records and
`F7`. Each record is an 8-byte name and an 8-byte version string, both
NUL-padded.

```
F0 43 10 3E 14 00 70 02 00
   42 4F 4F 54 00 00 00 00  56 32 2E 31 31 20 00 00     "BOOT"  "V2.11 "
   4D 41 49 4E 00 00 00 00  56 32 2E 31 31 20 00 00     "MAIN"  "V2.11 "
   44 49 43 45 00 00 00 00  56 31 2E 35 30 20 00 00     "DICE"  "V1.50 "
F7
```

The device does **not** answer the universal identity request
`F0 7E 7F 06 01 F7`.

## 4. Host session (keepalive)

```
F0 43 10 3E 14 00 04 02 F7
```

dspMixFx sends this message periodically. It gets no reply. On the UR824 it
is **required before metering works** (**verified**):

* Without it, a meter request is either ignored, or answered with only a
  short ~2 s burst.
* After it, meter requests are answered reliably. Streaming then continued
  for minutes without further keepalives.

Parameter get/set does not need it. The exact session timeout is unknown.
Sending the keepalive about once per second while a client is connected is
safe and recommended.

The UR44C startup also has requests `F0 43 30 3E 14 00 03 F7` and
`F0 43 20 3E 14 01 01 00 00 00 00 03 F7`. The first one is not answered by
the UR824. The second one is the bulk dump request (§9).

## 5. Parameters

Each DSP control is addressed by a **parameter id** (0..220) and a
**channel** byte. The channel byte selects the mixer input, channel-strip
instance and so on. See [PARAMETERS.md](PARAMETERS.md) for the valid range of
each id.

### 5.1 Request (host → device)

```
F0 43 30 3E 14 01 01 00 <p1> <p0> 00 00 <ch> F7          (14 bytes)
```

### 5.2 Change (host → device) and reply (device → host)

```
F0 43 10 3E 14 01 01 00 <p1> <p0> 00 00 <ch> <v4> <v3> <v2> <v1> <v0> F7   (19 bytes)
```

| offset | field | encoding |
|-------:|-------|----------|
| 5..7 | address | `01 01 00` (mixer parameter block) |
| 8 | `p1` | parameter id bits 13..7 |
| 9 | `p0` | parameter id bits 6..0 |
| 10..11 | | `00 00` (purpose unknown, always 0) |
| 12 | `ch` | channel / instance, 0-based |
| 13..17 | `v4..v0` | 32-bit value, two's complement, split into 7-bit groups, MSB first: `v4` = bits 31..28, `v3` = 27..21, `v2` = 20..14, `v1` = 13..7, `v0` = 6..0 |

The reply to a request has exactly the same format as a change message.
Examples (**verified**):

```
request  param 16, ch 9      F0 43 30 3E 14 01 01 00 00 10 00 00 09 F7
reply    value 102           F0 43 10 3E 14 01 01 00 00 10 00 00 09 00 00 00 00 66 F7
set      param 21, ch 0, −16 F0 43 10 3E 14 01 01 00 00 15 00 00 00 0F 7F 7F 7F 70 F7
```

Notes:

* The UR44C request format `F0 43 30 3E 14 01 04 02 00 <p1> <p0> 00 00 <ch> F7`
  (from urcontrol) is **not answered** by the UR824. Use `01 01 00`.
* Requests for channel numbers beyond a parameter's range still get a reply,
  but the value is junk (for example 512, 4, 33636045). Never write such
  channels.
* Requests can be sent about every 1 ms. A full read of every parameter of
  every channel takes about 1–2 s. Under load, replies can be late or
  missing, so use a timeout of ≥ 0.3 s and retry.
* Writes take effect immediately. There is no acknowledgement. Read the
  value back if you need confirmation.
* Changes made this way are **not** kept over a power cycle. The device
  starts with the state that dspMixFx last saved to it (see section 9a).

### 5.3 Pacing and lost replies

The device answers every request, but under load it occasionally **drops
replies**. In one test, 14 of 838 requests sent at 1.2 ms intervals were lost while
the 20 Hz meter stream was running. They were a contiguous block, so this looks like
an output-queue overflow on the device. A host should therefore:

* pace requests (2 ms between requests works reliably), and
* keep track of what has been answered and re-request missing values.

Parameter changes are not acknowledged, so to verify a write, request the
parameter afterwards.

UR824 Mixer handles this in `src/scheduler.rs` (unit tested, no device needed):

* **Window**: at most 4 requests wait for their reply at a time, on top of the
  2 ms gap. A device that answers slowly is not flooded.
* **Matching and retry**: every reply is matched with its request. A request without
  a reply after 300 ms is sent again, up to 3 times in total. A request for a value
  that is already queued or on its way is not sent twice. (Without this, moving the
  morph control queued 19 read-backs per movement and the request queue grew
  faster than it drained.)
* **Stale replies**: the device answers in order, so the reply to a request that was
  sent before a change of the same parameter carries the old value. Such a reply
  is dropped and the value is read again. A morph change makes the open requests
  for that strip's compressor/EQ values stale in the same way.
* **Write verification**: 300 ms after the last change of a parameter (after a fader
  drag, not during it), the value is read back. If the device holds a different
  value, the change is sent once more. After that the device's value is shown,
  because the device may have rejected the value. Line output levels (73..76) are
  read back but never sent again, because they can follow the OUTPUT LEVEL knob.
  Compressor/EQ values that a later morph change recomputed are not sent again.
* **Stale input**: after opening the port, input that arrives before the first
  30 ms gap (at most 300 ms) is discarded, because it was queued for an earlier
  client.

**Inserted effects do not answer single requests** (**verified**). While an
insert parameter (5, 6, 218, 219) holds a non-zero value, the device does not
answer a request for it at all: no reply, not even in another format, also not
after retries. With value 0 the same parameters answer normally. Observed for
`ChGtrFxInsPostPatch` (219) = 1 on channel 0, and for `ChFxInsPostPatch` (6) = 2
and 1 on channels 0 and 1 (Channel Strips as MON.FX on Analog 1/2), while
channel 2 (value 0) answered. 5 and 218 are assumed to behave the same. The
bulk dump (section 9) reports these values correctly, so a host should read the
state from the bulk dump and use single requests only to complete it. A missing
reply for an insert parameter means "an effect is inserted here". UR824 Mixer
does not read back writes of a non-zero insert value.

Measured with the reworked host (`ur824ctl`, 2 ms pacing, window 4, 20 Hz meter
stream running): 3 × 1088 single requests, every reply arrived except the two
inserted effects, and 10 consecutive bulk dumps arrived complete and identical.

## 6. Mixer model

### 6.1 Mixer input channels (channel byte 0..27)

| ch | source | evidence |
|----|--------|----------|
| 0..7 | Analog (MIC/LINE) 1..8 | **verified** for ch 2: an analog input's noise showed on meter slot 4/5 |
| 8..15 | OPTICAL A 1..8 (ADAT) | *inferred* |
| 16..17 | S/PDIF A L/R (OPTICAL A in S/PDIF mode) | *consistent*: these two are paired (`ChPairOnf` = 1) and panned L16/R16, the factory stereo-pair setup |
| 18..25 | OPTICAL B 1..8 (ADAT) | *inferred* |
| 26..27 | S/PDIF B L/R | *consistent*, same as 16/17 |

Two adjacent channels (even + odd) can be linked to a stereo channel with
`ChPairOnf` (param 0).

### 6.2 Buses

* **Mix 1..4**: four stereo mix buses. Each input channel has per-mix
  on/solo/level/pan (params 7..24). Each mix has a master on/level/balance
  (params 44..55).
* **DAW return** per mix (params 25..40). Mix *n* is fed by playback pair
  **DAW Out (2n−1)/(2n)**. DAW 1/2 → Mix 1 is **verified** with the meters.
  With only DAW 1/2 playing, Mix 2's master stayed silent.
* **FX bus**: playback pair **DAW 9/10** feeds the REV-X send (params 41..43).
  A test tone on playback channels 9/10 showed up on DAW meter source 4
  ("DAW 9/10"). **verified**
* **REV-X**: one reverb. `PatchFxSend` (72) selects which mix bus feeds it
  (*inferred*). Each input has a send (15, 20). Each mix has a return on/level
  (117..124).
* **Channel Strip**: 8 instances (params 82..103, channel byte 0..7).
* **Guitar Amp Classics**: 1 instance (params 144..217).

Block diagram from the manual at 44.1/48 kHz: "8 Analog In/Out, 16 Digital
In/Out, 26 DAW In/24 DAW Out, 8+2 BUS". FROM DAW 11/12..25/26 are wired to
"DIRECT OUT 9/10..23/24". Which playback channels the routing options
"DAW OUT 9/10..15/16" refer to (9/10 or 11/12, …) is **unverified**.

### 6.3 Outputs

| output | param | options |
|--------|-------|---------|
| LINE OUT 1/2, 3/4, 5/6, 7/8 | 56..59 | line-out list (§7.4) |
| OPTICAL A OUT 1/2..7/8 | 60..63 | optical-out list (§7.4) |
| OPTICAL B OUT 1/2..7/8 | 64..67 | optical-out list (§7.4) |
| PHONES 1 / PHONES 2 | 68 / 69 | 0..3 = Mix 1..4 |
| LOOPBACK | 220 | 1 = Mix 1 is returned to the computer (manual) |

The OUTPUT LEVEL knob on the front panel controls the line pairs selected in
`SysOutputLevelKnob` (78). Every other pair uses `SysLineOutNLevel` (73..76).
The PHONES knobs are analog and not visible to the protocol.

## 6a. Effects

The DSP has eight **Sweet Spot Morphing Channel Strips** (compressor + 3-band
EQ, parameters 82..103 with channel byte = strip 0..7), one **Guitar Amp
Classics** instance (144..217) and the REV-X (104..124). Effects are not
available at 176.4/192 kHz.

**Insertion** is a property of the input channel (channel byte 0..27):

| param | meaning | value |
|---|---|---|
| 5 `ChFxInsPrePatch` | Channel Strip as **INS.FX** – before the split to the computer, so it affects the recorded *and* the monitored signal | 0 = none, n = Channel Strip n (1..8) |
| 6 `ChFxInsPostPatch` | Channel Strip as **MON.FX** – monitor path only | 0 = none, n = Channel Strip n |
| 218 `ChGtrFxInsPrePatch` | Guitar Amp as INS.FX | 0/1 |
| 219 `ChGtrFxInsPostPatch` | Guitar Amp as MON.FX | 0/1 |

Verified with the meters: with Channel Strip 1 (total gain +18 dB) inserted on
an input via param 6, only the mix master rose (≈ +20 dB) and the input
(recording) meter did not change. Via param 5 both rose. Writing 218/219 changes
the mix level in the same way. That they map to INS/MON is inferred from the names.

dspMixFx allows up to eight mono uses of the Channel Strips, or stereo channels
that take a pair (8 mono / 0 stereo, 6/1, 4/2, 2/3, 0/4). For a stereo (linked)
channel the UR824 Mixer app uses strips 1/2, 3/4, 5/6 or 7/8 and sets
`FxStereoLinkOnf` (82) on both. The exact pairing dspMixFx uses was not observed.
The Guitar Amp can be used on one mono channel at a time.

**Sweet Spot Morphing.** Every strip has a morph library of 9 points
(parameters 127..143, channel byte = strip·9 + point) that holds compressor and
EQ settings. Changing `FxMorphValue` (94, 0..120) makes the **device itself**
recompute the current values 85..102. Verified: morph 60 set exactly the values
of library point 4, so point k sits at 15·k. A host must read 84..103 back after
moving the morph control. Loading a different set of "Sweet Spot Data" means
rewriting the library and the name/id strings (125/126). That is not
implemented yet.

**Value laws** (display tables from `memapi_ur824.dll`):

* attack 57..283 → 0.092..80.0 ms, release 24..300 → 9.3..999 ms (tables)
* ratio 0..120 → 1.00 … ∞ (table), knee 0..2 = Soft/Medium/Hard
* drive 0..200 → 0.00..10.00
* frequency index 0..124 → 16 Hz … 20 kHz (≈ 16·2^(i/12); EQ low 4..72,
  mid 4..124, high 60..124, side chain 4..124)
* Q 0..60 → 0.50..16.0, gains 0..360 → −18.0..+18.0 dB (0.1 dB)
* guitar amp knobs 0..100 → 0.0..10.0, output 0..127 → 40·log10(v/127) dB

## 7. Value encodings

### 7.1 Levels (faders, sends, returns, masters): 0..127

| raw | dB |
|-----|----|
| 0 | −∞ |
| 1..13 | −74 + 2·(v−1) → −74 … −50 |
| 14..43 | −49 + (v−14) → −49 … −20 |
| 44..63 | −19.5 + 0.5·(v−44) → −19.5 … −10 |
| 64..127 | −9.75 + 0.25·(v−64) → −9.75 … +6.00 |

103 = 0.00 dB (the default), 127 = +6.00 dB. This is the dspMixFx display
table (*DLL*).

### 7.2 Line output master level (73..76): 0..127

0 = −∞, 1 = −96, 2 = −90, 3..12 = −87.5 … −65 (2.5 dB steps), 13..47 = −64 … −30
(1 dB), 48..87 = −29.5 … −10 (0.5 dB), 88..127 = −9.75 … 0.00 (0.25 dB).
127 = 0 dB (*DLL*).

**Live knob position.** For line outputs that follow the OUTPUT LEVEL knob
(bitmask 78), the device updates 73..76 with the knob position as the knob is
turned (same 0..127 law; observed range 0..111 while turning). The values change
only on request (no unsolicited messages), so a host has to poll them; UR824 Mixer
asks about 7 times per second. Writing a level to a knob-controlled output is
pointless, and restoring a saved one could make the output louder than the knob
says, so UR824 Mixer does neither.

### 7.3 Pan / balance

Signed, −16..+16 = L16 … C … R16. In the value field it is two's complement:
−16 = `0F 7F 7F 7F 70`.

### 7.4 Option lists

| param | value → meaning |
|-------|-----------------|
| LINE OUT source (56..59), 0..19 | 0..3 MIX 1..4 L/R · 4..11 DAW OUT 1/2, 3/4 … 15/16 · 12..19 DIRECT OUT 1/2 … 15/16. dspMixFx shows 12..15 as "ADAT A In 1/2 … 7/8" and 16..19 as "ADAT B In 1/2 … 7/8", or "S/PDIF A/B In L/R" when that port is in S/PDIF mode (*DLL*, the GUI mapping is *inferred*). DLL defaults: LINE 1/2 = 0, 3/4 = 1, 5/6 = 2, 7/8 = 3. |
| OPTICAL OUT source (60..67), 0..15 | 0..3 MIX 1..4 L/R · 4..11 DAW OUT 1/2 … 15/16 · 12..15 DIRECT OUT 1/2 … 7/8, shown by dspMixFx as "Analog In 1/2 … 7/8" (*inferred*). DLL defaults: A 1/2 = 4 … B 7/8 = 11. |
| PHONES 1/2 (68, 69) | 0..3 = MIX 1..4 |
| DAW meter (70) | 0..4 = DAW 1/2, 3/4, 5/6, 7/8, 9/10 (**verified**) |
| master meter (71) | 0..3 = MIXBUS 1..4 (**verified**) |
| REV-X send source (72) | 0..3 = MIXBUS 1..4 |
| digital mode (77) | 0 A:ADAT B:ADAT · 1 A:ADAT B:S/PDIF · 2 A:S/PDIF B:ADAT · 3 A:S/PDIF B:S/PDIF |
| OUTPUT LEVEL knob (78) | bit mask: bit 0 = LINE 1/2, bit 1 = 3/4, bit 2 = 5/6, bit 3 = 7/8. 15 = all (default) |
| sample rate (79) | 0 = 44.1, 1 = 48, 2 = 88.2, 3 = 96, 4 = 176.4, 5 = 192 kHz. Read as 1 at 48 kHz. Labels 4/5 are *inferred*. The value follows the rate set by the audio driver. |
| HPF frequency (4) | 0..4 = 40, 60, 80, 100, 120 Hz (*DLL* string order; default 2 = 80 Hz) |
| REV-X type (105) | 0 Hall · 1 Room · 2 Plate |
| Guitar amp model (145) | 0 Clean · 1 Crunch · 2 Lead · 3 Drive |
| `…Onf` flags | 1 = on. For mute-type flags (`ChSendMixBusNOnf`, `DawSendMixBusNOnf`, `MasterMixBusNOnf`), 1 = **not muted**. |

Channel strip and guitar amp laws (attack/release/frequency/Q tables, gain in
0.1 dB steps) are listed in [PARAMETERS.md](PARAMETERS.md#value-laws).

## 8. Metering

### 8.1 Request

```
F0 43 30 3E 14 02 02 [rate] F7
```

| form | observed frame rate (with an active host session) |
|------|-----------------------------------------------------|
| `F0 43 30 3E 14 02 02 F7` (no rate byte) | 5 Hz (every 200 ms) |
| rate `00`..`08` | 20 Hz (every 50 ms) |
| rate `7F` | 10 Hz (every 100 ms) |

Once enabled, frames keep coming. No stop command is known. Re-sending the
plain form brings the stream back to 5 Hz. A client should send
`keepalive + meter request` about once per second, and the plain request when
it quits.

If nobody reads the rawmidi port, frames seem to queue up somewhere. The next
`open()` then delivers a burst of stale frames, so clients should drain and
drop old frames.

### 8.2 Frame

```
F0 43 10 3E 14 02 02 <312 bytes> F7          (320 bytes)
```

The 312 data bytes are **104 slots of 3 bytes**:
`value = b0<<14 | b1<<7 | b2` (21 bit).

| slots | content |
|-------|---------|
| 2·ch, 2·ch+1 (0..55) | input channel `ch` (0..27): current level, peak hold. These are input meters, independent of the selected mix. |
| 56, 57 / 58, 59 | DAW return L (current, peak) / R (current, peak). Source chosen with param 70. **verified** |
| 60, 61 / 62, 63 | master L / R of the mix chosen with param 71. **verified** |
| 64..79 | **Channel Strip gain reduction**, two slots per strip: strip *i* (0..7) = slots 64+2*i*, 65+2*i*. **Verified**: with Channel Strip 2 inserted (MON.FX) on Analog 1 and a signal of −20…−11 dBFS, slots 66/67 showed 8031…8188 while the compressor worked and `0x9FFF` in quieter moments; Channel Strip 1 on a silent input stayed at `0x9FFF`. `0x9FFF` = bit 15 (no reduction) + 8191. Lower values mean more reduction; the scale (perhaps 102.4 units per dB below 8191, like the level meters) is *not verified*. |
| 80..103 | 0 on the test unit, except 82..85 in the test above: 82/83 followed the Analog 1 level about 3–5 dB higher (perhaps the output of Channel Strip 2, which had make-up gain; *inferred*), 84/85 followed it about 34 dB lower (unknown). |

### 8.3 Scale (verified)

A 1 kHz sine was played into DAW 9/10 at −3, −6, −12, −20, −30, −40, −50 and
−60 dBFS. The readings were exactly linear:

```
dBFS = (value − 7804) / 102.4          value 0 = no signal
```

The peak-hold slots fall back slowly (about 1500 units in 0.4 s were seen on
the master meters).

## 9. Bulk dump

### 9.1 Request

```
F0 43 20 3E 14 01 01 00 00 00 00 03 F7
```

The last address byte selects the block (**verified** by a read-only scan of
`00..7F`; only these three answer):

| byte | block | size | content |
|-----:|-------|-----:|---------|
| `01` | `F_CurrentScene` / `D_CurrentScene` | 6640 B | the mixer and effect settings: input channels (0..24, 218, 219), DAW returns (25..40), morph library (125..143), Channel Strips, REV-X, Guitar Amp, masters (44..55) and `PatchFxSend` (72). Not included: routing and setup (56..71, 220), system (73..80), head amp (81). |
| `02` | `F_MorphingTable` / `D_MorphingTable` | 4544 B | the Sweet Spot morph library only (125..143) |
| `03` | `F_All` / `D_All` | 6800 B | current scene plus setup (everything except 41..43) |

All three use the same format (sections 9.2/9.3, header bytes 26..27 `27 74`
in every block), and their values were identical to `F_All` in the test. The
scene block shows what the device treats as a *scene*: everything except the
routing/system setup, which matches the dspMixFx scene function.

The device answers late: the first byte of `F_All` arrives after about 630 ms,
the last after 830–890 ms (`F_MorphingTable`: ~480 / ~600 ms), the same with the
meter stream at 5 or 20 Hz (**measured**, 5 requests each). A host must
wait well over a second before it declares a dump lost.

### 9.2 Dump message (6800 bytes on the test unit)

```
F0 43 00 3E <c1> <c0> 14 01 01 00 00 00 00 03 <packed data …> <cs> F7
```

* `c1 c0`: byte count, 2 × 7 bit. It counts the bytes from the address
  `01 01 00 00 00 00 03` through the last data byte (6791).
* `cs`: `(−sum(those bytes)) & 0x7F`. **verified**
* **Packing**: groups of 7 data bytes followed by 1 byte that holds their
  top bits (bit 6 = first byte of the group). This gives 5936 bytes after
  unpacking.

### 9.3 Unpacked layout (verified: decoded values match 1533 single-parameter reads)

| offset | size | content |
|-------:|-----:|---------|
| 0 | 16 | block name `"F_All"`, NUL padded |
| 16 | 12 | header. Byte 17 = 1, bytes 26..27 = `27 74` (unknown) |
| 28 | 4 | directory length, u32 big endian (920) |
| 32 | n | **directory** |
| 32+n | 32 | data header: name `"D_All"`, u32 BE data length at +28 (4949) |
| 64+n | … | **values** |

The directory is a list of sections:

```
80 01 <count:u16 BE>                       section header; count = channels per parameter
<id:u16 BE> <type:u8> <size:u8> [<elements:u16 BE> if type & 0x40]   one entry per parameter
```

* `type`: `00` = signed, `01` = unsigned, `40` = array/string. This matches
  the DLL flags (`0x001`, `0x101`, `0x8…`).
* `size`: bytes per element (1 or 2).

| section | count | parameters |
|---------|------:|------------|
| input channels | 28 | 0..6, 218, 219, 7..24 |
| DAW returns | 1 | 25..40 |
| morph system | 8 | 125 (4-byte id string), 126 (256-byte name string) |
| morph library | 72 | 127..143 |
| channel strip | 8 | 82, 94, 83..93, 95..103 |
| REV-X | 1 | 104..124 |
| guitar amp | 1 | 144..217 |
| masters | 1 | 44..55 |
| patch | 1 | 56..71, 220, 72 |
| system | 1 | 73..80 |
| head amp | 4 | 81 |

Values follow in directory order. For each entry, all `count` channels come
one after another, each `size × elements` bytes, big endian. Params 41..43
(FX bus) are not in the dump.

Writing a bulk dump back (`F0 43 00 3E …`) has **not** been tried.

### 9.4 Reading the state with the bulk dump

UR824 Mixer reads the complete state on connect with one bulk dump plus single
requests for 41..43. This takes about 0.9 s (mostly the device's reaction
time, see 9.1), compared with about 2.2 s for the 1088 values read with paced
single requests – and the single requests miss inserted effects (section 5.3).

* The 6.8 kB dump arrives in one burst. **Parts of it can be lost** (observed:
  3705 or 4027 of 6791 bytes), especially while the 20 Hz meter stream runs.
  Raising the ALSA raw MIDI input buffer to 64 kB
  (`SNDRV_RAWMIDI_IOCTL_PARAMS`) did not prevent this, so the loss seems to happen on the
  device side. Always check the byte count and the checksum, and request the dump
  again if they do not match (the second attempt succeeded in every test).
* Give the dump a quiet line. UR824 Mixer waits until every open request has
  been answered (or timed out), slows the meter stream down (`02 02` without a
  rate byte), waits 60 ms for the frames already on their way, and then sends
  the dump request. Until the dump has arrived it sends no requests and keeps
  the meter stream slow. Parameter changes still go out, because they produce
  no reply traffic.
* A dump can also be lost completely (no `F7`, so no message at all). UR824 Mixer
  reports a dump that has not arrived after 2.5 s as an error, then requests it
  again (three attempts in all) before it reads the parameters one by one.

## 9a. Settings retention

The manual (p. 28) says that dspMixFx can *save* the DSP mixer and effect
settings *to the device*, and that only saved settings survive switching the
device off. Without that save, the UR824 comes back with the last saved state
after a power cycle. Observed: settings made over this protocol were gone and
older settings, including a Guitar Amp insert, were back. The save command is not
known. It could be a bulk dump write (section 9) or a dedicated message, and
finding it needs a USB capture of dspMixFx. Writes to the device's flash memory
were deliberately not tried blind.

UR824 Mixer therefore keeps the state on the host (`~/.config/ur824-mixer/state.json`,
format in `src/settings.rs`) and writes the differences back when the device
connects. The order of those writes matters (`settings::diff`):

1. `SysDigitalMode` (77) and `ChPair` (0): they change the channel layout.
2. Insert removals (5, 6, 218, 219 with value 0) before insert assignments:
   a Channel Strip and the Guitar Amp each have one user.
3. `SysOutputLevelKnob` (78) before the line levels 73–76. A level is never
   written to an output that follows the OUTPUT LEVEL knob (if no mask is
   known, none is written), because that could make the output suddenly louder.
4. `MorphFxStripMorph` before the compressor/EQ values of the same strip,
   which are written again after a morph change (the DSP recomputes them).
5. Everything else in id order.

A settings file that cannot be read is never overwritten: a damaged file is
kept as `state.json.bad`. Without a saved file, the device's current state is saved
when it has been read completely. With automatic restore switched off, the file is kept
until the user restores it or changes something in the app.

## 10. Example session

```
→ F0 43 10 3E 14 00 04 02 F7                         keepalive (open host session)
→ F0 43 30 3E 14 00 70 02 F7                         firmware?
← F0 43 10 3E 14 00 70 02 00 42 4F 4F 54 … F7
→ F0 43 30 3E 14 01 01 00 00 30 00 00 00 F7          Mix 1 master level? (param 48)
← F0 43 10 3E 14 01 01 00 00 30 00 00 00 00 00 00 00 67 F7     = 103 (0 dB)
→ F0 43 10 3E 14 01 01 00 00 44 00 00 00 00 00 00 00 01 F7     PHONES 1 = Mix 2 (param 68 = 1)
→ F0 43 30 3E 14 02 02 00 F7                         20 Hz meters
← F0 43 10 3E 14 02 02 … F7                          every 50 ms
```

## 11. Unknown / open points

* How dspMixFx pairs Channel Strips for stereo channels (the INS.FX/MON.FX
  meaning of 5/6 is verified, see section 6a). Also unknown: `ChFaderLinkOnf`,
  `SysSoloOnf`, and how dspMixFx keeps the halves of a stereo pair in sync (it
  may write both channels itself).
* Index meaning of `HaP48VOnf` (81, 4 entries). This is the phantom-power
  state. The switches are physical, so treat it as read-only.
* The routing-label mapping for DAW OUT 9/10..15/16 and for S/PDIF mode.
* The scale of the gain-reduction slots 64..79 (§8.2), the meaning of slots 80..103, and a meter "stop" command.
* Channel layout and option lists at 88.2/96 kHz and 176.4/192 kHz.
* Scene store/recall commands (the current scene can be read, section 9.1),
  bulk-dump write, and the meaning of the header fields (`27 74`).

## 12. Safety notes

* Every change message takes effect on the audio **immediately**. There is no
  undo and no confirmation. Read a value before you change it, and restore it
  afterwards.
* Raising levels, unmuting, or changing output routing can produce loud
  signals on speakers and headphones. Lower monitor levels before you
  experiment.
* Only write parameter ids 0..220, and only channel numbers inside the scope
  listed in PARAMETERS.md.
* Do not send bulk dumps (`F0 43 00 3E …`) to the device unless you have a
  verified backup and know what you are doing.
* Keep the host session alive (keepalive about every 1 s) while metering.
