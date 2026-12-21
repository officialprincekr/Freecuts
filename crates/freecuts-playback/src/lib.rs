//! freecuts-playback - preview playback: decode pool, clock, and the wgpu
//! surface. Frames are decoded into plain buffers, ready to be uploaded to
//! GPU/pool textures by the host.
//!
//! The wgpu surface stays a host concern (no GPU in headless builds); the
//! decode pool and the clock are real and testable.

use freecuts_core::Fps;
use std::fmt;
use std::io::Read;
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};

/// Playback failures.
#[derive(Debug)]
pub enum PlaybackError {
    Io(std::io::Error),
    Ffmpeg { code: Option<i32>, stderr: String },
    BadFrameSize { expected: usize, got: usize },
}

impl fmt::Display for PlaybackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlaybackError::Io(e) => write!(f, "io error: {e}"),
            PlaybackError::Ffmpeg { code, stderr } => {
                write!(f, "ffmpeg failed ({code:?}): {stderr}")
            }
            PlaybackError::BadFrameSize { expected, got } => {
                write!(f, "decoded {got} bytes, expected a full frame of {expected}")
            }
        }
    }
}

impl std::error::Error for PlaybackError {}

impl From<std::io::Error> for PlaybackError {
    fn from(e: std::io::Error) -> Self {
        PlaybackError::Io(e)
    }
}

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

/// Streaming RGB24 decoder backed by an ffmpeg child process.
///
/// Frames are pulled on demand (`next_frame`), so memory stays bounded by the
/// caller's own buffering policy - the pool never holds the whole clip.
pub struct DecodePool {
    child: Child,
    stdout: ChildStdout,
    width: u32,
    height: u32,
}

impl DecodePool {
    /// Starts decoding `path` as RGB24, scaled to `width` x `height`.
    pub fn open(path: &Path, width: u32, height: u32) -> Result<Self, PlaybackError> {
        if width == 0 || height == 0 {
            return Err(PlaybackError::BadFrameSize { expected: 1, got: 0 });
        }
        let mut child = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(path)
            .args(["-an", "-vf"])
            .arg(format!("scale={width}:{height}"))
            .args(["-pix_fmt", "rgb24", "-f", "rawvideo", "pipe:1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let stdout = child.stdout.take().expect("stdout is piped");
        Ok(DecodePool { child, stdout, width, height })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Bytes in one RGB24 frame.
    pub fn frame_bytes(&self) -> usize {
        self.width as usize * self.height as usize * 3
    }

    /// Reads the next frame, or `None` at end of stream.
    pub fn next_frame(&mut self) -> Result<Option<Vec<u8>>, PlaybackError> {
        let mut frame = vec![0u8; self.frame_bytes()];
        let mut filled = 0;
        while filled < frame.len() {
            match self.stdout.read(&mut frame[filled..]) {
                Ok(0) => {
                    if filled == 0 {
                        return Ok(None);
                    }
                    return Err(PlaybackError::BadFrameSize { expected: frame.len(), got: filled });
                }
                Ok(n) => filled += n,
                Err(e) => return Err(e.into()),
            }
        }
        Ok(Some(frame))
    }

    /// Reads up to `count` frames - the decode pool's prefetch primitive.
    pub fn prefetch(&mut self, count: usize) -> Result<Vec<Vec<u8>>, PlaybackError> {
        let mut frames = Vec::with_capacity(count);
        for _ in 0..count {
            match self.next_frame()? {
                Some(frame) => frames.push(frame),
                None => break,
            }
        }
        Ok(frames)
    }
}

impl Drop for DecodePool {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ffmpeg_available() -> bool {
        Command::new("ffmpeg").arg("-version").output().map(|o| o.status.success()).unwrap_or(false)
    }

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

    #[test]
    fn decode_pool_streams_exact_frames_and_stops_at_eof() {
        if !ffmpeg_available() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("freecuts_playback_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("clip.mp4");
        let status = Command::new("ffmpeg")
            .args([
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=320x240:rate=10:duration=1",
            ])
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
            .arg(&clip)
            .status()
            .unwrap();
        assert!(status.success());

        let mut pool = DecodePool::open(&clip, 64, 48).unwrap();
        assert_eq!((pool.width(), pool.height()), (64, 48));
        assert_eq!(pool.frame_bytes(), 64 * 48 * 3);

        let first = pool.prefetch(3).unwrap();
        assert_eq!(first.len(), 3, "prefetch returns available frames");
        assert!(first.iter().all(|f| f.len() == pool.frame_bytes()));

        let mut total = first.len();
        while pool.next_frame().unwrap().is_some() {
            total += 1;
        }
        assert_eq!(total, 10, "1 s at 10 fps decodes to 10 frames");

        // Bad output size is a clean error, not a hang.
        assert!(DecodePool::open(&clip, 0, 48).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
