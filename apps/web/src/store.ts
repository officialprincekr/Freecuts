import { create } from "zustand";
import { demoProject } from "./project";
import { timelineDuration, type Clip, type Project, type Track } from "./types";

export interface Selection {
  trackId: number;
  clipId: number;
}

interface EditorState {
  project: Project;
  playhead: number;
  playing: boolean;
  zoom: number; // pixels per frame
  selection: Selection | null;
  setProject: (project: Project) => void;
  setPlayhead: (frame: number) => void;
  step: (delta: number) => void;
  togglePlay: () => void;
  setPlaying: (playing: boolean) => void;
  setZoom: (zoom: number) => void;
  select: (selection: Selection | null) => void;
  updateClip: (trackId: number, clipId: number, patch: Partial<Clip>) => void;
  duration: () => number;
}

function patchTrack(tracks: Track[], trackId: number, clipId: number, patch: Partial<Clip>): Track[] {
  return tracks.map((track) => {
    if (track.id !== trackId) return track;
    return {
      ...track,
      clips: track.clips
        .map((clip) => (clip.id === clipId ? { ...clip, ...patch } : clip))
        .sort((a, b) => a.start - b.start || a.id - b.id),
    };
  });
}

export const useEditor = create<EditorState>((set, get) => ({
  project: demoProject(),
  playhead: 0,
  playing: false,
  zoom: 4,
  selection: null,
  setProject: (project) => set({ project, playhead: 0, selection: null }),
  setPlayhead: (frame) =>
    set({ playhead: Math.max(0, Math.min(Math.round(frame), get().duration())) }),
  step: (delta) => get().setPlayhead(get().playhead + delta),
  togglePlay: () => set({ playing: !get().playing }),
  setPlaying: (playing) => set({ playing }),
  setZoom: (zoom) => set({ zoom: Math.max(0.5, Math.min(40, zoom)) }),
  select: (selection) => set({ selection }),
  updateClip: (trackId, clipId, patch) =>
    set((state) => ({
      project: {
        ...state.project,
        timeline: {
          ...state.project.timeline,
          tracks: patchTrack(state.project.timeline.tracks, trackId, clipId, patch),
        },
      },
    })),
  duration: () => timelineDuration(get().project.timeline),
}));
