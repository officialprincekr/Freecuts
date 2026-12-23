package com.freecuts.app.model;

import java.util.ArrayList;
import java.util.List;
import java.util.Collections;
import java.util.UUID;

/**
 * Timeline - holds all tracks and clips
 * CapCut-style multi-track timeline editor
 */
public class Timeline {
    private String id;
    private String name;
    private long duration;           // Total timeline duration in ms
    private int width;               // Video width (e.g., 1080)
    private int height;              // Video height (e.g., 1920 for 9:16)
    private int fps;                 // Frames per second
    private List<TimelineTrack> tracks;

    public Timeline(String name) {
        this.id = UUID.randomUUID().toString();
        this.name = name;
        this.duration = 0;
        this.width = 1080;
        this.height = 1920;  // 9:16 vertical (CapCut default)
        this.fps = 30;
        this.tracks = new ArrayList<>();

        // Add default tracks
        addTrack(new TimelineTrack("track_video_1", "Video 1", TimelineTrack.TrackType.VIDEO));
        addTrack(new TimelineTrack("track_audio_1", "Audio 1", TimelineTrack.TrackType.AUDIO));
    }

    // Getters and setters
    public String getId() { return id; }
    public String getName() { return name; }
    public void setName(String name) { this.name = name; }
    public long getDuration() { return duration; }
    public int getWidth() { return width; }
    public int getHeight() { return height; }
    public int getFps() { return fps; }
    public List<TimelineTrack> getTracks() { return Collections.unmodifiableList(tracks); }

    // Track management
    public void addTrack(TimelineTrack track) {
        tracks.add(track);
        recalculateDuration();
    }

    public boolean removeTrack(int index) {
        if (index < 0 || index >= tracks.size()) return false;
        tracks.remove(index);
        recalculateDuration();
        return true;
    }

    public TimelineTrack getTrack(int index) {
        if (index < 0 || index >= tracks.size()) return null;
        return tracks.get(index);
    }

    public int getTrackCount() { return tracks.size(); }

    // Get all video tracks
    public List<TimelineTrack> getVideoTracks() {
        List<TimelineTrack> videoTracks = new ArrayList<>();
        for (TimelineTrack track : tracks) {
            if (track.getType() == TimelineTrack.TrackType.VIDEO) {
                videoTracks.add(track);
            }
        }
        return videoTracks;
    }

    // Get all audio tracks
    public List<TimelineTrack> getAudioTracks() {
        List<TimelineTrack> audioTracks = new ArrayList<>();
        for (TimelineTrack track : tracks) {
            if (track.getType() == TimelineTrack.TrackType.AUDIO) {
                audioTracks.add(track);
            }
        }
        return audioTracks;
    }

    // Add clip to a specific track
    public boolean addClip(int trackIndex, VideoClip clip) {
        if (trackIndex < 0 || trackIndex >= tracks.size()) return false;
        tracks.get(trackIndex).addClip(clip);
        recalculateDuration();
        return true;
    }

    // Remove clip from any track
    public boolean removeClip(String clipId) {
        for (TimelineTrack track : tracks) {
            if (track.removeClip(clipId)) {
                recalculateDuration();
                return true;
            }
        }
        return false;
    }

    // Get clip by ID from any track
    public VideoClip getClip(String clipId) {
        for (TimelineTrack track : tracks) {
            VideoClip clip = track.getClip(clipId);
            if (clip != null) return clip;
        }
        return null;
    }

    // Get clip position (track index and clip)
    public int getClipTrackIndex(String clipId) {
        for (int i = 0; i < tracks.size(); i++) {
            if (tracks.get(i).getClip(clipId) != null) {
                return i;
            }
        }
        return -1;
    }

    // Recalculate total duration
    private void recalculateDuration() {
        long maxDuration = 0;
        for (TimelineTrack track : tracks) {
            long trackDuration = track.getTotalDuration();
            if (trackDuration > maxDuration) maxDuration = trackDuration;
        }
        this.duration = maxDuration;
    }

    // Get total duration of all clips on video tracks
    public long getVideoDuration() {
        long maxDuration = 0;
        for (TimelineTrack track : getVideoTracks()) {
            long trackDuration = track.getTotalDuration();
            if (trackDuration > maxDuration) maxDuration = trackDuration;
        }
        return maxDuration;
    }

    @Override
    public String toString() {
        return name + " (" + duration + "ms, " + tracks.size() + " tracks)";
    }
}