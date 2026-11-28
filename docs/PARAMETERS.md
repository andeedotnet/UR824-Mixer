# UR824 DSP parameter reference

All 221 DSP parameters of the Steinberg UR824 (firmware MAIN V2.11), as
addressed by the parameter messages described in [PROTOCOL.md](PROTOCOL.md).

* **id / name / min / max / default / group** come from the parameter table in
  `memapi_ur824.dll` (TOOLS for UR824 V2.2.0), extracted with
  [`tools/extract_param_table.py`](../tools/extract_param_table.py). The ids
  are exactly the ids used on the wire.
* **scope** is the valid range of the channel byte:
  * `input ch ×28`: mixer input channels 0..27 (see PROTOCOL.md §6.1)
  * `ch-strip ×8`: channel strip instances 0..7 ("CHSTRIP 1..8")
  * `morph lib ×72`: Sweet Spot morph library, 8 strips × 9 morph points
  * `global`: channel byte 0
  * `×4`: channel bytes 0..3

  Requests for channels outside this range get answers with meaningless
  values. Do **not** write them.
* The **default** column is the DLL table's "default" field. It is not always
  the factory default. Some entries hold the minimum.
* **status** says how far the meaning has been confirmed:
  * **verified**: the effect was measured with the device meters.
  * *write + read-back tested*: the value was written and read back.
  * *read-back consistent*: the read values fit the meaning.
  * *seen in bulk dump*: the value only appeared in the bulk dump.
  * *DLL only*: the name and range come from the Windows DLL only.
* **snapshot** shows the values decoded from a bulk dump of the test unit at
  48 kHz. It was cross-checked against 1533 single-parameter reads, with no
  mismatch. It reflects one user's settings, not the factory state.
* `Onf` in a name means "on flag": 1 = on/active. For mute-type controls,
  1 = **unmuted**.
* Parameters 41..43 are not part of the bulk dump. They can only be read
  individually.

DLL groups: 0 = global/mixer, 1 = input channel, 2 = channel strip,
3 = guitar amp, 4 = head amp, 5 = morph library, 6 = morph system.
The DLL also has a `mask` column with update-category bits (0x1, 0x2, 0x100,
0x200, 0x400, 0x800, 0x1000, 0x2000, 0x4000, 0x10000, 0x20000, 0x40000) that
group related parameters. The full values are in
[`tools/param_table.json`](../tools/param_table.json).

| id | name | scope | min | max | def | meaning / unit | status | snapshot |
|---:|------|-------|----:|----:|----:|----------------|--------|----------|
| 0 | `ChPairOnf` | input ch ×28 | 0 | 1 | 0 | stereo pair (channel link) of an odd/even channel pair | read-back consistent | `0 0 0 0 0 0 0 0 0 …` |
| 1 | `ChFaderLinkOnf` | input ch ×28 | 0 | 1 | 1 | fader link for paired channels | DLL only | all `1` |
| 2 | `ChPhaseOnf` | input ch ×28 | 0 | 1 | 0 | phase invert (Normal/Reverse) | DLL only | all `0` |
| 3 | `ChHpfOnf` | input ch ×28 | 0 | 1 | 0 | high-pass filter on | DLL only | all `0` |
| 4 | `ChHpfFreq` | input ch ×28 | 0 | 4 | 2 | HPF cutoff 0..4 = 40/60/80/100/120 Hz (order inferred) | DLL only | `0 0 0 0 0 0 0 0 0 …` |
| 5 | `ChFxInsPrePatch` | input ch ×28 | 0 | 8 | 0 | Channel Strip n (1..8) inserted as **INS.FX** (affects recorded and monitored signal); 0 = none | **verified on device** (meters: recorded and monitored level change) | all `0` |
| 6 | `ChFxInsPostPatch` | input ch ×28 | 0 | 8 | 0 | Channel Strip n (1..8) inserted as **MON.FX** (monitor only); 0 = none. Does not answer single requests while non-zero; read it from the bulk dump | **verified on device** (meters: only the mix changes) | all `0` |
| 7 | `ChSendMixBus1SoloOnf` | input ch ×28 | 0 | 1 | 0 | solo in Mix 1; 1 = solo | DLL only | all `0` |
| 8 | `ChSendMixBus2SoloOnf` | input ch ×28 | 0 | 1 | 0 | solo in Mix 2; 1 = solo | DLL only | all `0` |
| 9 | `ChSendMixBus3SoloOnf` | input ch ×28 | 0 | 1 | 0 | solo in Mix 3; 1 = solo | DLL only | all `0` |
| 10 | `ChSendMixBus4SoloOnf` | input ch ×28 | 0 | 1 | 0 | solo in Mix 4; 1 = solo | DLL only | all `0` |
| 11 | `ChSendMixBus1Onf` | input ch ×28 | 0 | 1 | 1 | channel on in Mix 1; 1 = on, 0 = off/muted | read-back consistent | `0 0 0 0 0 0 0 0 1 …` |
| 12 | `ChSendMixBus2Onf` | input ch ×28 | 0 | 1 | 1 | channel on in Mix 2; 1 = on, 0 = off/muted | read-back consistent | `0 0 0 0 0 0 0 0 1 …` |
| 13 | `ChSendMixBus3Onf` | input ch ×28 | 0 | 1 | 1 | channel on in Mix 3; 1 = on, 0 = off/muted | read-back consistent | all `1` |
| 14 | `ChSendMixBus4Onf` | input ch ×28 | 0 | 1 | 1 | channel on in Mix 4; 1 = on, 0 = off/muted | read-back consistent | all `1` |
| 15 | `ChSendFxBusOnf` | input ch ×28 | 0 | 1 | 1 | REV-X send on | DLL only | all `1` |
| 16 | `ChSendMixBus1Level` | input ch ×28 | 0 | 127 | 103 | channel level in Mix 1; fader law (0 = −∞, 103 = 0 dB, 127 = +6 dB) | write + read-back tested | `103 103 103 103 103 103 103 103 103 …` |
| 17 | `ChSendMixBus2Level` | input ch ×28 | 0 | 127 | 103 | channel level in Mix 2; fader law (0 = −∞, 103 = 0 dB, 127 = +6 dB) | write + read-back tested | all `103` |
| 18 | `ChSendMixBus3Level` | input ch ×28 | 0 | 127 | 103 | channel level in Mix 3; fader law (0 = −∞, 103 = 0 dB, 127 = +6 dB) | write + read-back tested | all `103` |
| 19 | `ChSendMixBus4Level` | input ch ×28 | 0 | 127 | 103 | channel level in Mix 4; fader law (0 = −∞, 103 = 0 dB, 127 = +6 dB) | write + read-back tested | all `103` |
| 20 | `ChSendFxBusLevel` | input ch ×28 | 0 | 127 | 0 | REV-X send level; fader law (0 = −∞, 103 = 0 dB, 127 = +6 dB) | DLL only | all `0` |
| 21 | `ChSendMixBus1Pan` | input ch ×28 | -16 | 16 | 0 | channel pan in Mix 1; −16..+16 = L16..C..R16 | read-back consistent | `0 0 0 0 0 0 0 0 0 …` |
| 22 | `ChSendMixBus2Pan` | input ch ×28 | -16 | 16 | 0 | channel pan in Mix 2; −16..+16 = L16..C..R16 | read-back consistent | `0 0 0 0 0 0 0 0 0 …` |
| 23 | `ChSendMixBus3Pan` | input ch ×28 | -16 | 16 | 0 | channel pan in Mix 3; −16..+16 = L16..C..R16 | read-back consistent | `0 0 0 0 0 0 0 0 0 …` |
| 24 | `ChSendMixBus4Pan` | input ch ×28 | -16 | 16 | 0 | channel pan in Mix 4; −16..+16 = L16..C..R16 | read-back consistent | `0 0 0 0 0 0 0 0 0 …` |
| 25 | `DawSendMixBus1SoloOnf` | global | 0 | 1 | 0 | DAW return solo in Mix 1 | DLL only | `0` |
| 26 | `DawSendMixBus2SoloOnf` | global | 0 | 1 | 0 | DAW return solo in Mix 2 | DLL only | `0` |
| 27 | `DawSendMixBus3SoloOnf` | global | 0 | 1 | 0 | DAW return solo in Mix 3 | DLL only | `0` |
| 28 | `DawSendMixBus4SoloOnf` | global | 0 | 1 | 0 | DAW return solo in Mix 4 | DLL only | `0` |
| 29 | `DawSendMixBus1Onf` | global | 0 | 1 | 1 | DAW return on in Mix 1; 1 = on, 0 = off/muted | **verified** (effect measured with the meters) | `1` |
| 30 | `DawSendMixBus2Onf` | global | 0 | 1 | 1 | DAW return on in Mix 2; 1 = on, 0 = off/muted | read-back consistent | `1` |
| 31 | `DawSendMixBus3Onf` | global | 0 | 1 | 1 | DAW return on in Mix 3; 1 = on, 0 = off/muted | read-back consistent | `1` |
| 32 | `DawSendMixBus4Onf` | global | 0 | 1 | 1 | DAW return on in Mix 4; 1 = on, 0 = off/muted | read-back consistent | `1` |
| 33 | `DawSendMixBus1Level` | global | 0 | 127 | 103 | DAW return level in Mix 1; fader law (0 = −∞, 103 = 0 dB, 127 = +6 dB) | **verified** (effect measured with the meters) | `103` |
| 34 | `DawSendMixBus2Level` | global | 0 | 127 | 103 | DAW return level in Mix 2; fader law (0 = −∞, 103 = 0 dB, 127 = +6 dB) | read-back consistent | `103` |
| 35 | `DawSendMixBus3Level` | global | 0 | 127 | 103 | DAW return level in Mix 3; fader law (0 = −∞, 103 = 0 dB, 127 = +6 dB) | read-back consistent | `103` |
| 36 | `DawSendMixBus4Level` | global | 0 | 127 | 103 | DAW return level in Mix 4; fader law (0 = −∞, 103 = 0 dB, 127 = +6 dB) | read-back consistent | `103` |
| 37 | `DawSendMixBus1Bal` | global | -16 | 16 | 0 | DAW return balance in Mix 1; −16..+16 = L16..C..R16 | read-back consistent | `0` |
| 38 | `DawSendMixBus2Bal` | global | -16 | 16 | 0 | DAW return balance in Mix 2; −16..+16 = L16..C..R16 | read-back consistent | `0` |
| 39 | `DawSendMixBus3Bal` | global | -16 | 16 | 0 | DAW return balance in Mix 3; −16..+16 = L16..C..R16 | read-back consistent | `0` |
| 40 | `DawSendMixBus4Bal` | global | -16 | 16 | 0 | DAW return balance in Mix 4; −16..+16 = L16..C..R16 | read-back consistent | `0` |
| 41 | `DawSendFxBusOnf` | global | 0 | 1 | 1 | FX bus (DAW 9/10 → REV-X) on | DLL only | — |
| 42 | `DawSendFxBusLevel` | global | 0 | 127 | 0 | FX bus send level; fader law (0 = −∞, 103 = 0 dB, 127 = +6 dB) | DLL only | — |
| 43 | `DawSendFxBusBal` | global | -16 | 16 | 0 | FX bus balance; −16..+16 = L16..C..R16 | DLL only | — |
| 44 | `MasterMixBus1Onf` | global | 0 | 1 | 1 | Mix 1 master on; 1 = on, 0 = off/muted | **verified** (effect measured with the meters) | `1` |
| 45 | `MasterMixBus2Onf` | global | 0 | 1 | 1 | Mix 2 master on; 1 = on, 0 = off/muted | read-back consistent | `1` |
| 46 | `MasterMixBus3Onf` | global | 0 | 1 | 1 | Mix 3 master on; 1 = on, 0 = off/muted | read-back consistent | `1` |
| 47 | `MasterMixBus4Onf` | global | 0 | 1 | 1 | Mix 4 master on; 1 = on, 0 = off/muted | read-back consistent | `1` |
| 48 | `MasterMixBus1Level` | global | 0 | 127 | 103 | Mix 1 master level; fader law (0 = −∞, 103 = 0 dB, 127 = +6 dB) | **verified** (effect measured with the meters) | `103` |
| 49 | `MasterMixBus2Level` | global | 0 | 127 | 103 | Mix 2 master level; fader law (0 = −∞, 103 = 0 dB, 127 = +6 dB) | read-back consistent | `103` |
| 50 | `MasterMixBus3Level` | global | 0 | 127 | 103 | Mix 3 master level; fader law (0 = −∞, 103 = 0 dB, 127 = +6 dB) | read-back consistent | `103` |
| 51 | `MasterMixBus4Level` | global | 0 | 127 | 103 | Mix 4 master level; fader law (0 = −∞, 103 = 0 dB, 127 = +6 dB) | read-back consistent | `103` |
| 52 | `MasterMixBus1Bal` | global | -16 | 16 | 0 | Mix 1 master balance; −16..+16 = L16..C..R16 | read-back consistent | `0` |
| 53 | `MasterMixBus2Bal` | global | -16 | 16 | 0 | Mix 2 master balance; −16..+16 = L16..C..R16 | read-back consistent | `0` |
| 54 | `MasterMixBus3Bal` | global | -16 | 16 | 0 | Mix 3 master balance; −16..+16 = L16..C..R16 | read-back consistent | `0` |
| 55 | `MasterMixBus4Bal` | global | -16 | 16 | 0 | Mix 4 master balance; −16..+16 = L16..C..R16 | read-back consistent | `0` |
| 56 | `PatchLineOut1Output` | global | 0 | 19 | 0 | LINE OUT 1/2 source, 0..19 (see PROTOCOL.md §7) | read-back consistent | `0` |
| 57 | `PatchLineOut2Output` | global | 0 | 19 | 1 | LINE OUT 3/4 source, 0..19 (see PROTOCOL.md §7) | read-back consistent | `1` |
| 58 | `PatchLineOut3Output` | global | 0 | 19 | 2 | LINE OUT 5/6 source, 0..19 (see PROTOCOL.md §7) | read-back consistent | `2` |
| 59 | `PatchLineOut4Output` | global | 0 | 19 | 3 | LINE OUT 7/8 source, 0..19 (see PROTOCOL.md §7) | read-back consistent | `3` |
| 60 | `PatchDigital1Output` | global | 0 | 15 | 4 | OPTICAL A OUT 1/2 source, 0..15 (see PROTOCOL.md §7) | read-back consistent | `0` |
| 61 | `PatchDigital2Output` | global | 0 | 15 | 5 | OPTICAL A OUT 3/4 source, 0..15 (see PROTOCOL.md §7) | read-back consistent | `5` |
| 62 | `PatchDigital3Output` | global | 0 | 15 | 6 | OPTICAL A OUT 5/6 source, 0..15 (see PROTOCOL.md §7) | read-back consistent | `6` |
| 63 | `PatchDigital4Output` | global | 0 | 15 | 7 | OPTICAL A OUT 7/8 source, 0..15 (see PROTOCOL.md §7) | read-back consistent | `7` |
| 64 | `PatchDigital5Output` | global | 0 | 15 | 8 | OPTICAL B OUT 1/2 source, 0..15 (see PROTOCOL.md §7) | read-back consistent | `1` |
| 65 | `PatchDigital6Output` | global | 0 | 15 | 9 | OPTICAL B OUT 3/4 source, 0..15 (see PROTOCOL.md §7) | read-back consistent | `9` |
| 66 | `PatchDigital7Output` | global | 0 | 15 | 10 | OPTICAL B OUT 5/6 source, 0..15 (see PROTOCOL.md §7) | read-back consistent | `10` |
| 67 | `PatchDigital8Output` | global | 0 | 15 | 11 | OPTICAL B OUT 7/8 source, 0..15 (see PROTOCOL.md §7) | read-back consistent | `11` |
| 68 | `PatchHeadPhone1Output` | global | 0 | 3 | 0 | PHONES 1 source, 0..3 = Mix 1..4 | read-back consistent | `0` |
| 69 | `PatchHeadPhone2Output` | global | 0 | 3 | 0 | PHONES 2 source, 0..3 = Mix 1..4 | read-back consistent | `1` |
| 70 | `PatchDawMeter` | global | 0 | 4 | 0 | DAW meter source for meter slots 56..59: 0..4 = DAW 1/2, 3/4, 5/6, 7/8, 9/10 | **verified** (effect measured with the meters) | `0` |
| 71 | `PatchMasterMeter` | global | 0 | 3 | 0 | master meter source for meter slots 60..63: 0..3 = Mix 1..4 | **verified** (effect measured with the meters) | `0` |
| 72 | `PatchFxSend` | global | 0 | 3 | 0 | mix bus feeding REV-X: 0..3 = Mix 1..4 (inferred) | DLL only | `0` |
| 73 | `SysLineOut1Level` | global | 0 | 127 | 0 | LINE OUT 1/2 master level (line law, 127 = 0 dB); used when not on the OUTPUT LEVEL knob; for outputs that follow the OUTPUT LEVEL knob it shows the knob position (live, must be polled) | **verified on device** (knob turned while polling) | `34` |
| 74 | `SysLineOut2Level` | global | 0 | 127 | 0 | LINE OUT 3/4 master level (line law, 127 = 0 dB); used when not on the OUTPUT LEVEL knob; for outputs that follow the OUTPUT LEVEL knob it shows the knob position (live, must be polled) | **verified on device** (knob turned while polling) | `34` |
| 75 | `SysLineOut3Level` | global | 0 | 127 | 0 | LINE OUT 5/6 master level (line law, 127 = 0 dB); used when not on the OUTPUT LEVEL knob; for outputs that follow the OUTPUT LEVEL knob it shows the knob position (live, must be polled) | **verified on device** (knob turned while polling) | `34` |
| 76 | `SysLineOut4Level` | global | 0 | 127 | 0 | LINE OUT 7/8 master level (line law, 127 = 0 dB); used when not on the OUTPUT LEVEL knob; for outputs that follow the OUTPUT LEVEL knob it shows the knob position (live, must be polled) | **verified on device** (knob turned while polling) | `34` |
| 77 | `SysDigitalMode` | global | 0 | 3 | 0 | OPTICAL mode 0..3 = A:ADAT B:ADAT, A:ADAT B:S/PDIF, A:S/PDIF B:ADAT, A:S/PDIF B:S/PDIF | read-back consistent | `3` |
| 78 | `SysOutputLevelKnob` | global | 0 | 15 | 15 | OUTPUT LEVEL knob assignment, bitmask bit0 = LINE 1/2 .. bit3 = LINE 7/8 | read-back consistent | `15` |
| 79 | `SysFsCode` | global | 0 | 5 | 0 | sample rate 0..5 = 44.1/48/88.2/96/176.4/192 kHz (read 1 at 48 kHz; 176.4/192 labels inferred) | read-back consistent | `1` |
| 80 | `SysSoloOnf` | global | 0 | 1 | 0 | global solo flag (probably set by the host while any solo is active) | DLL only | `0` |
| 81 | `HaP48VOnf` | ×4 | 0 | 1 | 0 | +48V phantom power state, 4 entries (index meaning unverified) | read-back consistent | `0 1 0 0` |
| 82 | `FxStereoLinkOnf` | ch-strip ×8 | 0 | 1 | 0 | channel strip stereo link | DLL only | all `0` |
| 83 | `FxCompBypass` | ch-strip ×8 | 0 | 1 | 0 | compressor bypass | DLL only | all `0` |
| 84 | `FxCompDrive` | ch-strip ×8 | 0 | 200 | 100 | compressor drive 0..200 = 0.00..10.00 | read-back consistent | all `100` |
| 85 | `FxCompAttack` | ch-strip ×8 | 57 | 283 | 57 | compressor attack, ms = attack_table[v−57] (57 = 0.092 ms, 184 = 4.122 ms, 283 = 80.0 ms) | read-back consistent | all `184` |
| 86 | `FxCompRelease` | ch-strip ×8 | 24 | 300 | 24 | compressor release, ms = release_table[v−24] (24 = 9.3 ms, 159 = 92.0 ms, 300 = 999 ms) | read-back consistent | all `159` |
| 87 | `FxCompRatio` | ch-strip ×8 | 0 | 120 | 0 | compressor ratio 0..120 (UR44C: 0 = 1.00, 30 = 2.50, 120 = ∞; unverified) | read-back consistent | all `30` |
| 88 | `FxCompKnee` | ch-strip ×8 | 0 | 2 | 0 | compressor knee 0..2 = Soft/Middle/Hard | read-back consistent | all `1` |
| 89 | `FxCompThreshOfst` | ch-strip ×8 | 0 | 200 | 0 | compressor threshold offset 0..200 | DLL only | all `100` |
| 90 | `FxCompMakeupOfst` | ch-strip ×8 | 0 | 200 | 0 | compressor make-up offset 0..200 | DLL only | all `70` |
| 91 | `FxCompScFreq` | ch-strip ×8 | 4 | 124 | 4 | side-chain filter frequency index, ≈16 Hz·2^(i/12) (4 = 20 Hz, 124 = 20 kHz) | read-back consistent | all `30` |
| 92 | `FxCompScGain` | ch-strip ×8 | 0 | 360 | 180 | side-chain filter gain 0..360 = −18.0..+18.0 dB (0.1 dB) | read-back consistent | all `133` |
| 93 | `FxCompScQual` | ch-strip ×8 | 0 | 60 | 0 | side-chain filter Q index, ≈0.5·2^(i/12) (0 = 0.50, 12 = 1.00, 60 = 16.0) | read-back consistent | all `12` |
| 94 | `FxMorphValue` | ch-strip ×8 | 0 | 120 | 0 | Sweet Spot morph position 0..120; the DSP recomputes 85..102 from the morph library (point k at 15·k) | **verified on device** (morph 60 → values of library point 4) | all `0` |
| 95 | `FxEqBypass` | ch-strip ×8 | 0 | 1 | 0 | EQ bypass | DLL only | all `0` |
| 96 | `FxEqHsvFreq` | ch-strip ×8 | 60 | 124 | 60 | EQ high shelf frequency index, ≈16 Hz·2^(i/12) (4 = 20 Hz, 124 = 20 kHz) | read-back consistent | all `112` |
| 97 | `FxEqHsvGain` | ch-strip ×8 | 0 | 360 | 180 | EQ high shelf gain 0..360 = −18.0..+18.0 dB (0.1 dB) | read-back consistent | all `180` |
| 98 | `FxEqMidFreq` | ch-strip ×8 | 4 | 124 | 4 | EQ mid frequency index, ≈16 Hz·2^(i/12) (4 = 20 Hz, 124 = 20 kHz) | read-back consistent | all `72` |
| 99 | `FxEqMidGain` | ch-strip ×8 | 0 | 360 | 180 | EQ mid gain 0..360 = −18.0..+18.0 dB (0.1 dB) | read-back consistent | all `180` |
| 100 | `FxEqMidQual` | ch-strip ×8 | 0 | 60 | 0 | EQ mid Q index, ≈0.5·2^(i/12) (0 = 0.50, 12 = 1.00, 60 = 16.0) | read-back consistent | all `12` |
| 101 | `FxEqLsvFreq` | ch-strip ×8 | 4 | 72 | 4 | EQ low shelf frequency index, ≈16 Hz·2^(i/12) (4 = 20 Hz, 124 = 20 kHz) | read-back consistent | all `32` |
| 102 | `FxEqLsvGain` | ch-strip ×8 | 0 | 360 | 180 | EQ low shelf gain 0..360 = −18.0..+18.0 dB (0.1 dB) | read-back consistent | all `180` |
| 103 | `FxEqPeqGain` | ch-strip ×8 | 0 | 360 | 180 | channel strip output gain 0..360 = −18.0..+18.0 dB (0.1 dB) | read-back consistent | all `180` |
| 104 | `FxRevBypass` | global | 0 | 1 | 0 | REV-X bypass | DLL only | `0` |
| 105 | `FxRevType` | global | 0 | 2 | 0 | REV-X type 0..2 = Hall/Room/Plate | read-back consistent | `0` |
| 106 | `FxRevTime` | global | 0 | 69 | 23 | REV-X reverb time index 0..69 (seconds depend on type and room size) | read-back consistent | `32` |
| 107 | `FxRevDiff` | global | 0 | 10 | 10 | REV-X diffusion 0..10 | DLL only | `10` |
| 108 | `FxRevIniDly` | global | 0 | 127 | 2 | REV-X initial delay index | DLL only | `43` |
| 109 | `FxRevHpf` | global | 0 | 52 | 4 | REV-X high-pass index (into 22 Hz..20 kHz list; offset unverified) | DLL only | `13` |
| 110 | `FxRevLpf` | global | 34 | 60 | 50 | REV-X low-pass index (into 22 Hz..20 kHz list; offset unverified) | DLL only | `49` |
| 111 | `FxRevRoomSize` | global | 0 | 31 | 29 | REV-X room size 0..31 | DLL only | `29` |
| 112 | `FxRevHighRatio` | global | 1 | 10 | 8 | REV-X high ratio 1..10 (0.1..1.0) | DLL only | `8` |
| 113 | `FxRevLowRatio` | global | 1 | 14 | 12 | REV-X low ratio 1..14 | DLL only | `7` |
| 114 | `FxRevDecay` | global | 0 | 63 | 27 | REV-X decay 0..63 | DLL only | `55` |
| 115 | `FxRevBal` | global | 1 | 127 | 127 | REV-X wet/dry balance 1..127 | DLL only | `127` |
| 116 | `FxRevLowFreq` | global | 1 | 59 | 32 | REV-X low frequency index | DLL only | `32` |
| 117 | `FxRevMixBus1Onf` | global | 0 | 1 | 1 | REV-X return on in Mix 1 | DLL only | `1` |
| 118 | `FxRevMixBus2Onf` | global | 0 | 1 | 1 | REV-X return on in Mix 2 | DLL only | `1` |
| 119 | `FxRevMixBus3Onf` | global | 0 | 1 | 1 | REV-X return on in Mix 3 | DLL only | `1` |
| 120 | `FxRevMixBus4Onf` | global | 0 | 1 | 1 | REV-X return on in Mix 4 | DLL only | `1` |
| 121 | `FxRevBus1Level` | global | 0 | 127 | 103 | REV-X return level in Mix 1; fader law (0 = −∞, 103 = 0 dB, 127 = +6 dB) | DLL only | `53` |
| 122 | `FxRevBus2Level` | global | 0 | 127 | 103 | REV-X return level in Mix 2; fader law (0 = −∞, 103 = 0 dB, 127 = +6 dB) | DLL only | `103` |
| 123 | `FxRevBus3Level` | global | 0 | 127 | 103 | REV-X return level in Mix 3; fader law (0 = −∞, 103 = 0 dB, 127 = +6 dB) | DLL only | `103` |
| 124 | `FxRevBus4Level` | global | 0 | 127 | 103 | REV-X return level in Mix 4; fader law (0 = −∞, 103 = 0 dB, 127 = +6 dB) | DLL only | `103` |
| 125 | `MorphSystemId` | ch-strip ×8 | 0 | 255 | 0 | morph preset id per strip (4-char string, e.g. "0001") | seen in bulk dump | all `"0001"` |
| 126 | `MorphSystemName` | ch-strip ×8 | 0 | 255 | 0 | morph preset name per strip (string, e.g. "01 Basic") | seen in bulk dump | all `"01 Basic"` |
| 127 | `MorphCompAttack` | morph lib ×72 | 57 | 283 | 57 | Sweet Spot morph library point: 8 strips × 9 points (channel = strip·9 + point) | read-back consistent | `184 165 147 181 215 200 185 135 95 …` |
| 128 | `MorphCompRelease` | morph lib ×72 | 24 | 300 | 24 | Sweet Spot morph library point: 8 strips × 9 points (channel = strip·9 + point) | read-back consistent | `159 170 181 135 90 83 76 118 126 …` |
| 129 | `MorphCompRatio` | morph lib ×72 | 0 | 120 | 0 | Sweet Spot morph library point: 8 strips × 9 points (channel = strip·9 + point) | read-back consistent | `30 45 60 73 86 73 60 88 96 …` |
| 130 | `MorphCompKnee` | morph lib ×72 | 0 | 2 | 0 | Sweet Spot morph library point: 8 strips × 9 points (channel = strip·9 + point) | read-back consistent | `1 1 1 1 1 0 0 1 2 …` |
| 131 | `MorphCompThreshOfst` | morph lib ×72 | 0 | 200 | 0 | Sweet Spot morph library point: 8 strips × 9 points (channel = strip·9 + point) | read-back consistent | `100 100 100 100 90 100 100 100 100 …` |
| 132 | `MorphCompMakeupOfst` | morph lib ×72 | 0 | 200 | 0 | Sweet Spot morph library point: 8 strips × 9 points (channel = strip·9 + point) | read-back consistent | `70 70 94 64 56 64 80 70 64 …` |
| 133 | `MorphCompScFreq` | morph lib ×72 | 4 | 124 | 4 | Sweet Spot morph library point: 8 strips × 9 points (channel = strip·9 + point) | read-back consistent | `30 50 71 69 68 50 32 75 119 …` |
| 134 | `MorphCompScGain` | morph lib ×72 | 0 | 360 | 180 | Sweet Spot morph library point: 8 strips × 9 points (channel = strip·9 + point) | read-back consistent | `133 205 260 135 43 138 234 254 274 …` |
| 135 | `MorphCompScQual` | morph lib ×72 | 0 | 60 | 0 | Sweet Spot morph library point: 8 strips × 9 points (channel = strip·9 + point) | read-back consistent | all `12` |
| 136 | `MorphEqHsvFreq` | morph lib ×72 | 60 | 124 | 60 | Sweet Spot morph library point: 8 strips × 9 points (channel = strip·9 + point) | read-back consistent | `112 116 113 118 112 113 115 116 118 …` |
| 137 | `MorphEqHsvGain` | morph lib ×72 | 0 | 360 | 180 | Sweet Spot morph library point: 8 strips × 9 points (channel = strip·9 + point) | read-back consistent | `180 151 100 174 260 234 180 230 285 …` |
| 138 | `MorphEqMidFreq` | morph lib ×72 | 4 | 124 | 4 | Sweet Spot morph library point: 8 strips × 9 points (channel = strip·9 + point) | read-back consistent | `72 53 71 67 68 80 96 107 111 …` |
| 139 | `MorphEqMidGain` | morph lib ×72 | 0 | 360 | 180 | Sweet Spot morph library point: 8 strips × 9 points (channel = strip·9 + point) | read-back consistent | `180 210 269 187 105 158 160 191 210 …` |
| 140 | `MorphEqMidQual` | morph lib ×72 | 0 | 60 | 0 | Sweet Spot morph library point: 8 strips × 9 points (channel = strip·9 + point) | read-back consistent | `12 14 16 16 19 16 16 16 16 …` |
| 141 | `MorphEqLsvFreq` | morph lib ×72 | 4 | 72 | 4 | Sweet Spot morph library point: 8 strips × 9 points (channel = strip·9 + point) | read-back consistent | `32 30 28 30 31 32 36 30 11 …` |
| 142 | `MorphEqLsvGain` | morph lib ×72 | 0 | 360 | 180 | Sweet Spot morph library point: 8 strips × 9 points (channel = strip·9 + point) | read-back consistent | `180 152 89 163 245 250 252 208 144 …` |
| 143 | `MorphEqPeqGain` | morph lib ×72 | 0 | 360 | 180 | Sweet Spot morph library point: 8 strips × 9 points (channel = strip·9 + point) | read-back consistent | all `180` |
| 144 | `GtrFxBypass` | guitar amp ×1 | 0 | 1 | 0 | guitar amp bypass | DLL only | `0` |
| 145 | `GtrFxType` | guitar amp ×1 | 0 | 3 | 0 | guitar amp model 0..3 = Clean/Crunch/Lead/Drive | read-back consistent | `0` |
| 146 | `GtrFxCleanBlend` | guitar amp ×1 | 0 | 100 | 50 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `50` |
| 147 | `GtrFxCleanVolume` | guitar amp ×1 | 0 | 100 | 19 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `19` |
| 148 | `GtrFxCleanDistortion` | guitar amp ×1 | 0 | 100 | 0 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `0` |
| 149 | `GtrFxCleanBass` | guitar amp ×1 | 0 | 100 | 61 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `61` |
| 150 | `GtrFxCleanMiddle` | guitar amp ×1 | 0 | 100 | 50 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `50` |
| 151 | `GtrFxCleanTreble` | guitar amp ×1 | 0 | 100 | 40 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `40` |
| 152 | `GtrFxCleanHiTreble` | guitar amp ×1 | 0 | 100 | 30 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `30` |
| 153 | `GtrFxCleanUserParam07` | guitar amp ×1 | 0 | 100 | 0 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `0` |
| 154 | `GtrFxCleanOutput` | guitar amp ×1 | 0 | 127 | 64 | output level, dB = 40·log10(v/127) (64 = −11.9 dB) | read-back consistent | `64` |
| 155 | `GtrFxCleanUserParam09` | guitar amp ×1 | 0 | 0 | 0 | guitar amp (hidden/internal) | read-back consistent | `0` |
| 156 | `GtrFxCleanSpType` | guitar amp ×1 | 0 | 10 | 8 | speaker 0..10 = Off, BS 4x12, AC 2x12, AC 1x12, AC 4x10, BC 2x12, AM 4x12, YC 4x12, JC 2x12, OC 2x12, OC 1x8 | read-back consistent | `8` |
| 157 | `GtrFxCleanSpAir` | guitar amp ×1 | 0 | 2 | 2 | guitar amp (hidden/internal) | read-back consistent | `2` |
| 158 | `GtrFxCleanMicPosition` | guitar amp ×1 | 0 | 1 | 0 | mic position 0..1 = Center/Edge | read-back consistent | `0` |
| 159 | `GtrFxCleanChorus` | guitar amp ×1 | 0 | 2 | 1 | modulation 0..2 = Chorus/Off/Vibrato | read-back consistent | `1` |
| 160 | `GtrFxCleanVibSpeed` | guitar amp ×1 | 0 | 100 | 50 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `50` |
| 161 | `GtrFxCleanVibDepth` | guitar amp ×1 | 0 | 100 | 50 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `50` |
| 162 | `GtrFxCleanHidInput` | guitar amp ×1 | 40 | 88 | 64 | guitar amp (hidden/internal) | read-back consistent | `64` |
| 163 | `GtrFxCleanHidMaxOut` | guitar amp ×1 | 34 | 64 | 64 | guitar amp (hidden/internal) | read-back consistent | `64` |
| 164 | `GtrFxCrunchType` | guitar amp ×1 | 0 | 1 | 1 | amp type (Crunch: Normal/Bright; Drive: Raw1, Raw2, Vintage1, Vintage2, Modern1, Modern2) | read-back consistent | `1` |
| 165 | `GtrFxCrunchVolume` | guitar amp ×1 | 0 | 100 | 46 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `46` |
| 166 | `GtrFxCrunchUserParam02` | guitar amp ×1 | 0 | 100 | 0 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `0` |
| 167 | `GtrFxCrunchBass` | guitar amp ×1 | 0 | 100 | 47 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `47` |
| 168 | `GtrFxCrunchMiddle` | guitar amp ×1 | 0 | 100 | 70 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `70` |
| 169 | `GtrFxCrunchTreble` | guitar amp ×1 | 0 | 100 | 53 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `53` |
| 170 | `GtrFxCrunchPresence` | guitar amp ×1 | 0 | 100 | 28 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `28` |
| 171 | `GtrFxCrunchUserParam07` | guitar amp ×1 | 0 | 100 | 0 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `0` |
| 172 | `GtrFxCrunchOutput` | guitar amp ×1 | 0 | 127 | 47 | output level, dB = 40·log10(v/127) (64 = −11.9 dB) | read-back consistent | `47` |
| 173 | `GtrFxCrunchUserParam09` | guitar amp ×1 | 0 | 0 | 0 | guitar amp (hidden/internal) | read-back consistent | `0` |
| 174 | `GtrFxCrunchSpType` | guitar amp ×1 | 0 | 10 | 4 | speaker 0..10 = Off, BS 4x12, AC 2x12, AC 1x12, AC 4x10, BC 2x12, AM 4x12, YC 4x12, JC 2x12, OC 2x12, OC 1x8 | read-back consistent | `4` |
| 175 | `GtrFxCrunchSpAir` | guitar amp ×1 | 0 | 2 | 2 | guitar amp (hidden/internal) | read-back consistent | `2` |
| 176 | `GtrFxCrunchMicPosition` | guitar amp ×1 | 0 | 1 | 0 | mic position 0..1 = Center/Edge | read-back consistent | `0` |
| 177 | `GtrFxCrunchUserParam13` | guitar amp ×1 | 0 | 2 | 0 | guitar amp (hidden/internal) | read-back consistent | `0` |
| 178 | `GtrFxCrunchUserParam14` | guitar amp ×1 | 0 | 100 | 0 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `0` |
| 179 | `GtrFxCrunchUserParam15` | guitar amp ×1 | 0 | 100 | 0 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `0` |
| 180 | `GtrFxCrunchHidInput` | guitar amp ×1 | 40 | 88 | 64 | guitar amp (hidden/internal) | read-back consistent | `64` |
| 181 | `GtrFxnCrunchHidMaxOut` | guitar amp ×1 | 34 | 64 | 64 | guitar amp (hidden/internal) | read-back consistent | `64` |
| 182 | `GtrFxLeadSensitivity` | guitar amp ×1 | 0 | 1 | 0 | Lead amp type 0..1 = High/Low | read-back consistent | `0` |
| 183 | `GtrFxLeadPreAmp` | guitar amp ×1 | 0 | 100 | 100 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `100` |
| 184 | `GtrFxLeadUserParam02` | guitar amp ×1 | 0 | 100 | 0 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `0` |
| 185 | `GtrFxLeadBass` | guitar amp ×1 | 0 | 100 | 66 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `66` |
| 186 | `GtrFxLeadMiddle` | guitar amp ×1 | 0 | 100 | 80 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `80` |
| 187 | `GtrFxLeadTreble` | guitar amp ×1 | 0 | 100 | 30 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `30` |
| 188 | `GtrFxLeadPresence` | guitar amp ×1 | 0 | 100 | 29 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `29` |
| 189 | `GtrFxLeadMaster` | guitar amp ×1 | 0 | 100 | 49 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `49` |
| 190 | `GtrFxLeadOutput` | guitar amp ×1 | 0 | 127 | 42 | output level, dB = 40·log10(v/127) (64 = −11.9 dB) | read-back consistent | `42` |
| 191 | `GtrFxLeadUserParam09` | guitar amp ×1 | 0 | 0 | 0 | guitar amp (hidden/internal) | read-back consistent | `0` |
| 192 | `GtrFxLeadSpType` | guitar amp ×1 | 0 | 10 | 1 | speaker 0..10 = Off, BS 4x12, AC 2x12, AC 1x12, AC 4x10, BC 2x12, AM 4x12, YC 4x12, JC 2x12, OC 2x12, OC 1x8 | read-back consistent | `1` |
| 193 | `GtrFxLeadSpAir` | guitar amp ×1 | 0 | 2 | 2 | guitar amp (hidden/internal) | read-back consistent | `2` |
| 194 | `GtrFxLeadMicPosition` | guitar amp ×1 | 0 | 1 | 0 | mic position 0..1 = Center/Edge | read-back consistent | `0` |
| 195 | `GtrFxLeadUserParam13` | guitar amp ×1 | 0 | 2 | 0 | guitar amp (hidden/internal) | read-back consistent | `0` |
| 196 | `GtrFxLeadUserParam14` | guitar amp ×1 | 0 | 100 | 0 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `0` |
| 197 | `GtrFxLeadUserParam15` | guitar amp ×1 | 0 | 100 | 0 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `0` |
| 198 | `GtrFxLeadHidInput` | guitar amp ×1 | 40 | 88 | 64 | guitar amp (hidden/internal) | read-back consistent | `64` |
| 199 | `GtrFxLeadHidMaxOut` | guitar amp ×1 | 34 | 64 | 64 | guitar amp (hidden/internal) | read-back consistent | `64` |
| 200 | `GtrFxDriveType` | guitar amp ×1 | 0 | 5 | 3 | amp type (Crunch: Normal/Bright; Drive: Raw1, Raw2, Vintage1, Vintage2, Modern1, Modern2) | read-back consistent | `3` |
| 201 | `GtrFxDriveGain` | guitar amp ×1 | 0 | 100 | 75 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `75` |
| 202 | `GtrFxDriveUserParam02` | guitar amp ×1 | 0 | 100 | 0 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `0` |
| 203 | `GtrFxDriveBass` | guitar amp ×1 | 0 | 100 | 40 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `40` |
| 204 | `GtrFxDriveMiddle` | guitar amp ×1 | 0 | 100 | 50 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `50` |
| 205 | `GtrFxDriveTreble` | guitar amp ×1 | 0 | 100 | 80 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `80` |
| 206 | `GtrFxDrivePresence` | guitar amp ×1 | 0 | 100 | 90 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `90` |
| 207 | `GtrFxDriveMaster` | guitar amp ×1 | 0 | 100 | 40 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `40` |
| 208 | `GtrFxDriveOutput` | guitar amp ×1 | 0 | 127 | 43 | output level, dB = 40·log10(v/127) (64 = −11.9 dB) | read-back consistent | `43` |
| 209 | `GtrFxDriveUserParam09` | guitar amp ×1 | 0 | 0 | 0 | guitar amp (hidden/internal) | read-back consistent | `0` |
| 210 | `GtrFxDriveSpType` | guitar amp ×1 | 0 | 10 | 6 | speaker 0..10 = Off, BS 4x12, AC 2x12, AC 1x12, AC 4x10, BC 2x12, AM 4x12, YC 4x12, JC 2x12, OC 2x12, OC 1x8 | read-back consistent | `6` |
| 211 | `GtrFxDriveSpAir` | guitar amp ×1 | 0 | 2 | 2 | guitar amp (hidden/internal) | read-back consistent | `2` |
| 212 | `GtrFxDriveMicPosition` | guitar amp ×1 | 0 | 1 | 0 | mic position 0..1 = Center/Edge | read-back consistent | `0` |
| 213 | `GtrFxDriveUserParam13` | guitar amp ×1 | 0 | 2 | 0 | guitar amp (hidden/internal) | read-back consistent | `0` |
| 214 | `GtrFxDriveUserParam14` | guitar amp ×1 | 0 | 100 | 0 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `0` |
| 215 | `GtrFxDriveUserParam15` | guitar amp ×1 | 0 | 100 | 0 | guitar amp control 0..100 = 0.0..10.0 | read-back consistent | `0` |
| 216 | `GtrFxDriveHidInput` | guitar amp ×1 | 40 | 88 | 64 | guitar amp (hidden/internal) | read-back consistent | `64` |
| 217 | `GtrFxDriveHidMaxOut` | guitar amp ×1 | 34 | 64 | 64 | guitar amp (hidden/internal) | read-back consistent | `64` |
| 218 | `ChGtrFxInsPrePatch` | input ch ×28 | 0 | 1 | 0 | Guitar Amp Classics inserted as INS.FX on this channel (by analogy with 5) | write tested, mix level changes | all `0` |
| 219 | `ChGtrFxInsPostPatch` | input ch ×28 | 0 | 1 | 0 | Guitar Amp Classics inserted as MON.FX on this channel (by analogy with 6). Note: did not answer single requests while its value was 1; read it from the bulk dump | write tested, mix level changes | all `0` |
| 220 | `PatchLoopbackMode` | global | 0 | 1 | 0 | LOOPBACK: 1 = Mix 1 returned to the computer instead of the inputs | read-back consistent | `0` |

## Value laws

| law | definition | source |
|-----|------------|--------|
| fader (send/return/master level) | 0 = −∞; 1..13: −74 + 2·(v−1) dB; 14..43: −49 + (v−14) dB; 44..63: −19.5 + 0.5·(v−44) dB; 64..127: −9.75 + 0.25·(v−64) dB. 103 = 0 dB, 127 = +6 dB | display table at file offset 0x25560 in memapi_ur824.dll |
| line-out master level (73..76) | 0 = −∞; 1 = −96; 2 = −90; 3..12: −87.5 + 2.5·(v−3); 13..47: −64 + (v−13); 48..87: −29.5 + 0.5·(v−48); 88..127: −9.75 + 0.25·(v−88). 127 = 0 dB | display table at 0x26090 |
| pan / balance | −16..+16 → L16 … C … R16 | display table at 0x234e8 |
| guitar amp output | dB = 40·log10(v/127); 0 = −∞ | display table at 0x262a0 |
| channel strip gains | 0..360 → −18.0..+18.0 dB in 0.1 dB steps | channelstrip_ur824.dll |
| frequencies (EQ, side chain) | index into a nominal 1/12-octave table that starts at 16 Hz (4 = 20 Hz, 71 ≈ 1 kHz, 124 = 20 kHz) | memapi display table |
| Q | index into a 1/12-octave table that starts at 0.50 (12 = 1.00, 60 = 16.0) | memapi display table |
| attack | `attack_ms[v−57]`, a table from 0.092 ms to 80 ms (184 = 4.122 ms) | memapi display table at 0x236b4 |
| release | `release_ms[v−24]`, a table from 9.3 ms to 999 ms (159 = 92.0 ms) | memapi display table at 0x23dd8 |
