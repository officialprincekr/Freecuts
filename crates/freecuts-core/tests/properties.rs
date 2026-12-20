//! Property-based hardening of the command pipeline.
//!
//! Invariants:
//! 1. After every successful command the timeline validates.
//! 2. Undoing the whole history in reverse restores the exact starting state.
//! 3. Redo after undo replays to the same state as before the undo.
//! 4. Project JSON round-trips are identity.

use freecuts_core::Project;
use freecuts_core::command::{Command, History};
use freecuts_core::commands::{
    AddMarkerCmd, InsertClipCmd, MoveClipCmd, RemoveClipCmd, RemoveMarkerCmd, RippleDeleteCmd,
    SplitClipCmd, TrimClipCmd,
};
use freecuts_core::editing::{
    GroupClipsCmd, NudgeClipCmd, OverwriteClipCmd, RippleEdge, RippleTrimCmd, SetClipReverseCmd,
    SetClipSpeedCmd, SetFreezeFrameCmd,
};
use freecuts_core::model::{Timeline, TrackKind};
use freecuts_core::time::Fps;
use proptest::prelude::*;

#[derive(Clone, Debug)]
enum Op {
    Insert { track: usize, name: u8, start: i64, dur: i64 },
    Remove { track: usize, idx: usize },
    Trim { track: usize, idx: usize, start: i64, dur: i64 },
    Move { track: usize, idx: usize, start: i64 },
    Split { track: usize, idx: usize, at: i64 },
    Ripple { track: usize, idx: usize, edge: bool, delta: i64 },
    RippleDelete { track: usize, idx: usize },
    Marker { frame: i64, remove: bool },
    Overwrite { track: usize, name: u8, start: i64, dur: i64 },
    Speed { track: usize, idx: usize, speed_milli: u32 },
    Nudge { track: usize, idx: usize, delta: i64 },
    Reverse { track: usize, idx: usize, on: bool },
    Freeze { track: usize, idx: usize, frame: i64 },
    Group { track: usize },
}

fn op_strategy() -> impl Strategy<Value = Op> {
    prop_oneof![
        (0usize..2, any::<u8>(), -5i64..80, 1i64..40)
            .prop_map(|(track, name, start, dur)| Op::Insert { track, name, start, dur }),
        (0usize..2, 0usize..4).prop_map(|(track, idx)| Op::Remove { track, idx }),
        (0usize..2, 0usize..4, -5i64..80, 0i64..40).prop_map(|(track, idx, start, dur)| Op::Trim {
            track,
            idx,
            start,
            dur
        }),
        (0usize..2, 0usize..4, -5i64..80).prop_map(|(track, idx, start)| Op::Move {
            track,
            idx,
            start
        }),
        (0usize..2, 0usize..4, -5i64..90).prop_map(|(track, idx, at)| Op::Split { track, idx, at }),
        (0usize..2, 0usize..4, any::<bool>(), -20i64..20)
            .prop_map(|(track, idx, edge, delta)| Op::Ripple { track, idx, edge, delta }),
        (0usize..2, 0usize..4).prop_map(|(track, idx)| Op::RippleDelete { track, idx }),
        (-5i64..60, any::<bool>()).prop_map(|(frame, remove)| Op::Marker { frame, remove }),
        (0usize..2, any::<u8>(), -5i64..80, 1i64..30)
            .prop_map(|(track, name, start, dur)| Op::Overwrite { track, name, start, dur }),
        (0usize..2, 0usize..4, prop_oneof![Just(500u32), Just(1000), Just(2000), Just(100)])
            .prop_map(|(track, idx, speed_milli)| Op::Speed { track, idx, speed_milli }),
        (0usize..2, 0usize..4, -15i64..15).prop_map(|(track, idx, delta)| Op::Nudge {
            track,
            idx,
            delta
        }),
        (0usize..2, 0usize..4, any::<bool>()).prop_map(|(track, idx, on)| Op::Reverse {
            track,
            idx,
            on
        }),
        (0usize..2, 0usize..4, 0i64..60).prop_map(|(track, idx, frame)| Op::Freeze {
            track,
            idx,
            frame
        }),
        (0usize..2).prop_map(|track| Op::Group { track }),
    ]
}

fn base_timeline() -> Timeline {
    let mut tl = Timeline::new(Fps::FPS_30);
    tl.add_track(TrackKind::Video, "V1");
    tl.add_track(TrackKind::Audio, "A1");
    tl
}

/// Builds and executes the command; returns whether it succeeded.
fn apply(op: Op, history: &mut History, tl: &mut Timeline) -> bool {
    let tracks = tl.tracks.iter().map(|t| t.id).collect::<Vec<_>>();
    let track_id = |i: usize| tracks[i.min(tracks.len() - 1)];
    let clip_id = |i: usize, idx: usize| {
        tl.track(tracks[i.min(tracks.len() - 1)]).and_then(|t| t.clips.get(idx)).map(|c| c.id)
    };
    let cmd: Option<Box<dyn Command>> = match op {
        Op::Insert { track, name, start, dur } => Some(Box::new(InsertClipCmd::new(
            track_id(track),
            format!("c{name}"),
            freecuts_core::Frame(start.max(0)),
            freecuts_core::Frame(dur.max(1)),
        ))),
        Op::Remove { track, idx } => clip_id(track, idx)
            .map(|id| Box::new(RemoveClipCmd::new(track_id(track), id)) as Box<dyn Command>),
        Op::Trim { track, idx, start, dur } => clip_id(track, idx).map(|id| {
            Box::new(TrimClipCmd::new(
                track_id(track),
                id,
                freecuts_core::Frame(start.max(0)),
                freecuts_core::Frame(dur),
            )) as Box<dyn Command>
        }),
        Op::Move { track, idx, start } => clip_id(track, idx).map(|id| {
            Box::new(MoveClipCmd::new(track_id(track), id, freecuts_core::Frame(start.max(0))))
                as Box<dyn Command>
        }),
        Op::Split { track, idx, at } => clip_id(track, idx).map(|id| {
            Box::new(SplitClipCmd::new(track_id(track), id, freecuts_core::Frame(at)))
                as Box<dyn Command>
        }),
        Op::Ripple { track, idx, edge, delta } => clip_id(track, idx).map(|id| {
            Box::new(RippleTrimCmd::new(
                track_id(track),
                id,
                if edge { RippleEdge::End } else { RippleEdge::Start },
                delta,
            )) as Box<dyn Command>
        }),
        Op::RippleDelete { track, idx } => clip_id(track, idx)
            .map(|id| Box::new(RippleDeleteCmd::new(track_id(track), id)) as Box<dyn Command>),
        Op::Overwrite { track, name, start, dur } => Some(Box::new(OverwriteClipCmd::new(
            track_id(track),
            format!("o{name}"),
            freecuts_core::Frame(start.max(0)),
            freecuts_core::Frame(dur.max(1)),
        ))),
        Op::Speed { track, idx, speed_milli } => clip_id(track, idx).map(|id| {
            Box::new(SetClipSpeedCmd::new(track_id(track), id, speed_milli)) as Box<dyn Command>
        }),
        Op::Nudge { track, idx, delta } => clip_id(track, idx)
            .map(|id| Box::new(NudgeClipCmd::new(track_id(track), id, delta)) as Box<dyn Command>),
        Op::Reverse { track, idx, on } => clip_id(track, idx).map(|id| {
            Box::new(SetClipReverseCmd::new(track_id(track), id, on)) as Box<dyn Command>
        }),
        Op::Freeze { track, idx, frame } => clip_id(track, idx).map(|id| {
            Box::new(SetFreezeFrameCmd::new(
                track_id(track),
                id,
                Some(freecuts_core::Frame(frame.max(0))),
            )) as Box<dyn Command>
        }),
        Op::Group { track } => {
            let tid = track_id(track);
            let pairs: Vec<(freecuts_core::TrackId, freecuts_core::ClipId)> = tl
                .track(tid)
                .map(|t| t.clips.iter().map(|c| (tid, c.id)).collect())
                .unwrap_or_default();
            if pairs.len() >= 2 { Some(Box::new(GroupClipsCmd::new(pairs))) } else { None }
        }
        Op::Marker { frame, remove } => {
            if remove {
                Some(Box::new(RemoveMarkerCmd::new(freecuts_core::Frame(frame.max(0)))))
            } else {
                Some(Box::new(AddMarkerCmd::new(freecuts_core::Frame(frame.max(0)), "m")))
            }
        }
    };
    match cmd {
        Some(cmd) => match history.execute(cmd, tl) {
            Ok(()) => {
                assert!(tl.validate().is_ok(), "timeline must validate after every success");
                true
            }
            Err(_) => false,
        },
        None => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn undo_all_restores_exact_state(ops in prop::collection::vec(op_strategy(), 0..40)) {
        let mut tl = base_timeline();
        let mut history = History::new();
        let initial_tracks = tl.tracks.clone();
        let initial_markers = tl.markers.clone();
        for op in ops {
            apply(op, &mut history, &mut tl);
        }
        while history.can_undo() {
            history.undo(&mut tl).unwrap().unwrap();
        }
        prop_assert_eq!(&tl.tracks, &initial_tracks);
        prop_assert_eq!(&tl.markers, &initial_markers);
    }

    #[test]
    fn redo_after_undo_returns_to_the_same_state(ops in prop::collection::vec(op_strategy(), 0..30)) {
        let mut tl = base_timeline();
        let mut history = History::new();
        for op in ops {
            apply(op, &mut history, &mut tl);
        }
        let before = (tl.tracks.clone(), tl.markers.clone());
        let mut undos = 0;
        while history.can_undo() {
            history.undo(&mut tl).unwrap().unwrap();
            undos += 1;
        }
        for _ in 0..undos {
            history.redo(&mut tl).unwrap().unwrap();
        }
        let summary = |tracks: &[freecuts_core::Track]| -> Vec<Vec<(u64, i64, i64)>> {
            tracks
                .iter()
                .map(|t| t.clips.iter().map(|c| (c.id.0, c.start.0, c.duration.0)).collect())
                .collect()
        };
        prop_assert_eq!(summary(&tl.tracks), summary(&before.0), "track state after redo differs");
        prop_assert_eq!(&tl.tracks, &before.0);
        prop_assert_eq!(&tl.markers, &before.1);
    }

    #[test]
    fn project_json_roundtrip_identity(ops in prop::collection::vec(op_strategy(), 0..25)) {
        let mut tl = base_timeline();
        let mut history = History::new();
        for op in ops {
            apply(op, &mut history, &mut tl);
        }
        let project = Project::new("prop", tl);
        let json = project.to_json().unwrap();
        let back = Project::from_json(&json).unwrap();
        prop_assert_eq!(project, back);
    }
}
