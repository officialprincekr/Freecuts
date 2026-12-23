package com.freecuts.app.model;

import java.util.ArrayList;
import java.util.List;
import java.util.Collections;

/**
 * A single track in the timeline - holds multiple clips
 * CapCut-style multi-track timeline
 */
public class TimelineTrack {
    private String id;
    private String name;
    private TrackType type;  // VIDEO or AUDIO
    private List<VideoClip> clips;
    private boolean isLocked;
    private boolean isMuted;
    private int color;  // Track color for UI

    public enum TrackType {
        VIDEO, AUDIO
    }

    public TimelineTrack(String id, String name, TrackType type) {
        this.id = id;
        this.name = name;
        this.type = type;
        this.clips = new ArrayList<>();
        this.isLocked = false;
        this.isMuted = false;
        this.color = type == TrackType.VIDEO ? 0xFF6366F1 : 0xFF10B981;  // Indigo or Emerald
    }

    // Getters and setters
    public String getId() { return id; }
    public String getName() { return name; }
    public TrackType getType() { return type; }
    public List<VideoClip> getClips() { return Collections.unmodifiableList(clips); }
    public boolean isLocked() { return isLocked; }
    public void setLocked(boolean locked) { this.isLocked = locked; }
    public boolean isMuted() { return isMuted; }
    public void setMuted(boolean muted) { this.isMuted = muted; }
    public int getColor() { return color; }
    public void setColor(int color) { this.color = color; }

    // Clip management
    public void addClip(VideoClip clip) {
        clips.add(clip);
        // Sort by start time
        Collections.sort(clips, (c1, c2) -> Long.compare(c1.getStartTime(), c2.getStartTime()));
    }

    public boolean removeClip(String clipId) {
        return clips.removeIf(clip -> clip.getId().equals(clipId));
    }

    public VideoClip getClip(String clipId) {
        for (VideoClip clip : clips) {
            if (clip.getId().equals(clipId)) {
                return clip;
            }
        }
        return null;
    }

    public int getClipCount() { return clips.size(); }

    // Get total duration of track
    public long getTotalDuration() {
        long maxEnd = 0;
        for (VideoClip clip : clips) {
            long end = clip.getStartTime() + clip.getEffectiveDuration();
            if (end > maxEnd) maxEnd = end;
        }
        return maxEnd;
    }

    // Check if position overlaps with any clip
    public boolean overlaps(long startTime, long endTime, String excludeClipId) {
        for (VideoClip clip : clips) {
            if (clip.getId().equals(excludeClipId)) continue;
            long clipStart = clip.getStartTime();
            long clipEnd = clipStart + clip.getEffectiveDuration();
            if (startTime < clipEnd && endTime > clipStart) {
                return true;
            }
        }
        return false;
    }

    @Override
    public String toString() {
        return name + " (" + clips.size() + " clips)";
    }
}