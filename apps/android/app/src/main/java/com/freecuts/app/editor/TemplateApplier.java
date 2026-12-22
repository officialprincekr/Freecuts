package com.freecuts.app.editor;

import android.util.Log;

import com.freecuts.app.model.Template;
import com.freecuts.app.ui.MainActivity;
import com.freecuts.app.ui.TimelineTrack;
import com.freecuts.app.ui.TrackItem;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.stream.Collectors;

public class TemplateApplier {
    private static final String TAG = "TemplateApplier";

    public void applyTemplate(Template template, Map<String, String> mediaAssignments, MainActivity activity) {
        Log.d(TAG, "Applying template: " + template.name);

        // Clear existing timeline
        activity.getTimelineTracks().clear();
        activity.history.clear();

        // Create tracks based on template slots
        List<TimelineTrack> tracks = createTracksFromTemplate(template);
        activity.getTimelineTracks().addAll(tracks);

        // Add media to appropriate tracks
        addMediaToTracks(template, mediaAssignments, activity);

        // Apply template effects
        applyTemplateEffects(template, activity);

        // Update UI
        activity.addMessage("assistant", "Applied template: " + template.name);
        activity.scrollChatToEnd();
    }

    private List<TimelineTrack> createTracksFromTemplate(Template template) {
        List<TimelineTrack> tracks = new ArrayList<>();

        // Create tracks in reverse order (bottom to top)
        for (int i = template.slots.size() - 1; i >= 0; i--) {
            String slotId = template.slots.get(i).id;
            TimelineTrack track = new TimelineTrack();
            track.setId(slotId);
            track.setName(slotId);
            track.setType(template.slots.get(i).type);
            tracks.add(track);
        }

        return tracks;
    }

    private void addMediaToTracks(Template template, Map<String, String> mediaAssignments, MainActivity activity) {
        for (String slotId : template.slots.stream().map(s -> s.id).collect(Collectors.toList())) {
            String mediaId = mediaAssignments.get(slotId);
            if (mediaId != null && !mediaId.isEmpty()) {
                // Create track item from media
                TrackItem item = new TrackItem();
                item.setId(mediaId);
                item.setDuration(template.duration);
                item.setSlotId(slotId);
                item.setType("video".equals(slotId) ? TrackItem.Type.VIDEO :
                               "audio".equals(slotId) ? TrackItem.Type.AUDIO : TrackItem.Type.TEXT);
                item.setName(mediaId);
                item.setStartTime(0);
                item.setEndTime(Integer.parseInt(template.duration));

                // Find the track and add item
                TimelineTrack track = activity.getTimelineTracks().stream()
                    .filter(t -> t.getId().equals(slotId))
                    .findFirst().orElse(null);
                if (track != null) {
                    track.getItems().add(item);
                    track.setSelectedItem(item);
                }
            }
        }
    }

    private void applyTemplateEffects(Template template, MainActivity activity) {
        // Apply transitions between clips
        for (int i = 0; i < activity.getTimelineTracks().size() - 1; i++) {
            TimelineTrack track = activity.getTimelineTracks().get(i);
            if (!track.getItems().isEmpty()) {
                // Add transition effect
                String transition = template.effects.length > 0 ? template.effects[0] : "fade";
                activity.applyTransition(track.getId(), transition, "2000");
            }
        }

        // Apply global filters
        if (template.effects.length > 1) {
            for (String effect : template.effects) {
                if (!effect.equals(template.effects[0])) {
                    activity.applyFilter(effect, "100");
                }
            }
        }

        // Apply colors
        activity.setTimelineColor(template.colors.primary, template.colors.secondary);
    }

    public Map<String, String> parseMediaAssignments(String assignmentsJson) {
        // Parse JSON like {"video-1": "media1", "text-1": "text1"}
        return new HashMap<>(); // Implement JSON parsing
    }
}