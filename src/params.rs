//! Parameter map of the UR824 DSP mixer.
//!
//! Parameter ids, ranges and names come from the parameter table inside
//! `memapi_ur824.dll` (TOOLS for UR824 V2.2.0) and were cross-checked against
//! the live device. See `docs/PARAMETERS.md` for the complete list.

/// Number of mixer input channels addressed by per-channel parameters.
pub const INPUT_CHANNELS: u8 = 28;
/// Channel pairs that can be linked to stereo channels (`ChPairOnf`).
pub const INPUT_PAIRS: u8 = INPUT_CHANNELS / 2;
/// Number of mix buses.
pub const MIXES: usize = 4;
/// Number of Channel Strip DSP instances.
pub const CHANNEL_STRIPS: u8 = 8;

/// Parameter ids. Names follow the internal names used by dspMixFx.
pub mod id {
    // --- per input channel (channel byte = 0..27) ---------------------------
    pub const CH_PAIR: u16 = 0; // ChPairOnf: stereo link of a channel pair
    pub const CH_FADER_LINK: u16 = 1; // ChFaderLinkOnf
    pub const CH_PHASE: u16 = 2; // ChPhaseOnf
    pub const CH_HPF: u16 = 3; // ChHpfOnf
    pub const CH_HPF_FREQ: u16 = 4; // ChHpfFreq 0..4 = 40/60/80/100/120 Hz
    /// ChFxInsPrePatch: Channel Strip 1..8 inserted as INS.FX (affects the
    /// recorded and the monitored signal); 0 = none. Verified with meters.
    pub const CH_FX_INS_PRE: u16 = 5;
    /// ChFxInsPostPatch: Channel Strip 1..8 inserted as MON.FX (monitor only).
    pub const CH_FX_INS_POST: u16 = 6;
    pub const CH_SOLO_BASE: u16 = 7; // ChSendMixBus{1..4}SoloOnf = 7..10
    pub const CH_ON_BASE: u16 = 11; // ChSendMixBus{1..4}Onf = 11..14 (1 = unmuted)
    pub const CH_FX_SEND_ON: u16 = 15; // ChSendFxBusOnf
    pub const CH_LEVEL_BASE: u16 = 16; // ChSendMixBus{1..4}Level = 16..19
    pub const CH_FX_SEND_LEVEL: u16 = 20; // ChSendFxBusLevel (REV-X send)
    pub const CH_PAN_BASE: u16 = 21; // ChSendMixBus{1..4}Pan = 21..24
    pub const CH_GTR_INS_PRE: u16 = 218; // ChGtrFxInsPrePatch: Guitar Amp as INS.FX
    pub const CH_GTR_INS_POST: u16 = 219; // ChGtrFxInsPostPatch: Guitar Amp as MON.FX

    // --- DAW return of each mix (channel byte = 0) ---------------------------
    pub const DAW_SOLO_BASE: u16 = 25; // DawSendMixBus{1..4}SoloOnf
    pub const DAW_ON_BASE: u16 = 29; // DawSendMixBus{1..4}Onf
    pub const DAW_LEVEL_BASE: u16 = 33; // DawSendMixBus{1..4}Level
    pub const DAW_BAL_BASE: u16 = 37; // DawSendMixBus{1..4}Bal
    pub const DAW_FX_ON: u16 = 41; // DawSendFxBusOnf (DAW 9/10 -> REV-X)
    pub const DAW_FX_LEVEL: u16 = 42; // DawSendFxBusLevel
    pub const DAW_FX_BAL: u16 = 43; // DawSendFxBusBal

    // --- mix masters ----------------------------------------------------------
    pub const MASTER_ON_BASE: u16 = 44; // MasterMixBus{1..4}Onf
    pub const MASTER_LEVEL_BASE: u16 = 48; // MasterMixBus{1..4}Level
    pub const MASTER_BAL_BASE: u16 = 52; // MasterMixBus{1..4}Bal

    // --- patching ---------------------------------------------------------------
    pub const PATCH_LINE_OUT_BASE: u16 = 56; // PatchLineOut{1..4}Output (pairs 1/2..7/8)
    pub const PATCH_DIGITAL_OUT_BASE: u16 = 60; // PatchDigital{1..8}Output (A1/2..B7/8)
    pub const PATCH_PHONES1: u16 = 68; // PatchHeadPhone1Output 0..3 = Mix 1..4
    pub const PATCH_PHONES2: u16 = 69; // PatchHeadPhone2Output
    pub const PATCH_DAW_METER: u16 = 70; // PatchDawMeter 0..4 = DAW 1/2..9/10
    pub const PATCH_MASTER_METER: u16 = 71; // PatchMasterMeter 0..3 = Mix 1..4
    pub const PATCH_FX_SEND: u16 = 72; // PatchFxSend 0..3: mix feeding the REV-X
    pub const PATCH_LOOPBACK: u16 = 220; // PatchLoopbackMode

    // --- system -------------------------------------------------------------------
    pub const SYS_LINE_LEVEL_BASE: u16 = 73; // SysLineOut{1..4}Level
    pub const SYS_DIGITAL_MODE: u16 = 77; // SysDigitalMode 0..3
    pub const SYS_OUTPUT_KNOB: u16 = 78; // SysOutputLevelKnob bitmask
    pub const SYS_FS: u16 = 79; // SysFsCode 0..5
    pub const SYS_SOLO: u16 = 80; // SysSoloOnf
    /// HaP48VOnf: phantom power state of input pairs 1/2, 3/4, 5/6, 7/8
    /// (read-only, follows the +48V buttons on the front panel).
    pub const PHANTOM: u16 = 81;

    // --- channel strips (channel byte = strip 0..7) --------------------------------
    pub const FX_STEREO_LINK: u16 = 82;
    pub const FX_COMP_BYPASS: u16 = 83;
    pub const FX_COMP_DRIVE: u16 = 84;
    pub const FX_COMP_ATTACK: u16 = 85;
    pub const FX_COMP_RELEASE: u16 = 86;
    pub const FX_COMP_RATIO: u16 = 87;
    pub const FX_COMP_KNEE: u16 = 88;
    pub const FX_COMP_SC_FREQ: u16 = 91;
    pub const FX_COMP_SC_GAIN: u16 = 92;
    pub const FX_COMP_SC_Q: u16 = 93;
    /// Sweet Spot morph position 0..120. The DSP recomputes 85..102 from the
    /// morph library (9 points, one every 15 steps) when this changes.
    pub const FX_MORPH: u16 = 94;
    pub const FX_EQ_BYPASS: u16 = 95;
    pub const FX_EQ_HIGH_FREQ: u16 = 96;
    pub const FX_EQ_HIGH_GAIN: u16 = 97;
    pub const FX_EQ_MID_FREQ: u16 = 98;
    pub const FX_EQ_MID_GAIN: u16 = 99;
    pub const FX_EQ_MID_Q: u16 = 100;
    pub const FX_EQ_LOW_FREQ: u16 = 101;
    pub const FX_EQ_LOW_GAIN: u16 = 102;
    pub const FX_TOTAL_GAIN: u16 = 103;

    // --- REV-X (channel byte = 0) ----------------------------------------------------
    pub const REV_BYPASS: u16 = 104;
    pub const REV_TYPE: u16 = 105; // 0..2 = Hall/Room/Plate
    pub const REV_TIME: u16 = 106;
    pub const REV_DIFF: u16 = 107;
    pub const REV_INI_DLY: u16 = 108;
    pub const REV_HPF: u16 = 109;
    pub const REV_LPF: u16 = 110;
    pub const REV_ROOM_SIZE: u16 = 111;
    pub const REV_HIGH_RATIO: u16 = 112;
    pub const REV_LOW_RATIO: u16 = 113;
    pub const REV_DECAY: u16 = 114;
    pub const REV_BAL: u16 = 115;
    pub const REV_LOW_FREQ: u16 = 116;
    pub const REV_RETURN_ON_BASE: u16 = 117; // FxRevMixBus{1..4}Onf
    pub const REV_RETURN_LEVEL_BASE: u16 = 121; // FxRevBus{1..4}Level

    // --- guitar amp classics ---------------------------------------------------------
    pub const GTR_BYPASS: u16 = 144;
    pub const GTR_TYPE: u16 = 145; // 0..3 = Clean/Crunch/Lead/Drive
}

/// Static description of one parameter (from the dspMixFx table).
#[derive(Clone, Copy, Debug)]
pub struct ParamInfo {
    pub id: u16,
    pub name: &'static str,
    pub min: i32,
    pub max: i32,
    pub default: i32,
    /// Number of channel instances (1 = global).
    pub channels: u8,
}

macro_rules! p {
    ($id:expr, $name:expr, $min:expr, $max:expr, $def:expr, $ch:expr) => {
        ParamInfo { id: $id, name: $name, min: $min, max: $max, default: $def, channels: $ch }
    };
}

/// Every parameter the application reads from the device on connect.
pub const PARAMS: &[ParamInfo] = &[
    p!(0, "ChPairOnf", 0, 1, 0, 28),
    p!(1, "ChFaderLinkOnf", 0, 1, 1, 28),
    p!(2, "ChPhaseOnf", 0, 1, 0, 28),
    p!(3, "ChHpfOnf", 0, 1, 0, 28),
    p!(4, "ChHpfFreq", 0, 4, 2, 28),
    p!(5, "ChFxInsPrePatch", 0, 8, 0, 28),
    p!(6, "ChFxInsPostPatch", 0, 8, 0, 28),
    p!(7, "ChSendMixBus1SoloOnf", 0, 1, 0, 28),
    p!(8, "ChSendMixBus2SoloOnf", 0, 1, 0, 28),
    p!(9, "ChSendMixBus3SoloOnf", 0, 1, 0, 28),
    p!(10, "ChSendMixBus4SoloOnf", 0, 1, 0, 28),
    p!(11, "ChSendMixBus1Onf", 0, 1, 1, 28),
    p!(12, "ChSendMixBus2Onf", 0, 1, 1, 28),
    p!(13, "ChSendMixBus3Onf", 0, 1, 1, 28),
    p!(14, "ChSendMixBus4Onf", 0, 1, 1, 28),
    p!(15, "ChSendFxBusOnf", 0, 1, 1, 28),
    p!(16, "ChSendMixBus1Level", 0, 127, 103, 28),
    p!(17, "ChSendMixBus2Level", 0, 127, 103, 28),
    p!(18, "ChSendMixBus3Level", 0, 127, 103, 28),
    p!(19, "ChSendMixBus4Level", 0, 127, 103, 28),
    p!(20, "ChSendFxBusLevel", 0, 127, 0, 28),
    p!(21, "ChSendMixBus1Pan", -16, 16, 0, 28),
    p!(22, "ChSendMixBus2Pan", -16, 16, 0, 28),
    p!(23, "ChSendMixBus3Pan", -16, 16, 0, 28),
    p!(24, "ChSendMixBus4Pan", -16, 16, 0, 28),
    p!(25, "DawSendMixBus1SoloOnf", 0, 1, 0, 1),
    p!(26, "DawSendMixBus2SoloOnf", 0, 1, 0, 1),
    p!(27, "DawSendMixBus3SoloOnf", 0, 1, 0, 1),
    p!(28, "DawSendMixBus4SoloOnf", 0, 1, 0, 1),
    p!(29, "DawSendMixBus1Onf", 0, 1, 1, 1),
    p!(30, "DawSendMixBus2Onf", 0, 1, 1, 1),
    p!(31, "DawSendMixBus3Onf", 0, 1, 1, 1),
    p!(32, "DawSendMixBus4Onf", 0, 1, 1, 1),
    p!(33, "DawSendMixBus1Level", 0, 127, 103, 1),
    p!(34, "DawSendMixBus2Level", 0, 127, 103, 1),
    p!(35, "DawSendMixBus3Level", 0, 127, 103, 1),
    p!(36, "DawSendMixBus4Level", 0, 127, 103, 1),
    p!(37, "DawSendMixBus1Bal", -16, 16, 0, 1),
    p!(38, "DawSendMixBus2Bal", -16, 16, 0, 1),
    p!(39, "DawSendMixBus3Bal", -16, 16, 0, 1),
    p!(40, "DawSendMixBus4Bal", -16, 16, 0, 1),
    p!(41, "DawSendFxBusOnf", 0, 1, 1, 1),
    p!(42, "DawSendFxBusLevel", 0, 127, 0, 1),
    p!(43, "DawSendFxBusBal", -16, 16, 0, 1),
    p!(44, "MasterMixBus1Onf", 0, 1, 1, 1),
    p!(45, "MasterMixBus2Onf", 0, 1, 1, 1),
    p!(46, "MasterMixBus3Onf", 0, 1, 1, 1),
    p!(47, "MasterMixBus4Onf", 0, 1, 1, 1),
    p!(48, "MasterMixBus1Level", 0, 127, 103, 1),
    p!(49, "MasterMixBus2Level", 0, 127, 103, 1),
    p!(50, "MasterMixBus3Level", 0, 127, 103, 1),
    p!(51, "MasterMixBus4Level", 0, 127, 103, 1),
    p!(52, "MasterMixBus1Bal", -16, 16, 0, 1),
    p!(53, "MasterMixBus2Bal", -16, 16, 0, 1),
    p!(54, "MasterMixBus3Bal", -16, 16, 0, 1),
    p!(55, "MasterMixBus4Bal", -16, 16, 0, 1),
    p!(56, "PatchLineOut1Output", 0, 19, 0, 1),
    p!(57, "PatchLineOut2Output", 0, 19, 1, 1),
    p!(58, "PatchLineOut3Output", 0, 19, 2, 1),
    p!(59, "PatchLineOut4Output", 0, 19, 3, 1),
    p!(60, "PatchDigital1Output", 0, 15, 4, 1),
    p!(61, "PatchDigital2Output", 0, 15, 5, 1),
    p!(62, "PatchDigital3Output", 0, 15, 6, 1),
    p!(63, "PatchDigital4Output", 0, 15, 7, 1),
    p!(64, "PatchDigital5Output", 0, 15, 8, 1),
    p!(65, "PatchDigital6Output", 0, 15, 9, 1),
    p!(66, "PatchDigital7Output", 0, 15, 10, 1),
    p!(67, "PatchDigital8Output", 0, 15, 11, 1),
    p!(68, "PatchHeadPhone1Output", 0, 3, 0, 1),
    p!(69, "PatchHeadPhone2Output", 0, 3, 0, 1),
    p!(70, "PatchDawMeter", 0, 4, 0, 1),
    p!(71, "PatchMasterMeter", 0, 3, 0, 1),
    p!(72, "PatchFxSend", 0, 3, 0, 1),
    p!(73, "SysLineOut1Level", 0, 127, 0, 1),
    p!(74, "SysLineOut2Level", 0, 127, 0, 1),
    p!(75, "SysLineOut3Level", 0, 127, 0, 1),
    p!(76, "SysLineOut4Level", 0, 127, 0, 1),
    p!(77, "SysDigitalMode", 0, 3, 0, 1),
    p!(78, "SysOutputLevelKnob", 0, 15, 15, 1),
    p!(79, "SysFsCode", 0, 5, 0, 1),
    p!(80, "SysSoloOnf", 0, 1, 0, 1),
    p!(81, "HaP48VOnf", 0, 1, 0, 4),
    p!(82, "FxStereoLinkOnf", 0, 1, 0, 8),
    p!(83, "FxCompBypass", 0, 1, 0, 8),
    p!(84, "FxCompDrive", 0, 200, 100, 8),
    p!(85, "FxCompAttack", 57, 283, 57, 8),
    p!(86, "FxCompRelease", 24, 300, 24, 8),
    p!(87, "FxCompRatio", 0, 120, 0, 8),
    p!(88, "FxCompKnee", 0, 2, 0, 8),
    p!(89, "FxCompThreshOfst", 0, 200, 0, 8),
    p!(90, "FxCompMakeupOfst", 0, 200, 0, 8),
    p!(91, "FxCompScFreq", 4, 124, 4, 8),
    p!(92, "FxCompScGain", 0, 360, 180, 8),
    p!(93, "FxCompScQual", 0, 60, 0, 8),
    p!(94, "FxMorphValue", 0, 120, 0, 8),
    p!(95, "FxEqBypass", 0, 1, 0, 8),
    p!(96, "FxEqHsvFreq", 60, 124, 60, 8),
    p!(97, "FxEqHsvGain", 0, 360, 180, 8),
    p!(98, "FxEqMidFreq", 4, 124, 4, 8),
    p!(99, "FxEqMidGain", 0, 360, 180, 8),
    p!(100, "FxEqMidQual", 0, 60, 0, 8),
    p!(101, "FxEqLsvFreq", 4, 72, 4, 8),
    p!(102, "FxEqLsvGain", 0, 360, 180, 8),
    p!(103, "FxEqPeqGain", 0, 360, 180, 8),
    p!(144, "GtrFxBypass", 0, 1, 0, 1),
    p!(145, "GtrFxType", 0, 3, 0, 1),
    p!(146, "GtrFxCleanBlend", 0, 100, 50, 1),
    p!(147, "GtrFxCleanVolume", 0, 100, 19, 1),
    p!(148, "GtrFxCleanDistortion", 0, 100, 0, 1),
    p!(149, "GtrFxCleanBass", 0, 100, 61, 1),
    p!(150, "GtrFxCleanMiddle", 0, 100, 50, 1),
    p!(151, "GtrFxCleanTreble", 0, 100, 40, 1),
    p!(152, "GtrFxCleanHiTreble", 0, 100, 30, 1),
    p!(153, "GtrFxCleanUserParam07", 0, 100, 0, 1),
    p!(154, "GtrFxCleanOutput", 0, 127, 64, 1),
    p!(155, "GtrFxCleanUserParam09", 0, 0, 0, 1),
    p!(156, "GtrFxCleanSpType", 0, 10, 8, 1),
    p!(157, "GtrFxCleanSpAir", 0, 2, 2, 1),
    p!(158, "GtrFxCleanMicPosition", 0, 1, 0, 1),
    p!(159, "GtrFxCleanChorus", 0, 2, 1, 1),
    p!(160, "GtrFxCleanVibSpeed", 0, 100, 50, 1),
    p!(161, "GtrFxCleanVibDepth", 0, 100, 50, 1),
    p!(162, "GtrFxCleanHidInput", 40, 88, 64, 1),
    p!(163, "GtrFxCleanHidMaxOut", 34, 64, 64, 1),
    p!(164, "GtrFxCrunchType", 0, 1, 1, 1),
    p!(165, "GtrFxCrunchVolume", 0, 100, 46, 1),
    p!(166, "GtrFxCrunchUserParam02", 0, 100, 0, 1),
    p!(167, "GtrFxCrunchBass", 0, 100, 47, 1),
    p!(168, "GtrFxCrunchMiddle", 0, 100, 70, 1),
    p!(169, "GtrFxCrunchTreble", 0, 100, 53, 1),
    p!(170, "GtrFxCrunchPresence", 0, 100, 28, 1),
    p!(171, "GtrFxCrunchUserParam07", 0, 100, 0, 1),
    p!(172, "GtrFxCrunchOutput", 0, 127, 47, 1),
    p!(173, "GtrFxCrunchUserParam09", 0, 0, 0, 1),
    p!(174, "GtrFxCrunchSpType", 0, 10, 4, 1),
    p!(175, "GtrFxCrunchSpAir", 0, 2, 2, 1),
    p!(176, "GtrFxCrunchMicPosition", 0, 1, 0, 1),
    p!(177, "GtrFxCrunchUserParam13", 0, 2, 0, 1),
    p!(178, "GtrFxCrunchUserParam14", 0, 100, 0, 1),
    p!(179, "GtrFxCrunchUserParam15", 0, 100, 0, 1),
    p!(180, "GtrFxCrunchHidInput", 40, 88, 64, 1),
    p!(181, "GtrFxnCrunchHidMaxOut", 34, 64, 64, 1),
    p!(182, "GtrFxLeadSensitivity", 0, 1, 0, 1),
    p!(183, "GtrFxLeadPreAmp", 0, 100, 100, 1),
    p!(184, "GtrFxLeadUserParam02", 0, 100, 0, 1),
    p!(185, "GtrFxLeadBass", 0, 100, 66, 1),
    p!(186, "GtrFxLeadMiddle", 0, 100, 80, 1),
    p!(187, "GtrFxLeadTreble", 0, 100, 30, 1),
    p!(188, "GtrFxLeadPresence", 0, 100, 29, 1),
    p!(189, "GtrFxLeadMaster", 0, 100, 49, 1),
    p!(190, "GtrFxLeadOutput", 0, 127, 42, 1),
    p!(191, "GtrFxLeadUserParam09", 0, 0, 0, 1),
    p!(192, "GtrFxLeadSpType", 0, 10, 1, 1),
    p!(193, "GtrFxLeadSpAir", 0, 2, 2, 1),
    p!(194, "GtrFxLeadMicPosition", 0, 1, 0, 1),
    p!(195, "GtrFxLeadUserParam13", 0, 2, 0, 1),
    p!(196, "GtrFxLeadUserParam14", 0, 100, 0, 1),
    p!(197, "GtrFxLeadUserParam15", 0, 100, 0, 1),
    p!(198, "GtrFxLeadHidInput", 40, 88, 64, 1),
    p!(199, "GtrFxLeadHidMaxOut", 34, 64, 64, 1),
    p!(200, "GtrFxDriveType", 0, 5, 3, 1),
    p!(201, "GtrFxDriveGain", 0, 100, 75, 1),
    p!(202, "GtrFxDriveUserParam02", 0, 100, 0, 1),
    p!(203, "GtrFxDriveBass", 0, 100, 40, 1),
    p!(204, "GtrFxDriveMiddle", 0, 100, 50, 1),
    p!(205, "GtrFxDriveTreble", 0, 100, 80, 1),
    p!(206, "GtrFxDrivePresence", 0, 100, 90, 1),
    p!(207, "GtrFxDriveMaster", 0, 100, 40, 1),
    p!(208, "GtrFxDriveOutput", 0, 127, 43, 1),
    p!(209, "GtrFxDriveUserParam09", 0, 0, 0, 1),
    p!(210, "GtrFxDriveSpType", 0, 10, 6, 1),
    p!(211, "GtrFxDriveSpAir", 0, 2, 2, 1),
    p!(212, "GtrFxDriveMicPosition", 0, 1, 0, 1),
    p!(213, "GtrFxDriveUserParam13", 0, 2, 0, 1),
    p!(214, "GtrFxDriveUserParam14", 0, 100, 0, 1),
    p!(215, "GtrFxDriveUserParam15", 0, 100, 0, 1),
    p!(216, "GtrFxDriveHidInput", 40, 88, 64, 1),
    p!(217, "GtrFxDriveHidMaxOut", 34, 64, 64, 1),
    p!(104, "FxRevBypass", 0, 1, 0, 1),
    p!(105, "FxRevType", 0, 2, 0, 1),
    p!(106, "FxRevTime", 0, 69, 23, 1),
    p!(107, "FxRevDiff", 0, 10, 10, 1),
    p!(108, "FxRevIniDly", 0, 127, 2, 1),
    p!(109, "FxRevHpf", 0, 52, 4, 1),
    p!(110, "FxRevLpf", 34, 60, 50, 1),
    p!(111, "FxRevRoomSize", 0, 31, 29, 1),
    p!(112, "FxRevHighRatio", 1, 10, 8, 1),
    p!(113, "FxRevLowRatio", 1, 14, 12, 1),
    p!(114, "FxRevDecay", 0, 63, 27, 1),
    p!(115, "FxRevBal", 1, 127, 127, 1),
    p!(116, "FxRevLowFreq", 1, 59, 32, 1),
    p!(117, "FxRevMixBus1Onf", 0, 1, 1, 1),
    p!(118, "FxRevMixBus2Onf", 0, 1, 1, 1),
    p!(119, "FxRevMixBus3Onf", 0, 1, 1, 1),
    p!(120, "FxRevMixBus4Onf", 0, 1, 1, 1),
    p!(121, "FxRevBus1Level", 0, 127, 103, 1),
    p!(122, "FxRevBus2Level", 0, 127, 103, 1),
    p!(123, "FxRevBus3Level", 0, 127, 103, 1),
    p!(124, "FxRevBus4Level", 0, 127, 103, 1),
    p!(218, "ChGtrFxInsPrePatch", 0, 1, 0, 28),
    p!(219, "ChGtrFxInsPostPatch", 0, 1, 0, 28),
    p!(220, "PatchLoopbackMode", 0, 1, 0, 1),
];

pub fn info(id: u16) -> Option<&'static ParamInfo> {
    PARAMS.iter().find(|p| p.id == id)
}

/// The effect insert parameters (5, 6, 218, 219). While one of them holds a
/// non-zero value (an effect is inserted), the device does not answer a
/// single request for it at all; with 0 it answers normally. The bulk dump
/// reports these values correctly.
pub fn is_insert(param: u16) -> bool {
    matches!(param, id::CH_FX_INS_PRE | id::CH_FX_INS_POST | id::CH_GTR_INS_PRE | id::CH_GTR_INS_POST)
}

// ---------------------------------------------------------------------------
// Mix-relative helpers (mix = 0..3)

pub fn ch_solo(mix: usize) -> u16 {
    id::CH_SOLO_BASE + mix as u16
}
pub fn ch_on(mix: usize) -> u16 {
    id::CH_ON_BASE + mix as u16
}
pub fn ch_level(mix: usize) -> u16 {
    id::CH_LEVEL_BASE + mix as u16
}
pub fn ch_pan(mix: usize) -> u16 {
    id::CH_PAN_BASE + mix as u16
}
pub fn daw_solo(mix: usize) -> u16 {
    id::DAW_SOLO_BASE + mix as u16
}
pub fn daw_on(mix: usize) -> u16 {
    id::DAW_ON_BASE + mix as u16
}
pub fn daw_level(mix: usize) -> u16 {
    id::DAW_LEVEL_BASE + mix as u16
}
pub fn daw_bal(mix: usize) -> u16 {
    id::DAW_BAL_BASE + mix as u16
}
pub fn master_on(mix: usize) -> u16 {
    id::MASTER_ON_BASE + mix as u16
}
pub fn master_level(mix: usize) -> u16 {
    id::MASTER_LEVEL_BASE + mix as u16
}
pub fn master_bal(mix: usize) -> u16 {
    id::MASTER_BAL_BASE + mix as u16
}
pub fn rev_return_on(mix: usize) -> u16 {
    id::REV_RETURN_ON_BASE + mix as u16
}
pub fn rev_return_level(mix: usize) -> u16 {
    id::REV_RETURN_LEVEL_BASE + mix as u16
}

// ---------------------------------------------------------------------------
// Value laws

/// Fader value 0..127 to dB. `None` means -infinity.
///
/// The law is taken from the display table of dspMixFx:
/// 0 = -inf, 1..13: -74..-50 dB (2 dB steps), 14..43: -49..-20 dB (1 dB),
/// 44..63: -19.5..-10 dB (0.5 dB), 64..127: -9.75..+6 dB (0.25 dB).
/// 103 is 0 dB.
pub fn fader_db(v: i32) -> Option<f64> {
    let v = v.clamp(0, 127);
    match v {
        0 => None,
        1..=13 => Some(-74.0 + f64::from(v - 1) * 2.0),
        14..=43 => Some(-49.0 + f64::from(v - 14)),
        44..=63 => Some(-19.5 + f64::from(v - 44) * 0.5),
        _ => Some(-9.75 + f64::from(v - 64) * 0.25),
    }
}

/// Line output master level 0..127 to dB (`None` = -infinity); 127 = 0 dB.
pub fn line_level_db(v: i32) -> Option<f64> {
    let v = v.clamp(0, 127);
    match v {
        0 => None,
        1 => Some(-96.0),
        2 => Some(-90.0),
        3..=12 => Some(-87.5 + f64::from(v - 3) * 2.5),
        13..=47 => Some(-64.0 + f64::from(v - 13)),
        48..=87 => Some(-29.5 + f64::from(v - 48) * 0.5),
        _ => Some(-9.75 + f64::from(v - 88) * 0.25),
    }
}

pub const FADER_0DB: i32 = 103;

pub fn db_label(db: Option<f64>) -> String {
    match db {
        None => "−∞".to_string(),
        Some(d) if d > 0.0 => format!("+{d:.2}"),
        Some(d) if d == 0.0 => "0.00".to_string(),
        Some(d) => format!("−{:.2}", -d),
    }
}

pub fn fader_label(v: i32) -> String {
    db_label(fader_db(v))
}

pub fn pan_label(v: i32) -> String {
    match v {
        0 => "C".into(),
        v if v < 0 => format!("L{}", -v),
        v => format!("R{v}"),
    }
}

// ---------------------------------------------------------------------------
// Enumerations

pub const HPF_FREQS: [&str; 5] = ["40 Hz", "60 Hz", "80 Hz", "100 Hz", "120 Hz"];
pub const REVERB_TYPES: [&str; 3] = ["Hall", "Room", "Plate"];
pub const SAMPLE_RATES: [&str; 6] = ["44.1 kHz", "48 kHz", "88.2 kHz", "96 kHz", "176.4 kHz", "192 kHz"];
/// Sample rate in Hz for `SysFsCode` 0..5.
pub const SAMPLE_RATE_HZ: [u32; 6] = [44_100, 48_000, 88_200, 96_000, 176_400, 192_000];
pub const MIX_NAMES: [&str; 4] = ["Mix 1", "Mix 2", "Mix 3", "Mix 4"];
pub const LINE_OUT_NAMES: [&str; 4] = ["Line Out 1/2", "Line Out 3/4", "Line Out 5/6", "Line Out 7/8"];

/// Digital (optical) port format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DigitalFormat {
    Adat,
    Spdif,
}

/// SysDigitalMode 0..3 -> (port A, port B).
pub fn digital_mode(v: i32) -> (DigitalFormat, DigitalFormat) {
    use DigitalFormat::*;
    match v {
        1 => (Adat, Spdif),
        2 => (Spdif, Adat),
        3 => (Spdif, Spdif),
        _ => (Adat, Adat),
    }
}

pub const DIGITAL_MODE_NAMES: [&str; 4] =
    ["A: ADAT · B: ADAT", "A: ADAT · B: S/PDIF", "A: S/PDIF · B: ADAT", "A: S/PDIF · B: S/PDIF"];

const PAIRS: [&str; 8] = ["1/2", "3/4", "5/6", "7/8", "9/10", "11/12", "13/14", "15/16"];

/// Option labels for PatchLineOut{n}Output (0..19).
pub fn line_out_sources(mode: i32) -> Vec<String> {
    let (a, b) = digital_mode(mode);
    let mut v: Vec<String> = (1..=4).map(|m| format!("Mix {m}")).collect();
    v.extend(PAIRS.iter().map(|p| format!("DAW Out {p}")));
    for (port, fmt) in [("A", a), ("B", b)] {
        for (i, p) in PAIRS[..4].iter().enumerate() {
            v.push(match fmt {
                DigitalFormat::Adat => format!("Optical {port} In {p} (ADAT)"),
                DigitalFormat::Spdif if i == 0 => format!("Optical {port} In L/R (S/PDIF)"),
                DigitalFormat::Spdif => format!("Optical {port} In {p} (unavailable)"),
            });
        }
    }
    v
}

/// Option labels for PatchDigital{n}Output (0..15).
pub fn optical_out_sources() -> Vec<String> {
    let mut v: Vec<String> = (1..=4).map(|m| format!("Mix {m}")).collect();
    v.extend(PAIRS.iter().map(|p| format!("DAW Out {p}")));
    v.extend(PAIRS[..4].iter().map(|p| format!("Analog In {p}")));
    v
}

/// Names of the eight optical output pairs (PatchDigital1..8) for a mode.
pub fn optical_out_names(mode: i32) -> Vec<(String, bool)> {
    let (a, b) = digital_mode(mode);
    let mut v = Vec::new();
    for (port, fmt) in [("A", a), ("B", b)] {
        for (i, p) in PAIRS[..4].iter().enumerate() {
            v.push(match fmt {
                DigitalFormat::Adat => (format!("Optical {port} Out {p}"), true),
                DigitalFormat::Spdif => (
                    if i == 0 { format!("Optical {port} Out L/R (S/PDIF)") } else { format!("Optical {port} Out {p}") },
                    i == 0,
                ),
            });
        }
    }
    v
}

// ---------------------------------------------------------------------------
// Input channel layout (28 mixer channels)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputGroup {
    Analog,
    OpticalA,
    OpticalB,
}

#[derive(Clone, Debug)]
pub struct InputChannel {
    /// Channel byte used in per-channel parameters (0..27).
    pub ch: u8,
    pub name: String,
    pub short: String,
    pub group: InputGroup,
    /// Whether the channel has an analog preamp (HPF/phase controls).
    pub analog: bool,
}

/// Linked input pairs as a bit mask: bit p set = mixer channels 2p and 2p+1
/// form one stereo channel (`ChPairOnf` of channel 2p).
pub fn linked_pairs(get: impl Fn(u16, u8) -> i32) -> u32 {
    (0..INPUT_PAIRS).filter(|&p| get(id::CH_PAIR, p * 2) != 0).fold(0, |mask, p| mask | 1 << p)
}

/// Visible input channels for a digital mode. Analog 1-8 use channels 0..7.
/// Optical A uses 8..15 in ADAT mode or 16/17 in S/PDIF mode; optical B uses
/// 18..25 (ADAT) or 26/27 (S/PDIF).
pub fn input_channels(mode: i32) -> Vec<InputChannel> {
    let (a, b) = digital_mode(mode);
    let mut v: Vec<InputChannel> = (0..8)
        .map(|i| InputChannel {
            ch: i,
            name: format!("Analog {}", i + 1),
            short: format!("{}", i + 1),
            group: InputGroup::Analog,
            analog: true,
        })
        .collect();
    for (port, fmt, adat_base, spdif_base, group) in [
        ("A", a, 8u8, 16u8, InputGroup::OpticalA),
        ("B", b, 18u8, 26u8, InputGroup::OpticalB),
    ] {
        match fmt {
            DigitalFormat::Adat => v.extend((0..8).map(|i| InputChannel {
                ch: adat_base + i,
                name: format!("ADAT {port}{}", i + 1),
                short: format!("{port}{}", i + 1),
                group,
                analog: false,
            })),
            DigitalFormat::Spdif => v.extend((0..2).map(|i| InputChannel {
                ch: spdif_base + i,
                name: format!("S/PDIF {port} {}", if i == 0 { "L" } else { "R" }),
                short: format!("{port} {}", if i == 0 { "L" } else { "R" }),
                group,
                analog: false,
            })),
        }
    }
    v
}


// ---------------------------------------------------------------------------
// Effects

use crate::fxtables;

pub const KNEE: [&str; 3] = ["Soft", "Medium", "Hard"];
pub const AMP_MODELS: [&str; 4] = ["Clean", "Crunch", "Lead", "Drive"];
pub const SPEAKERS: [&str; 11] =
    ["Off", "BS 4x12", "AC 2x12", "AC 1x12", "AC 4x10", "BC 2x12", "AM 4x12", "YC 4x12", "JC 2x12", "OC 2x12", "OC 1x8"];
pub const MIC_POSITIONS: [&str; 2] = ["Center", "Edge"];
pub const CLEAN_MODULATION: [&str; 3] = ["Chorus", "Off", "Vibrato"];
pub const CRUNCH_TYPES: [&str; 2] = ["Normal", "Bright"];
pub const LEAD_SENSITIVITY: [&str; 2] = ["High", "Low"];
pub const DRIVE_TYPES: [&str; 6] = ["Raw 1", "Raw 2", "Vintage 1", "Vintage 2", "Modern 1", "Modern 2"];

fn table(t: &[&str], idx: i32) -> String {
    t.get(idx.max(0) as usize).copied().unwrap_or("?").to_string()
}

/// Frequency index 0..124 (≈ 16 Hz · 2^(i/12)).
pub fn freq_label(v: i32) -> String {
    let s = table(&fxtables::FREQ, v);
    match s.strip_suffix('k') {
        Some(k) => format!("{k} kHz"),
        None => format!("{s} Hz"),
    }
}

/// Gain 0..360 = −18.0..+18.0 dB.
pub fn gain_label(v: i32) -> String {
    let db = f64::from(v - 180) / 10.0;
    if db > 0.0 {
        format!("+{db:.1} dB")
    } else if db < 0.0 {
        format!("−{:.1} dB", -db)
    } else {
        "0.0 dB".into()
    }
}

pub fn attack_label(v: i32) -> String {
    format!("{} ms", table(&fxtables::COMP_ATTACK_MS, v - 57))
}

pub fn release_label(v: i32) -> String {
    format!("{} ms", table(&fxtables::COMP_RELEASE_MS, v - 24))
}

pub fn ratio_label(v: i32) -> String {
    let r = table(&fxtables::COMP_RATIO, v);
    if r == "INF" { "∞ : 1".into() } else { format!("{r} : 1") }
}

pub fn q_label(v: i32) -> String {
    table(&fxtables::Q, v)
}

/// Compressor drive 0..200 = 0.00..10.00.
pub fn drive_label(v: i32) -> String {
    format!("{:.2}", f64::from(v) / 20.0)
}

/// Morph position 0..120; the library has 9 points, one every 15 steps.
pub fn morph_label(v: i32) -> String {
    format!("{:.2}", f64::from(v) / 15.0)
}

/// Guitar amp knob 0..100 = 0.0..10.0.
pub fn amp_knob_label(v: i32) -> String {
    format!("{:.1}", f64::from(v) / 10.0)
}

/// Guitar amp output 0..127, dB = 40·log10(v/127).
pub fn amp_output_label(v: i32) -> String {
    if v <= 0 {
        return "−∞ dB".into();
    }
    let db = 40.0 * (f64::from(v) / 127.0).log10();
    if db.abs() < 0.05 { "0.0 dB".into() } else { format!("−{:.1} dB", -db) }
}

/// What is inserted on an input channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Insert {
    None,
    /// Channel Strip number 1..8; `ins` = INS.FX (recorded), otherwise MON.FX.
    Strip { strip: u8, ins: bool },
    /// Guitar Amp Classics.
    Amp { ins: bool },
}

impl Insert {
    pub fn is_ins(self) -> bool {
        matches!(self, Insert::Strip { ins: true, .. } | Insert::Amp { ins: true })
    }
}

/// Current insert of channel `ch`, given a parameter getter.
pub fn channel_insert(get: &dyn Fn(u16, u8) -> i32, ch: u8) -> Insert {
    let pre = get(id::CH_FX_INS_PRE, ch);
    if (1..=8).contains(&pre) {
        return Insert::Strip { strip: pre as u8, ins: true };
    }
    let post = get(id::CH_FX_INS_POST, ch);
    if (1..=8).contains(&post) {
        return Insert::Strip { strip: post as u8, ins: false };
    }
    if get(id::CH_GTR_INS_PRE, ch) != 0 {
        return Insert::Amp { ins: true };
    }
    if get(id::CH_GTR_INS_POST, ch) != 0 {
        return Insert::Amp { ins: false };
    }
    Insert::None
}

/// Bitmask of Channel Strips (bit n-1 = strip n) used by channels other than `except`.
pub fn used_strips(get: &dyn Fn(u16, u8) -> i32, except: &[u8]) -> u8 {
    let mut mask = 0u8;
    for ch in 0..INPUT_CHANNELS {
        if except.contains(&ch) {
            continue;
        }
        if let Insert::Strip { strip, .. } = channel_insert(get, ch) {
            mask |= 1 << (strip - 1);
        }
    }
    mask
}

/// Channel that currently uses the Guitar Amp (other than `except`).
pub fn amp_user(get: &dyn Fn(u16, u8) -> i32, except: &[u8]) -> Option<u8> {
    (0..INPUT_CHANNELS).filter(|c| !except.contains(c)).find(|&c| matches!(channel_insert(get, c), Insert::Amp { .. }))
}

/// Pick free Channel Strips: one for a mono channel, an odd/even pair
/// (1/2, 3/4, 5/6, 7/8) for a stereo channel. Returns strip numbers 1..8.
pub fn allocate_strips(used: u8, stereo: bool) -> Option<Vec<u8>> {
    if stereo {
        (0..4u8).find(|p| used & (0b11 << (p * 2)) == 0).map(|p| vec![p * 2 + 1, p * 2 + 2])
    } else {
        // Prefer strips whose pair partner is already taken, to keep pairs free.
        let free: Vec<u8> = (0..8u8).filter(|s| used & (1 << s) == 0).collect();
        free.iter().copied().find(|s| used & (1 << (s ^ 1)) != 0).or(free.first().copied()).map(|s| vec![s + 1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parameter table must agree with the device's own view: the bulk
    /// dump of the test unit lists every parameter with its channel count, and
    /// every value it holds must lie in the table's range.
    #[test]
    fn table_matches_bulk_dump_of_the_device() {
        let msg = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tools/samples/f_all_48k.syx")).unwrap();
        let vals = crate::protocol::decode_bulk(&msg).unwrap();
        let mut ids = std::collections::HashSet::new();
        for p in PARAMS {
            ids.insert(p.id);
            let got: Vec<(u8, i32)> = vals.iter().filter(|v| v.0 == p.id).map(|v| (v.1, v.2)).collect();
            if (id::DAW_FX_ON..=id::DAW_FX_BAL).contains(&p.id) {
                assert!(got.is_empty(), "{} is not part of the dump", p.name);
                continue;
            }
            let chans: Vec<u8> = got.iter().map(|g| g.0).collect();
            assert_eq!(chans, (0..p.channels).collect::<Vec<_>>(), "{} ({}): channels", p.name, p.id);
            for (ch, v) in got {
                assert!((p.min..=p.max).contains(&v), "{} ({}) ch {ch}: {v} not in {}..={}", p.name, p.id, p.min, p.max);
            }
            assert!((p.min..=p.max).contains(&p.default), "{}: default out of range", p.name);
        }
        assert_eq!(ids.len(), PARAMS.len(), "duplicate ids in PARAMS");
        // Everything in the dump except the morph library/name strings is in the table.
        for v in &vals {
            assert!(ids.contains(&v.0) || (127..=143).contains(&v.0), "id {} missing in PARAMS", v.0);
        }
    }

    #[test]
    fn fader_law_matches_dspmixfx_table() {
        assert_eq!(fader_db(0), None);
        assert_eq!(fader_db(1), Some(-74.0));
        assert_eq!(fader_db(13), Some(-50.0));
        assert_eq!(fader_db(14), Some(-49.0));
        assert_eq!(fader_db(43), Some(-20.0));
        assert_eq!(fader_db(44), Some(-19.5));
        assert_eq!(fader_db(63), Some(-10.0));
        assert_eq!(fader_db(64), Some(-9.75));
        assert_eq!(fader_db(103), Some(0.0));
        assert_eq!(fader_db(127), Some(6.0));
    }

    #[test]
    fn line_level_law() {
        assert_eq!(line_level_db(0), None);
        assert_eq!(line_level_db(1), Some(-96.0));
        assert_eq!(line_level_db(12), Some(-65.0));
        assert_eq!(line_level_db(13), Some(-64.0));
        assert_eq!(line_level_db(47), Some(-30.0));
        assert_eq!(line_level_db(87), Some(-10.0));
        assert_eq!(line_level_db(127), Some(0.0));
    }

    #[test]
    fn source_lists_have_device_ranges() {
        assert_eq!(line_out_sources(0).len(), 20);
        assert_eq!(optical_out_sources().len(), 16);
    }

    #[test]
    fn strip_allocation() {
        assert_eq!(allocate_strips(0, false), Some(vec![1]));
        assert_eq!(allocate_strips(0b0000_0001, false), Some(vec![2]));
        assert_eq!(allocate_strips(0b0000_0011, false), Some(vec![3]));
        assert_eq!(allocate_strips(0b0000_0001, true), Some(vec![3, 4]));
        assert_eq!(allocate_strips(0b0101_0101, true), None);
        assert_eq!(allocate_strips(0b0101_0101, false), Some(vec![2]));
        assert_eq!(allocate_strips(0xFF, false), None);
    }

    #[test]
    fn effect_labels() {
        assert_eq!(attack_label(57), "0.092 ms");
        assert_eq!(attack_label(283), "80.00 ms");
        assert_eq!(release_label(300), "999.0 ms");
        assert_eq!(ratio_label(120), "∞ : 1");
        assert_eq!(freq_label(4), "20.0 Hz");
        assert_eq!(freq_label(124), "20.0 kHz");
        assert_eq!(gain_label(180), "0.0 dB");
        assert_eq!(gain_label(360), "+18.0 dB");
        assert_eq!(amp_output_label(64), "−11.9 dB");
    }

    #[test]
    fn insert_detection() {
        let get = |id: u16, ch: u8| match (id, ch) {
            (id::CH_FX_INS_POST, 2) => 3,
            (id::CH_GTR_INS_PRE, 5) => 1,
            _ => 0,
        };
        assert_eq!(channel_insert(&get, 2), Insert::Strip { strip: 3, ins: false });
        assert_eq!(channel_insert(&get, 5), Insert::Amp { ins: true });
        assert_eq!(channel_insert(&get, 0), Insert::None);
        assert_eq!(used_strips(&get, &[]), 0b100);
        assert_eq!(amp_user(&get, &[]), Some(5));
    }

    #[test]
    fn channel_layout() {
        let adat = input_channels(0);
        assert_eq!(adat.len(), 24);
        assert_eq!(adat[8].ch, 8);
        assert_eq!(adat[16].ch, 18);
        let spdif = input_channels(3);
        assert_eq!(spdif.len(), 12);
        assert_eq!(spdif[8].ch, 16);
        assert_eq!(spdif[10].ch, 26);
    }
}
