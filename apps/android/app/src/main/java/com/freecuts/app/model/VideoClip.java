package com.freecuts.app.model;

import android.net.Uri;

/**
 * Represents a video clip on the timeline
 * CapCut-style clip with trim, speed, position
 */
public class VideoClip {
    private String id;
    private String filePath;
    private Uri fileUri;
    private String name;
    private long duration;           // Original duration in ms
    private long trimStart;          // Trim start in ms (0 = no trim)
    private long trimEnd;            // Trim end in ms (0 = full clip)
    private long startTime;          // Position on timeline in ms
    private float speed = 1.0f;      // Playback speed (0.5x to 2.0x)
    private float volume = 1.0f;     // Volume (0.0 to 2.0)
    private String filter;           // Filter name or null
    private boolean isVideo;         // true = video, false = audio

    public VideoClip(String id, String filePath, String name, long duration, boolean isVideo) {
        this.id = id;
        this.filePath = filePath;
        this.name = name;
        this.duration = duration;
        this.trimStart = 0;
        this.trimEnd = duration;     // Default: full clip
        this.startTime = 0;
        this.isVideo = isVideo;
    }

    // Getters and setters
    public String getId() { return id; }
    public String getFilePath() { return filePath; }
    public Uri getFileUri() { return fileUri; }
    public void setFileUri(Uri fileUri) { this.fileUri = fileUri; }
    public String getName() { return name; }
    public long getDuration() { return duration; }
    public long getTrimStart() { return trimStart; }
    public void setTrimStart(long trimStart) { this.trimStart = trimStart; }
    public long getTrimEnd() { return trimEnd; }
    public void setTrimEnd(long trimEnd) { this.trimEnd = trimEnd; }
    public long getStartTime() { return startTime; }
    public void setStartTime(long startTime) { this.startTime = startTime; }
    public long getEffectiveDuration() { return trimEnd - trimStart; }
    public float getSpeed() { return speed; }
    public void setSpeed(float speed) { this.speed = Math.max(0.1f, Math.min(4.0f, speed)); }
    public float getVolume() { return volume; }
    public void setVolume(float volume) { this.volume = Math.max(0.0f, Math.min(2.0f, volume)); }
    public String getFilter() { return filter; }
    public void setFilter(String filter) { this.filter = filter; }
    public boolean isVideo() { return isVideo; }

    @Override
    public String toString() {
        return name + " (" + getEffectiveDuration() + "ms)";
    }
}