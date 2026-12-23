//! freecuts-core — timeline model, commands, integer time domain, validation.
//!
//! Zero UI, zero FFmpeg. Reused by desktop, CLI (`freecuts render`) and web.
//!
//! Hard rules enforced here:
//! - integer time only: [`Frame`] counts at project fps, fps as exact [`Rational`]
//! - one command pipeline: every mutation is a [`Command`] with apply/undo
//! - validated edits: operations return typed [`DomainError`]s before touching state

pub mod arrange;
pub mod attachments;
pub mod audio;
pub mod color;
pub mod command;
pub mod commands;
pub mod compositing;
pub mod compound;
pub mod editing;
pub mod error;
pub mod export;
pub mod generator;
pub mod keyframe;
pub mod model;
pub mod paste;
pub mod presets;
pub mod project;
pub mod template;
pub mod text;
pub mod time;
pub mod viewport;

pub use arrange::{AlignClipsCmd, AlignTo, DistributeClipsCmd};
pub use attachments::{
    AudioStretchBackend, AudioStretchConfig, EditClipFrameMaskCmd, MotionTrackAttachment,
    MotionTrackTarget, MotionTrackerKind, OpticalFlowConfig, OpticalFlowMode,
    SetClipAdjustmentLayerCmd, SetClipAlphaMatteCmd, SetClipAudioStretchCmd, SetClipAudioStripCmd,
    SetClipBackgroundRemovalCmd, SetClipBlendModeCmd, SetClipChromaKeyCmd, SetClipColorGradeCmd,
    SetClipCompositeCmd, SetClipMasksCmd, SetClipMediaPathCmd, SetClipMotionTrackCmd,
    SetClipOpacityCmd, SetClipOpticalFlowCmd, SetClipRichTextCmd, SetClipSpeedRampCmd,
    SetClipStabilizationCmd, SetTrackAudioStripCmd, SetTrackHiddenCmd, SetTrackMuteCmd,
    StabilizationConfig, StabilizationCrop, StabilizationMode, TrackedBbox,
};
pub use audio::{
    AudioChannelStrip, AudioFades, Compressor, DeEsser, DuckingConfig, EqBand, HumRemoval, Limiter,
    LoudnessTarget, NoiseGate, apply_peak_limiter, ducking_gain, waveform_peaks,
};
pub use color::{
    ColorCurves, ColorGrade, ColorWheels, Hdr10Metadata, Histogram256, HslAdjust, Lut3d,
    WhiteBalance, compute_histogram,
};
pub use command::{Command, History};
pub use commands::{
    AddMarkerCmd, AddTrackCmd, InsertClipCmd, MoveClipCmd, RemoveClipCmd, RemoveKeyframeCmd,
    RemoveMarkerCmd, RemoveTrackCmd, RippleDeleteCmd, SetKeyframeCmd, SetTrackLockCmd,
    SplitClipCmd, TrimClipCmd,
};
pub use compositing::{
    BackgroundRemovalState, BlendMode, ChromaKey, ClipTransform, CompositeState,
    HairRefinementConfig, Mask, MaskShape, MaskStroke, MaskStrokeMode, PerFrameMaskEdit,
    despill_pixel,
};
pub use compound::CompoundClipsCmd;
pub use editing::{
    GroupClipsCmd, InsertEditCmd, NudgeClipCmd, OverwriteClipCmd, RippleEdge, RippleTrimCmd,
    RollTrimCmd, SetClipReverseCmd, SetClipSpeedCmd, SetFreezeFrameCmd, SlideTrimCmd, SlipTrimCmd,
    UngroupClipsCmd,
};
pub use error::DomainError;
pub use export::{
    Chapter, ExportCodec, ExportJob, ExportPreset, ExportQueue, ExportRange, HwEncoder, JobStatus,
    SubtitleMode, UploadTarget, resolve_encoder,
};
pub use generator::Generator;
pub use keyframe::{Animations, Curve, Interpolation, Keyframe};
pub use model::{
    Clip, ClipId, ClipSource, DEFAULT_SPEED_MILLI, MAX_SPEED_MILLI, MIN_SPEED_MILLI, Marker,
    NestedSequence, SequenceId, Timeline, Track, TrackId, TrackKind,
};
pub use paste::PasteClipsCmd;
pub use presets::{ColorLook, PresetPack, RemoteCatalog, RemotePack};
pub use project::{CURRENT_SCHEMA, Journal, Project};
pub use template::{
    GeneratorKind, MediaSlot, ProjectPreset, SafeZone, Template, Transition, TransitionKind,
};
pub use text::{
    CaptionCue, CaptionPreset, CaptionWord, GlyphSpan, RichText, SafeAreaGuide, TextEffects,
    export_ass, export_srt, export_vtt, import_srt_or_vtt,
};
pub use time::{Fps, Frame, Rational, Timestamp};
pub use viewport::{
    AdjustmentLayer, ShuttleState, SourceViewerRange, SpeedRamp, SpeedRampCurve, SpeedRampPoint,
    TimelineViewport, auto_bezier_tangents, eval_speed_ramp, snap_frame,
};
