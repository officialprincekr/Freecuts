package com.freecuts.app.editor;

import android.content.Context;
import android.media.MediaMetadataRetriever;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;

import com.freecuts.app.model.Timeline;
import com.freecuts.app.model.TimelineTrack;
import com.freecuts.app.model.VideoClip;

import java.io.BufferedReader;
import java.io.File;
import java.io.InputStreamReader;
import java.util.ArrayList;
import java.util.List;

/**
 * Video Editor Core - Handles timeline, clips, tracks, and FFmpeg integration
 * CapCut-style video editing engine
 */
public class VideoEditor {
    private static final String TAG = "VideoEditor";
    private static final String FFMPEG_PATH = "/data/data/com.freecuts.app/files/ffmpeg";

    private Context context;
    private Timeline timeline;
    private String outputPath;
    private boolean isRendering = false;
    private ExportCallback callback;
    private Handler mainHandler = new Handler(Looper.getMainLooper());

    public VideoEditor(Context context) {
        this.context = context;
        this.timeline = new Timeline("Untitled Project");
    }

    // Timeline management
    public Timeline getTimeline() { return timeline; }
    public void setTimeline(Timeline timeline) { this.timeline = timeline; }

    // Add clip to track
    public boolean addClip(int trackIndex, VideoClip clip) {
        return timeline.addClip(trackIndex, clip);
    }

    // Remove clip
    public boolean removeClip(String clipId) {
        return timeline.removeClip(clipId);
    }

    // Trim clip
    public boolean trimClip(String clipId, long startTime, long endTime) {
        VideoClip clip = timeline.getClip(clipId);
        if (clip == null) return false;
        clip.setTrimStart(startTime);
        clip.setTrimEnd(endTime);
        return true;
    }

    // Move clip position
    public boolean moveClip(String clipId, long newPosition) {
        VideoClip clip = timeline.getClip(clipId);
        if (clip == null) return false;

        int trackIndex = timeline.getClipTrackIndex(clipId);
        if (trackIndex < 0) return false;

        TimelineTrack track = timeline.getTrack(trackIndex);
        // Check for overlaps (excluding this clip)
        long endTime = newPosition + clip.getEffectiveDuration();
        if (track.overlaps(newPosition, endTime, clipId)) {
            return false; // Overlap not allowed on same track
        }

        clip.setStartTime(newPosition);
        return true;
    }

    // Set clip speed
    public boolean setClipSpeed(String clipId, float speed) {
        VideoClip clip = timeline.getClip(clipId);
        if (clip == null) return false;
        clip.setSpeed(speed);
        return true;
    }

    // Set clip volume
    public boolean setClipVolume(String clipId, float volume) {
        VideoClip clip = timeline.getClip(clipId);
        if (clip == null) return false;
        clip.setVolume(volume);
        return true;
    }

    // Set clip filter
    public boolean setClipFilter(String clipId, String filter) {
        VideoClip clip = timeline.getClip(clipId);
        if (clip == null) return false;
        clip.setFilter(filter);
        return true;
    }

    // Add track
    public void addTrack(TimelineTrack track) {
        timeline.addTrack(track);
    }

    // Remove track
    public boolean removeTrack(int index) {
        return timeline.removeTrack(index);
    }

    // Get video duration from file
    public long getVideoDuration(String filePath) {
        MediaMetadataRetriever retriever = new MediaMetadataRetriever();
        try {
            retriever.setDataSource(filePath);
            String durationStr = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION);
            return Long.parseLong(durationStr);
        } catch (Exception e) {
            Log.e(TAG, "Failed to get duration: " + e.getMessage());
            return 0;
        } finally {
            retriever.release();
        }
    }

    // Get video dimensions
    public int[] getVideoDimensions(String filePath) {
        MediaMetadataRetriever retriever = new MediaMetadataRetriever();
        try {
            retriever.setDataSource(filePath);
            int width = Integer.parseInt(retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH));
            int height = Integer.parseInt(retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT));
            return new int[]{width, height};
        } catch (Exception e) {
            Log.e(TAG, "Failed to get dimensions: " + e.getMessage());
            return new int[]{1080, 1920};
        } finally {
            retriever.release();
        }
    }

    // Export video using FFmpeg
    public void exportVideo(String outputPath, ExportCallback callback) {
        this.outputPath = outputPath;
        this.callback = callback;
        isRendering = true;

        new Thread(() -> {
            try {
                String ffmpegCommand = buildFFmpegCommand();
                Log.d(TAG, "FFmpeg command: " + ffmpegCommand);

                ProcessBuilder pb = new ProcessBuilder("sh", "-c", ffmpegCommand);
                pb.redirectErrorStream(true);
                Process process = pb.start();

                BufferedReader reader = new BufferedReader(
                    new InputStreamReader(process.getInputStream()));
                String line;
                while ((line = reader.readLine()) != null) {
                    Log.d(TAG, "FFmpeg: " + line);
                    if (line.contains("time=")) {
                        String[] parts = line.split("time=");
                        if (parts.length > 1) {
                            String timeStr = parts[1].split(" ")[0];
                            long currentTime = parseTime(timeStr);
                            final long progress = currentTime;
                            mainHandler.post(() -> {
                                if (callback != null) callback.onProgress(progress);
                            });
                        }
                    }
                }

                int exitCode = process.waitFor();
                isRendering = false;

                mainHandler.post(() -> {
                    if (exitCode == 0) {
                        if (callback != null) callback.onComplete(outputPath);
                    } else {
                        if (callback != null) callback.onError("FFmpeg exited with code " + exitCode);
                    }
                });
            } catch (Exception e) {
                isRendering = false;
                Log.e(TAG, "Export failed: " + e.getMessage());
                mainHandler.post(() -> {
                    if (callback != null) callback.onError(e.getMessage());
                });
            }
        }).start();
    }

    // Build FFmpeg command from timeline
    private String buildFFmpegCommand() {
        StringBuilder sb = new StringBuilder();
        sb.append(FFMPEG_PATH).append(" -y ");

        List<String> inputs = new ArrayList<>();
        List<String> filterInputs = new ArrayList<>();
        int inputIndex = 0;

        // Collect all clips from all tracks
        List<VideoClip> allClips = new ArrayList<>();
        for (TimelineTrack track : timeline.getTracks()) {
            for (VideoClip clip : track.getClips()) {
                allClips.add(clip);
            }
        }

        // Add input for each clip
        for (VideoClip clip : allClips) {
            inputs.add("-i \"" + clip.getFilePath() + "\"");
            long startSec = clip.getTrimStart() / 1000.0;
            long endSec = clip.getTrimEnd() / 1000.0;
            filterInputs.add("[" + inputIndex + ":v]trim=start=" + startSec + ":end=" + endSec +
                ",setpts=PTS-STARTPTS[v" + inputIndex + "]");
            inputIndex++;
        }

        sb.append(String.join(" ", inputs));
        sb.append(" -filter_complex \"");

        // Concatenate all video
        for (int i = 0; i < inputIndex; i++) {
            sb.append("[v" + i + "]");
        }
        sb.append("concat=n=" + inputIndex + ":v=1:a=0[outv]\" ");
        sb.append("-map [outv] ");
        sb.append("-c:v libx264 -preset fast -crf 23 ");
        sb.append("-s ").append(timeline.getWidth()).append("x").append(timeline.getHeight()).append(" ");
        sb.append("-r ").append(timeline.getFps()).append(" ");
        sb.append("\" ").append(outputPath);

        return sb.toString();
    }

    private long parseTime(String timeStr) {
        try {
            String[] parts = timeStr.split(":");
            if (parts.length == 3) {
                long hours = Long.parseLong(parts[0]) * 3600000;
                long minutes = Long.parseLong(parts[1]) * 60000;
                long seconds = (long) (Double.parseDouble(parts[2]) * 1000);
                return hours + minutes + seconds;
            }
        } catch (Exception e) {
            Log.e(TAG, "Failed to parse time: " + timeStr);
        }
        return 0;
    }

    public boolean isRendering() { return isRendering; }

    public interface ExportCallback {
        void onProgress(long currentTimeMs);
        void onComplete(String outputPath);
        void onError(String error);
    }
}