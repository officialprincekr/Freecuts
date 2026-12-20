//! freecuts-core — timeline model, commands, integer time domain, validation.
//!
//! Zero UI, zero FFmpeg. Reused by desktop, CLI (`freecuts render`) and web.
//!
//! Hard rules enforced here:
//! - integer time only: [`Frame`] counts at project fps, fps as exact [`Rational`]
//! - one command pipeline: every mutation is a [`Command`] with apply/undo
//! - validated edits: operations return typed [`DomainError`]s before touching state

pub mod command;
pub mod commands;
pub mod error;
pub mod keyframe;
pub mod model;
pub mod project;
pub mod time;

pub use command::{Command, History};
pub use commands::{
    AddMarkerCmd, AddTrackCmd, InsertClipCmd, MoveClipCmd, RemoveClipCmd, RemoveMarkerCmd,
    RemoveTrackCmd, RippleDeleteCmd, SetTrackLockCmd, SplitClipCmd, TrimClipCmd,
};
pub use error::DomainError;
pub use keyframe::{Animations, Curve, Interpolation, Keyframe};
pub use model::{Clip, ClipId, Marker, Timeline, Track, TrackId, TrackKind};
pub use project::{CURRENT_SCHEMA, Journal, Project};
pub use time::{Fps, Frame, Rational, Timestamp};
