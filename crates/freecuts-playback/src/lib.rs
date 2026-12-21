//! freecuts-playback - preview playback: decode pool, clock, and the wgpu
//! surface. Frames never live on the GC heap; they are uploaded to GPU/pool
//! buffers.
//!
//! Scaffold only: the playback loop lands once the render pipeline exposes
//! its frame sink. The clock below is the one piece both sides already agree on.

use freecuts_core::Fps;

/// Maps wall-clock time to the timeline frame currently on screen.
#[derive(Clone, Debug)]
pub struct PlaybackClock {
    fps: Fps,
    start_frame: i64,
}

impl PlaybackClock {
    pub fn new(fps: Fps, start_frame: i64) -> Self {
        PlaybackClock { fps, start_frame }
    }

    /// Timeline frame for `elapsed_secs` since playback started.
    pub fn frame_at(&self, elapsed_secs: f64) -> i64 {
        let r = self.fps.rational();
        let frames = (elapsed_secs.max(0.0) * r.num() as f64 / r.den() as f64).floor() as i64;
        self.start_frame + frames
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_maps_elapsed_seconds_to_frames() {
        let clock = PlaybackClock::new(Fps::FPS_30, 10);
        assert_eq!(clock.frame_at(0.0), 10);
        assert_eq!(clock.frame_at(1.0), 40);
        assert_eq!(clock.frame_at(0.5), 25);
        assert_eq!(clock.frame_at(-1.0), 10);
        let ntsc = PlaybackClock::new(Fps::FPS_29_97, 0);
        assert_eq!(ntsc.frame_at(1.0), 29);
    }
}
