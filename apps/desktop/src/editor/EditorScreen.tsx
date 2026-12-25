import { useCallback, useEffect, useRef, useState } from "react";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { Icon } from "../icons";
import { mediaKind, pickFile, pickTextFile } from "../importMedia";
import { ClipPill, type DragMode } from "./ClipPill";
import { ExportSheet } from "./ExportSheet";
import { toast } from "../toast";
import {
  EditHistory,
  addAnimationPreset,
  addKeyframe,
  addCaptionClips,
  addStickerClip,
  addCollageClips,
  setClipTransform,
  addMediaClips,
  addTextClip,
  addTrack,
  deleteClip,
  deleteTrack,
  duplicateClip,
  detachAudio,
  fpsOf,
  rippleDeleteClip,
  keyframeCount,
  closeGap,
  moveTrack,
  pasteClip,
  setAudioStrip,
  setCanvasAspect,
  moveClipToTrack,
  renameClip,
  renameTrack,
  setClipTiming,
  setColorFilter,
  setComposite,
  setRichText,
  setSpeed,
  setSpeedRamp,
  toggleTrackFlag,
  setTransition,
  splitClip,
  totalFrames,
  setBrightness,
  setContrast,
  setSaturation,
  setVibrance,
  setTemperature,
  setRotation,
  setStabilize,
  setDucking,
  captureClipTemplate,
  applyClipTemplate,
  type ClipTemplate,
  type Clip,
  type ClipClipboard,
  type Project,
} from "./model";

interface Selection {
  trackId: number;
  clipId: number;
}

const DEFAULT_PX_PER_FRAME = 2;

const CLIP_TEMPLATES_KEY = "freecuts.clipTemplates.v1";

function loadClipTemplates(): ClipTemplate[] {
  try {
    const raw = localStorage.getItem(CLIP_TEMPLATES_KEY);
    const parsed = raw ? (JSON.parse(raw) as ClipTemplate[]) : [];
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

function saveClipTemplates(templates: ClipTemplate[]): void {
  try {
    localStorage.setItem(CLIP_TEMPLATES_KEY, JSON.stringify(templates));
  } catch {
    // Storage is optional.
  }
}

/** Extra timeline rendered (and kept mounted) on each side of the viewport. */
const TIMELINE_OVERSCAN_PX = 500;

/** Webview URL for an on-device media path (asset protocol inside Tauri). */
function assetSrc(path: string): string {
  const internals = (window as unknown as { __TAURI_INTERNALS__?: { convertFileSrc?: unknown } })
    .__TAURI_INTERNALS__;
  if (internals && typeof internals.convertFileSrc === "function") return convertFileSrc(path);
  return path;
}

export function EditorScreen({
  project,
  onChange,
  onClose,
  onSave,
  canSave,
  projectPath,
}: {
  project: Project;
  onChange: (next: Project) => void;
  onClose: () => void;
  onSave: () => void;
  canSave: boolean;
  projectPath: string;
}) {
  const [selection, setSelection] = useState<Selection | null>(null);
  const [playhead, setPlayhead] = useState(0);
  // During playback the playhead is driven imperatively (scroll + timecode)
  // so React does not re-render the whole timeline every frame.
  const liveFrame = useRef(0);
  const timecodeRef = useRef<HTMLSpanElement>(null);
  const [playing, setPlaying] = useState(false);
  /** Repeat playback at the end of the timeline (off = stop at the end). */
  const [loopPlayback, setLoopPlayback] = useState(true);
  const [pxPerFrame, setPxPerFrame] = useState(DEFAULT_PX_PER_FRAME);
  const initialSheet = import.meta.env.DEV
    ? new URLSearchParams(window.location.search).get("sheet")
    : null;
  const [showExport, setShowExport] = useState(
    initialSheet === "export" || initialSheet === "export-result",
  );
  // A project with no visual media opens the picker straight away, so
  // adding a video is the first thing offered (CapCut's new-project flow).
  const [mediaOpen, setMediaOpen] = useState(
    initialSheet === "media" ||
      !project.timeline.tracks.some(
        (t) =>
          t.kind === "Video" &&
          t.clips.some((c) => c.media_path || (c as { generator?: unknown }).generator),
      ),
  );
  const [mediaItems, setMediaItems] = useState<{ path: string; name: string; size: number }[]>([]);
  const [mediaPicked, setMediaPicked] = useState<Set<string>>(new Set());
  const [mediaTab, setMediaTab] = useState<"videos" | "photos" | "audio">("videos");
  const [collageSheet, setCollageSheet] = useState(false);
  const [collageLayout, setCollageLayout] = useState<2 | 3 | 4>(4);
  const [collagePicked, setCollagePicked] = useState<Set<string>>(new Set());
  const [mediaBannerDismissed, setMediaBannerDismissed] = useState(false);
  const [thumbs, setThumbs] = useState<Record<string, string>>({});
  const [textSheet, setTextSheet] = useState(false);
  const [textSheetTab, setTextSheetTab] = useState<"style" | "animate" | "look">("style");
  const [stylePreviews, setStylePreviews] = useState<Record<string, Record<string, unknown>>>({});
  const [maskSheet, setMaskSheet] = useState(false);
  const [transitionSheet, setTransitionSheet] = useState(false);
  const [audioSheet, setAudioSheet] = useState(false);
  const [clipTemplates, setClipTemplates] = useState<ClipTemplate[]>(loadClipTemplates);
  const [templateName, setTemplateName] = useState("");
  const [showAdjust, setShowAdjust] = useState(false);
  const [mediaLibrarySheet, setMediaLibrarySheet] = useState(false);
  const [libraryMedia, setLibraryMedia] = useState<{ path: string; name: string; size: number }[]>([]);
  const [libraryRenaming, setLibraryRenaming] = useState<{ path: string; name: string } | null>(null);
  const [captionsSheet, setCaptionsSheet] = useState(false);
  const [stickersSheet, setStickersSheet] = useState(false);
  const [animateSheet, setAnimateSheet] = useState(false);
  const [speedSheet, setSpeedSheet] = useState(false);
  const [filtersSheet, setFiltersSheet] = useState(false);
  const [aspectSheet, setAspectSheet] = useState(false);
  const [projectSheet, setProjectSheet] = useState(false);
  const [clipSheet, setClipSheet] = useState(false);
  const [trackSheet, setTrackSheet] = useState<number | null>(null);
  /** Clip context menu opened by a long press. */
  const [clipMenu, setClipMenu] = useState<{ trackId: number; clipId: number } | null>(null);
  const [clipboard, setClipboard] = useState<ClipClipboard | null>(null);
  const [stickers, setStickers] = useState<
    { file: string; asset_url: string; preview_path: string | null }[]
  >([]);
  const [captionsText, setCaptionsText] = useState(
    "1\n00:00:01,000 --> 00:00:02,500\nHello world\n\n2\n00:00:03,000 --> 00:00:04,000\nSecond line\n",
  );
  const [textContent, setTextContent] = useState("");
  const [toolPanel, setToolPanel] = useState<string | null>(null);
  const [catalog, setCatalog] = useState<Record<string, string[]>>({});
  /** Looping text-animation preview in the Text sheet's Animate tab. */
  const [animPreview, setAnimPreview] = useState<{
    name: string;
    states: { opacity: number; scale: number; offset: [number, number]; visible_chars: number | null; rotation_deg: number }[];
  } | null>(null);
  const [animPreviewFrame, setAnimPreviewFrame] = useState(0);
  const animRafRef = useRef(0);
  /** Filler-word scan result in the Captions sheet. */
  const [fillerNote, setFillerNote] = useState("");
  const [textDraft, setTextDraft] = useState("Title");
  const history = useRef(new EditHistory());
  const [, setHistoryTick] = useState(0);
  const scrollRef = useRef<HTMLDivElement>(null);
  const videoRef = useRef<HTMLVideoElement>(null);
  // Latest-value refs so the memoized clip-pill callbacks never change
  // identity (a new callback would re-render every pill).
  const pxRef = useRef(pxPerFrame);
  pxRef.current = pxPerFrame;
  const playheadRef = useRef(0);
  playheadRef.current = playhead;
  const loopRef = useRef(loopPlayback);
  loopRef.current = loopPlayback;
  // The visible slice of the timeline. Only clips near it are rendered:
  // the layout cost of a timeline scales with the mounted pills, so a
  // 1000-clip project would otherwise pay ~200 ms per layout pass.
  const [view, setView] = useState({ left: 0, width: 0 });
  const syncWindow = () => {
    const el = scrollRef.current;
    if (!el) return;
    const left = el.scrollLeft;
    const width = el.clientWidth;
    setView((v) =>
      v.width === width && Math.abs(v.left - left) <= TIMELINE_OVERSCAN_PX
        ? v
        : { left, width },
    );
  };

  // ---- back navigation + sheet focus ----
  // The editor owns one history entry: back closes the open sheet first,
  // then leaves the editor, matching the system back gesture. Sheets reuse
  // that entry and re-arm it, so the stack never grows.
  const anySheet =
    showExport ||
    mediaOpen ||
    textSheet ||
    maskSheet ||
    transitionSheet ||
    audioSheet ||
    showAdjust ||
    mediaLibrarySheet ||
    captionsSheet ||
    stickersSheet ||
    animateSheet ||
    speedSheet ||
    filtersSheet ||
    aspectSheet ||
    projectSheet ||
    clipSheet ||
    trackSheet !== null ||
    clipMenu !== null ||
    collageSheet ||
    toolPanel !== null;
  const anySheetRef = useRef(anySheet);
  anySheetRef.current = anySheet;
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  const closeSheets = () => {
    setShowExport(false);
    setMediaOpen(false);
    setTextSheet(false);
    setMaskSheet(false);
    setTransitionSheet(false);
    setAudioSheet(false);
    setShowAdjust(false);
    setMediaLibrarySheet(false);
    setCaptionsSheet(false);
    setStickersSheet(false);
    setAnimateSheet(false);
    setSpeedSheet(false);
    setFiltersSheet(false);
    setAspectSheet(false);
    setProjectSheet(false);
    setClipSheet(false);
    setTrackSheet(null);
    setClipMenu(null);
    setCollageSheet(false);
    setToolPanel(null);
  };

  // Shared sheet header: title on the left, explicit close on the right
  // (backdrop, swipe, Escape and the system back button do the same).
  const SheetHeader = ({ title, icon }: { title: string; icon?: string }) => (
    <div className="sheet-head">
      <strong>
        {icon && <Icon name={icon} size={16} />} {title}
      </strong>
      <button type="button" className="icon-btn" aria-label="Close sheet" onClick={closeSheets}>
        <Icon name="close" size={16} />
      </button>
    </div>
  );

  useEffect(() => {
    const base = window.history.state;
    window.history.pushState({ freecuts: "editor" }, "");
    const onPop = () => {
      if (anySheetRef.current) {
        closeSheets();
        window.history.pushState({ freecuts: "editor" }, ""); // re-arm for the next back
        return;
      }
      onCloseRef.current();
    };
    window.addEventListener("popstate", onPop);
    return () => {
      window.removeEventListener("popstate", onPop);
      // Closed in-app: restore the entry this screen replaced so a dead
      // history entry is not left behind.
      if (window.history.state?.freecuts === "editor") window.history.replaceState(base, "");
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Move focus into the sheet when it opens, keep Tab inside it, return
  // focus to the opener on close, and close on Escape.
  useEffect(() => {
    if (!anySheet) return;
    const opener = document.activeElement as HTMLElement | null;
    const sheet = document.querySelector<HTMLElement>(".sheet");
    if (sheet) {
      sheet.tabIndex = -1;
      sheet.focus();
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        closeSheets();
        return;
      }
      if (e.key !== "Tab" || !sheet) return;
      const focusables = [
        ...sheet.querySelectorAll<HTMLElement>(
          'button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])',
        ),
      ].filter((el) => !el.hasAttribute("disabled") && el.offsetParent !== null);
      if (focusables.length === 0) return;
      const first = focusables[0];
      const last = focusables[focusables.length - 1];
      if (e.shiftKey && (document.activeElement === first || document.activeElement === sheet)) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      opener?.focus?.();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [anySheet]);

  // Desktop keyboard shortcuts for the core edit actions. Sheets take over
  // the keyboard while open (Escape closes them), and text fields keep their
  // native keys.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (anySheetRef.current) return;
      const target = e.target as HTMLElement | null;
      if (target?.closest?.("input, textarea, select, [contenteditable=true]")) return;
      if (e.key === " ") {
        // A focused button keeps Space for its own activation (Enter also
        // works); anywhere else Space plays/pauses.
        if (target?.closest?.("button, a")) return;
        e.preventDefault();
        setPlaying((v) => !v);
      } else if ((e.key === "Delete" || e.key === "Backspace") && selection) {
        e.preventDefault();
        apply((p) => deleteClip(p, selection.trackId, selection.clipId));
        setSelection(null);
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") {
        e.preventDefault();
        if (e.shiftKey) redo();
        else undo();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  // The editor takes focus on open so keyboard scrolling and the editor
  // shortcuts land inside it; closing returns focus to the opener (App).
  useEffect(() => {
    scrollRef.current?.focus();
  }, []);

  // Swipe the sheet down (from its header) to dismiss it, like a native
  // bottom sheet. Applies to every sheet through delegation.
  useEffect(() => {
    if (!anySheet) return;
    let sheet: HTMLElement | null = null;
    let startY = 0;
    let dy = 0;
    const onDown = (e: PointerEvent) => {
      const target = e.target as HTMLElement;
      if (target.closest?.("button, input, textarea, select, a")) return;
      const candidate = target.closest?.<HTMLElement>(".sheet");
      if (!candidate) return;
      const rect = candidate.getBoundingClientRect();
      if (e.clientY - rect.top > 56) return; // header area only
      sheet = candidate;
      startY = e.clientY;
      dy = 0;
      sheet.style.transition = "none";
    };
    const onMove = (e: PointerEvent) => {
      if (!sheet) return;
      dy = Math.max(0, e.clientY - startY);
      sheet.style.transform = `translateY(${dy}px)`;
      sheet.style.opacity = String(Math.max(0.5, 1 - dy / 400));
    };
    const onUp = () => {
      if (!sheet) return;
      const el = sheet;
      sheet = null;
      el.style.transition = "transform 0.18s ease, opacity 0.18s ease";
      if (dy > 90) {
        el.style.transform = "translateY(110%)";
        el.style.opacity = "0";
        window.setTimeout(closeSheets, 170);
      } else {
        el.style.transform = "";
        el.style.opacity = "";
      }
    };
    document.addEventListener("pointerdown", onDown);
    document.addEventListener("pointermove", onMove);
    document.addEventListener("pointerup", onUp);
    document.addEventListener("pointercancel", onUp);
    return () => {
      document.removeEventListener("pointerdown", onDown);
      document.removeEventListener("pointermove", onMove);
      document.removeEventListener("pointerup", onUp);
      document.removeEventListener("pointercancel", onUp);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [anySheet]);

  // Resolve each text style once so the picker can show its real look.
  useEffect(() => {
    if (!textSheet || Object.keys(stylePreviews).length > 0) return;
    for (const style of catalog["text_styles"] ?? []) {
      invoke<string>("apply_text_style", {
        richTextJson: JSON.stringify({ content: "Aa" }),
        style,
      })
        .then((json) => {
          const parsed = JSON.parse(json) as Record<string, unknown>;
          setStylePreviews((prev) => ({ ...prev, [style]: parsed }));
        })
        .catch(() => {});
    }
  }, [textSheet, catalog, stylePreviews]);

  const fps = fpsOf(project.timeline);
  const total = totalFrames(project);
  const totalRef = useRef(total);
  totalRef.current = total;
  // Frame range currently in (or near) the viewport, for clip virtualization.
  const visStart = (view.left - TIMELINE_OVERSCAN_PX) / pxPerFrame;
  const visEnd = (view.left + view.width + TIMELINE_OVERSCAN_PX) / pxPerFrame;
  const selected =
    selection &&
    project.timeline.tracks
      .find((t) => t.id === selection.trackId)
      ?.clips.find((c) => c.id === selection.clipId);

  // Select the clip under the playhead (the root Edit/Adjust actions).
  const selectClipAtPlayhead = () => {
    for (const track of project.timeline.tracks) {
      const clip = track.clips.find((c) => playhead >= c.start && playhead < c.start + c.duration);
      if (clip) {
        setSelection({ trackId: track.id, clipId: clip.id });
        return true;
      }
    }
    return false;
  };

  // The preview shows the selected clip's media, else whatever media sits
  // under the playhead.
  const clipAtPlayhead = project.timeline.tracks
    .flatMap((t) => t.clips)
    .find((c) => c.media_path && playhead >= c.start && playhead < c.start + c.duration);
  const mediaPath = ((selected?.media_path ?? clipAtPlayhead?.media_path) as string | undefined) ?? null;
  const mediaSrc = mediaPath ? assetSrc(mediaPath) : null;
  const previewClip = selected ?? clipAtPlayhead;
  const previewFilter = (() => {
    if (!previewClip) return undefined;
    const sat = (previewClip.saturation ?? 1) * (1 + (previewClip.vibrance ?? 0) * 0.5);
    const base = `brightness(${1 + (previewClip.brightness ?? 0)}) contrast(${previewClip.contrast ?? 1}) saturate(${sat})`;
    const temp = previewClip.temperature ?? 0;
    if (temp > 0) return `${base} sepia(${temp * 0.35})`;
    if (temp < 0) return `${base} hue-rotate(${temp * 12}deg)`;
    return base;
  })();
  const previewTransform = previewClip?.stabilize ? "scale(1.08)" : undefined;

  // Follow the playhead in the preview player.
  useEffect(() => {
    const v = videoRef.current;
    if (!v) return;
    const target = playhead / Math.max(1, fps);
    if (Math.abs(v.currentTime - target) > 0.25) v.currentTime = target;
  }, [playhead, fps, mediaSrc]);

  useEffect(() => {
    const v = videoRef.current;
    if (!v) return;
    if (playing) void v.play().catch(() => {});
    else v.pause();
  }, [playing, mediaSrc]);

  // Real preview clock: advances one frame at the project rate.
  // Time-driven preview clock: advances from elapsed wall time on the next
  // animation frame, so it stays exact at any project rate (24..240+ fps)
  // and never drifts like a fixed setInterval would.
  useEffect(() => {
    if (!playing) return;
    const base = playhead;
    const t0 = performance.now();
    let raf = 0;
    const tick = (now: number) => {
      const advanced = Math.floor(((now - t0) / 1000) * fps);
      const raw = base + advanced;
      if (loopRef.current || total <= 0) {
        const wrapped = total > 0 ? raw % total : raw;
        liveFrame.current = wrapped;
        if (scrollRef.current) scrollRef.current.scrollLeft = wrapped * pxPerFrame;
        if (timecodeRef.current) {
          timecodeRef.current.textContent = `${timeLabel(wrapped)} / ${timeLabel(total)}`;
        }
        raf = requestAnimationFrame(tick);
      } else if (raw >= total) {
        // Repeat off: stop at the end.
        liveFrame.current = total;
        if (scrollRef.current) scrollRef.current.scrollLeft = total * pxPerFrame;
        if (timecodeRef.current) {
          timecodeRef.current.textContent = `${timeLabel(total)} / ${timeLabel(total)}`;
        }
        setPlayhead(total);
        setPlaying(false);
      } else {
        liveFrame.current = raw;
        if (scrollRef.current) scrollRef.current.scrollLeft = raw * pxPerFrame;
        if (timecodeRef.current) {
          timecodeRef.current.textContent = `${timeLabel(raw)} / ${timeLabel(total)}`;
        }
        raf = requestAnimationFrame(tick);
      }
    };
    raf = requestAnimationFrame(tick);
    return () => {
      cancelAnimationFrame(raf);
      setPlayhead(liveFrame.current); // commit once on pause
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [playing, fps, total, pxPerFrame]);

  // Keep the playhead under the center after zooming.
  useEffect(() => {
    if (scrollRef.current) scrollRef.current.scrollLeft = playhead * pxPerFrame;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pxPerFrame]);

  // Prime the virtual window and follow viewport resizes.
  useEffect(() => {
    syncWindow();
    const el = scrollRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(syncWindow);
    ro.observe(el);
    return () => ro.disconnect();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Dev preview: ?sheet=text|mask opens that sheet on a suitable clip.
  useEffect(() => {
    if (!import.meta.env.DEV) return;
    const which = new URLSearchParams(window.location.search).get("sheet");
    if (which === "text") {
      const track = project.timeline.tracks.find((t) => t.kind === "Text" && t.clips.length > 0);
      if (track) {
        setSelection({ trackId: track.id, clipId: track.clips[0].id });
        setTextContent(track.clips[0].rich_text?.content ?? track.clips[0].name);
        setTextSheet(true);
      }
    } else if (which === "clip") {
      const track = project.timeline.tracks.find((t) => t.kind === "Video" && t.clips.length > 0);
      if (track) {
        setSelection({ trackId: track.id, clipId: track.clips[0].id });
        setClipSheet(true);
      }
    } else if (which === "project") {
      setProjectSheet(true);
    } else if (which === "aspect") {
      setAspectSheet(true);
    } else if (which === "select") {
      const track = project.timeline.tracks.find((t) => t.kind === "Video" && t.clips.length > 0);
      if (track) setSelection({ trackId: track.id, clipId: track.clips[0].id });
    } else if (which === "filters") {
      const track = project.timeline.tracks.find((t) => t.kind === "Video" && t.clips.length > 0);
      if (track) {
        setSelection({ trackId: track.id, clipId: track.clips[0].id });
        setFiltersSheet(true);
      }
    } else if (which === "speed") {
      const track = project.timeline.tracks.find((t) => t.kind === "Video" && t.clips.length > 0);
      if (track) {
        setSelection({ trackId: track.id, clipId: track.clips[0].id });
        setSpeedSheet(true);
      }
    } else if (which === "animate") {
      const track = project.timeline.tracks.find((t) => t.kind === "Video" && t.clips.length > 0);
      if (track) {
        setSelection({ trackId: track.id, clipId: track.clips[0].id });
        setAnimateSheet(true);
      }
    } else if (which === "stickers") {
      void openStickers();
    } else if (which === "captions") {
      setCaptionsSheet(true);
    } else if (which === "audio") {
      const track = project.timeline.tracks.find((t) => t.kind === "Audio" && t.clips.length > 0);
      if (track) {
        setSelection({ trackId: track.id, clipId: track.clips[0].id });
        setAudioSheet(true);
      }
    } else if (which === "transition") {
      const track = project.timeline.tracks.find((t) => t.kind === "Video" && t.clips.length > 1);
      if (track) {
        setSelection({ trackId: track.id, clipId: track.clips[1].id });
        setTransitionSheet(true);
      }
    } else if (which === "mask") {
      const track = project.timeline.tracks.find((t) => t.kind === "Video" && t.clips.length > 0);
      if (track) {
        setSelection({ trackId: track.id, clipId: track.clips[0].id });
        setMaskSheet(true);
      }
    }
  }, []);

  const openStickers = async () => {
    setStickersSheet(true);
    try {
      const res = await fetch("./catalog/manifest.json");
      const manifest = (await res.json()) as {
        items: { category: string; file: string; asset_url: string; preview_path: string | null }[];
      };
      setStickers(manifest.items.filter((i) => i.category === "stickers-shapes"));
    } catch {
      setStickers([]);
    }
  };

  const addSticker = async (sticker: { file: string; asset_url: string }) => {
    try {
      const res = await fetch(sticker.asset_url);
      const bytes = new Uint8Array(await res.arrayBuffer());
      let binary = "";
      for (let i = 0; i < bytes.length; i += 0x8000) {
        binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
      }
      const path = await invoke<string>("import_media", {
        name: sticker.file,
        dataBase64: btoa(binary),
      });
      onChange(addStickerClip(project, sticker.file, path, playhead));
      setStickersSheet(false);
    } catch {
      // Keep the sheet open; the button stays usable.
    }
  };

  const refreshMedia = async () => {
    try {
      const json = await invoke<string>("list_media");
      const parsed: unknown = JSON.parse(json);
      const items = Array.isArray(parsed)
        ? (parsed as { path: string; name: string; size: number }[])
        : [];
      setMediaItems(items);
      // Fetch thumbnails lazily; failures keep the kind icon.
      for (const item of items) {
        invoke<string>("media_thumbnail", { path: item.path })
          .then((thumb) => {
            if (thumb) {
              setThumbs((prev) => (prev[item.path] ? prev : { ...prev, [item.path]: thumb }));
            }
          })
          .catch(() => {});
      }
    } catch {
      setMediaItems([]);
    }
  };

  const refreshLibraryMedia = async () => {
    try {
      const json = await invoke<string>("list_media");
      const parsed: unknown = JSON.parse(json);
      const items = Array.isArray(parsed)
        ? (parsed as { path: string; name: string; size: number }[])
        : [];
      setLibraryMedia(items);
      for (const item of items) {
        invoke<string>("media_thumbnail", { path: item.path })
          .then((thumb) => {
            if (thumb) {
              setThumbs((prev) => (prev[item.path] ? prev : { ...prev, [item.path]: thumb }));
            }
          })
          .catch(() => {});
      }
    } catch {
      setLibraryMedia([]);
    }
  };

  /** Importing state for the media picker (large files stream in chunks). */
  const [importingMedia, setImportingMedia] = useState(false);
  const importMedia = (accept = "video/*,audio/*,image/*") => {
    setImportingMedia(true);
    void pickFile(accept)
      .then((picked) => {
        if (picked) void refreshMedia();
      })
      .catch((e) => toast(`Import failed: ${e instanceof Error ? e.message : String(e)}`))
      .finally(() => setImportingMedia(false));
  };

  useEffect(() => {
    if (mediaOpen || collageSheet) void refreshMedia();
  }, [mediaOpen, collageSheet]);

  // One frame per media path, shared by the media sheet and the timeline
  // pills. Failures are cached as empty so a path is only tried once.
  const thumbPendingRef = useRef(new Set<string>());
  useEffect(() => {
    const paths = new Set<string>();
    for (const track of project.timeline.tracks) {
      for (const clip of track.clips) {
        const path = clip.media_path;
        if (typeof path === "string" && path) paths.add(path);
      }
    }
    for (const path of paths) {
      if (path in thumbs || thumbPendingRef.current.has(path)) continue;
      thumbPendingRef.current.add(path);
      invoke<string>("media_thumbnail", { path })
        .then((thumb) => {
          setThumbs((prev) => (path in prev ? prev : { ...prev, [path]: thumb }));
        })
        .catch(() => {
          setThumbs((prev) => (path in prev ? prev : { ...prev, [path]: "" }));
        })
        .finally(() => thumbPendingRef.current.delete(path));
    }
  }, [project, thumbs]);

  // Catalog items load lazily, only when an editing sheet that lists them
  // actually opens (the landing page never preloads them).
  const needsCatalog =
    textSheet || filtersSheet || transitionSheet || stickersSheet || animateSheet;
  useEffect(() => {
    if (!needsCatalog || Object.keys(catalog).length > 0) return;
    invoke<string>("ai_catalog")
      .then((json) => setCatalog(JSON.parse(json) as Record<string, string[]>))
      .catch(() => setCatalog({}));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [needsCatalog]);

  // Sample a text animation over one loop so the Animate tab can show it.
  const startAnimPreview = async (name: string) => {
    const states = [];
    for (let frame = 0; frame <= 60; frame += 2) {
      const json = await invoke<string>("sample_text_animation", {
        name,
        frame,
        duration: 60,
        charCount: "FreeCuts".length,
      });
      states.push(JSON.parse(json));
    }
    setAnimPreview({ name, states });
  };

  // Loop the sampled animation in real time while the preview is shown.
  useEffect(() => {
    if (!animPreview) return;
    const started = performance.now();
    const loop = (now: number) => {
      const t = ((now - started) % 2200) / 2200;
      setAnimPreviewFrame(
        Math.min(animPreview.states.length - 1, Math.floor(t * animPreview.states.length)),
      );
      animRafRef.current = requestAnimationFrame(loop);
    };
    animRafRef.current = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(animRafRef.current);
  }, [animPreview]);

  const apply = (op: (p: Project) => Project | null) => {
    const next = op(project);
    if (!next) return;
    history.current.push(project);
    setHistoryTick((t) => t + 1);
    onChange(next);
  };
  const applyRef = useRef(apply);
  applyRef.current = apply;

  const undo = () => {
    const prev = history.current.undo(project);
    if (prev) {
      setHistoryTick((t) => t + 1);
      onChange(prev);
    }
  };

  const redo = () => {
    const next = history.current.redo(project);
    if (next) {
      setHistoryTick((t) => t + 1);
      onChange(next);
    }
  };

  const timeLabel = (frame: number) => {
    const secs = frame / Math.max(1, fps);
    const m = Math.floor(secs / 60);
    const s = Math.floor(secs % 60);
    return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  };

  const onScroll = () => {
    const el = scrollRef.current;
    if (!el) return;
    const frame = Math.round(el.scrollLeft / pxPerFrame);
    if (playing) {
      liveFrame.current = frame;
    } else {
      setPlayhead(frame);
    }
    // Re-render only when the virtual window drifted past the overscan.
    syncWindow();
  };

  const seek = useCallback((frame: number) => {
    const clamped = Math.max(0, Math.min(totalRef.current, frame));
    setPlayhead(clamped);
    if (scrollRef.current) scrollRef.current.scrollLeft = clamped * pxRef.current;
  }, []);

  const dragRef = useRef<{
    trackId: number;
    clipId: number;
    startX: number;
    start: number;
    duration: number;
    sourceIn: number;
    mode: DragMode;
    /** Track rows captured at drag start, for cross-track drops. */
    rows: { id: number; locked: boolean; top: number; bottom: number }[];
    /** Scroll position and viewport edges at drag start (auto-scroll). */
    scrollStart: number;
    scrollRect: { left: number; right: number } | null;
  } | null>(null);
  const [drag, setDrag] = useState<{
    clipId: number;
    start: number;
    duration: number;
    sourceIn: number;
    /** Track under the finger during a move drag (not the source track). */
    targetTrackId?: number;
  } | null>(null);
  const dragPreviewRef = useRef<typeof drag>(null);
  const longPressRef = useRef<number | null>(null);
  const suppressClickRef = useRef(false);
  const projectRef = useRef(project);
  projectRef.current = project;

  // Pinch-to-zoom on the timeline: two pointers scale pxPerFrame around the
  // value at gesture start. A pinch cancels any clip drag it interrupted.
  const pointersRef = useRef(new Map<number, { x: number; y: number }>());
  const pinchRef = useRef<{ dist: number; px: number } | null>(null);
  const beginPinch = () => {
    const [a, b] = [...pointersRef.current.values()];
    pinchRef.current = { dist: Math.hypot(a.x - b.x, a.y - b.y), px: pxRef.current };
    dragRef.current = null;
    dragPreviewRef.current = null;
    setDrag(null);
  };
  const onTimelinePointerDown = (e: React.PointerEvent) => {
    pointersRef.current.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (pointersRef.current.size === 2) beginPinch();
  };
  const onTimelinePointerMove = (e: React.PointerEvent) => {
    if (!pointersRef.current.has(e.pointerId)) return;
    pointersRef.current.set(e.pointerId, { x: e.clientX, y: e.clientY });
    const pinch = pinchRef.current;
    if (!pinch || pointersRef.current.size < 2 || pinch.dist <= 0) return;
    const [a, b] = [...pointersRef.current.values()];
    const dist = Math.hypot(a.x - b.x, a.y - b.y);
    setPxPerFrame(Math.min(12, Math.max(0.5, (pinch.px * dist) / pinch.dist)));
  };
  const onTimelinePointerEnd = (e: React.PointerEvent) => {
    pointersRef.current.delete(e.pointerId);
    if (pointersRef.current.size < 2) pinchRef.current = null;
  };

  const startDrag = useCallback(
    (e: React.PointerEvent, trackId: number, clip: Clip, mode: DragMode) => {
      e.stopPropagation();
      e.preventDefault();
      try {
        (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
      } catch {
        // Synthetic pointers (tests, automation) have no active pointer to
        // capture; the gesture still works while events target this element.
      }
      dragRef.current = {
        trackId,
        clipId: clip.id,
        startX: e.clientX,
        start: clip.start,
        duration: clip.duration,
        sourceIn: clip.source_in,
        mode,
        // Row geometry now, so pointer moves never force layout mid-drag.
        rows: [...document.querySelectorAll<HTMLElement>(".tl-track")].map((el) => {
          const r = el.getBoundingClientRect();
          return {
            id: Number(el.dataset.trackId),
            locked: el.dataset.locked === "true",
            top: r.top,
            bottom: r.bottom,
          };
        }),
        scrollStart: scrollRef.current?.scrollLeft ?? 0,
        scrollRect: scrollRef.current
          ? (() => {
              const r = scrollRef.current!.getBoundingClientRect();
              return { left: r.left, right: r.right };
            })()
          : null,
      };
      setSelection({ trackId, clipId: clip.id });
      // A press that stays put opens the clip menu instead of dragging.
      if (longPressRef.current !== null) window.clearTimeout(longPressRef.current);
      longPressRef.current = window.setTimeout(() => {
        longPressRef.current = null;
        dragRef.current = null;
        dragPreviewRef.current = null;
        suppressClickRef.current = true;
        setDrag(null);
        setClipMenu({ trackId, clipId: clip.id });
      }, 500);
    },
    [],
  );

  const moveDrag = useCallback((e: React.PointerEvent) => {
    const d = dragRef.current;
    if (!d) return;
    // Moving cancels a pending long press.
    if (longPressRef.current !== null && Math.abs(e.clientX - d.startX) > 6) {
      window.clearTimeout(longPressRef.current);
      longPressRef.current = null;
    }
    // Auto-scroll when the finger nears the timeline edge, and count that
    // scroll as movement so the clip stays under the finger.
    const scroller = scrollRef.current;
    if (scroller && d.scrollRect) {
      const edge = 40;
      if (e.clientX > d.scrollRect.right - edge) scroller.scrollLeft += 10;
      else if (e.clientX < d.scrollRect.left + edge) scroller.scrollLeft -= 10;
    }
    const scrollDelta = scroller ? scroller.scrollLeft - d.scrollStart : 0;
    const delta = Math.round((e.clientX - d.startX + scrollDelta) / pxRef.current);
    let next: {
      clipId: number;
      start: number;
      duration: number;
      sourceIn: number;
      targetTrackId?: number;
    };
    if (d.mode === "move") {
      const row = d.rows.find((r) => e.clientY >= r.top && e.clientY <= r.bottom);
      const targetTrackId = row && !row.locked && row.id !== d.trackId ? row.id : undefined;
      // Magnetic edges: snap the moved clip's start or end to the playhead
      // and to other clips' edges when within a few pixels.
      const threshold = 8 / pxRef.current;
      const candidates: number[] = [playheadRef.current];
      for (const t of projectRef.current.timeline.tracks) {
        for (const c of t.clips) {
          if (c.id === d.clipId) continue;
          candidates.push(c.start, c.start + c.duration);
        }
      }
      const nearest = (value: number): { at: number; dist: number } => {
        let best = { at: value, dist: threshold };
        for (const cand of candidates) {
          const dist = Math.abs(cand - value);
          if (dist < best.dist) best = { at: cand, dist };
        }
        return best;
      };
      const rawStart = Math.max(0, d.start + delta);
      const byStart = nearest(rawStart);
      const byEnd = nearest(rawStart + d.duration);
      const snapped =
        byEnd.dist < byStart.dist ? byEnd.at - d.duration : byStart.at;
      next = {
        clipId: d.clipId,
        start: Math.max(0, snapped),
        duration: d.duration,
        sourceIn: d.sourceIn,
        targetTrackId,
      };
    } else if (d.mode === "left") {
      const left = Math.max(-d.sourceIn, Math.min(d.duration - 1, delta));
      next = { clipId: d.clipId, start: d.start + left, duration: d.duration - left, sourceIn: d.sourceIn + left };
    } else {
      next = { clipId: d.clipId, start: d.start, duration: Math.max(1, d.duration + delta), sourceIn: d.sourceIn };
    }
    dragPreviewRef.current = next;
    setDrag(next);
  }, []);

  const endDrag = useCallback(() => {
    if (longPressRef.current !== null) {
      window.clearTimeout(longPressRef.current);
      longPressRef.current = null;
    }
    const d = dragRef.current;
    const preview = dragPreviewRef.current;
    dragRef.current = null;
    dragPreviewRef.current = null;
    setDrag(null);
    if (!d || !preview) return;
    const movedTrack = preview.targetTrackId !== undefined && preview.targetTrackId !== d.trackId;
    if (preview.start === d.start && preview.duration === d.duration && !movedTrack) return;
    applyRef.current((p) => {
      const timed =
        preview.start === d.start && preview.duration === d.duration && preview.sourceIn === d.sourceIn
          ? p
          : setClipTiming(p, d.trackId, d.clipId, preview.start, preview.duration, preview.sourceIn);
      if (!timed) return null;
      return movedTrack ? moveClipToTrack(timed, d.trackId, d.clipId, preview.targetTrackId!) : timed;
    });
  }, []);

  const selectClip = useCallback(
    (trackId: number, clip: Clip) => {
      // The click that follows a long press must not seek.
      if (suppressClickRef.current) {
        suppressClickRef.current = false;
        return;
      }
      setSelection({ trackId, clipId: clip.id });
      seek(clip.start);
    },
    [seek],
  );

  const fullscreen = () => {
    const el = document.documentElement;
    if (document.fullscreenElement) void document.exitFullscreen();
    else void el.requestFullscreen?.();
  };

  return (
    <div className="editor">
      {/* ---- top bar ---- */}
      <div className="editor-bar">
        <button className="icon-btn" aria-label="Close editor" onClick={onClose}>
          <Icon name="close" />
        </button>
        <button className="editor-title editor-title-btn" onClick={() => setProjectSheet(true)}>
          {project.name}
        </button>
        <button className="pill" onClick={() => setShowExport(true)}>
          1080p <span className="pill-caret" aria-hidden="true" />
        </button>
        <button className="btn btn-accent" onClick={() => setShowExport(true)}>
          Export
        </button>
      </div>

      {/* ---- preview canvas ---- */}
      <div className="preview">
        <div
          className={`preview-frame${selection ? " preview-frame-selected" : ""}${
            !project.aspect || project.aspect[0] < project.aspect[1] ? " preview-frame-portrait" : ""
          }`}
          style={{
            ...(project.aspect
              ? { aspectRatio: `${project.aspect[0]} / ${project.aspect[1]}` }
              : {}),
            ...(project.canvas_color ? { background: project.canvas_color } : {}),
          }}
        >
          {mediaSrc && mediaKind(mediaPath ?? "") === "image" ? (
            <img
              src={mediaSrc}
              alt="clip preview"
              style={{ width: "100%", height: "100%", objectFit: "contain", borderRadius: 0, filter: previewFilter, transform: previewTransform }}
            />
          ) : mediaSrc ? (
            <video
              ref={videoRef}
              src={mediaSrc}
              muted
              playsInline
              style={{ width: "100%", height: "100%", objectFit: "contain", borderRadius: 0, filter: previewFilter, transform: previewTransform }}
            />
          ) : (
            (() => {
              // The CTA shows until there is actual visual media - a text
              // clip alone (e.g. the new-project greeting) does not count.
              const hasVisual = project.timeline.tracks.some(
                (t) =>
                  t.kind === "Video" &&
                  t.clips.some((c) => c.media_path || (c as { generator?: unknown }).generator),
              );
              return hasVisual ? (
                <span className="preview-hint">Preview · {project.timeline.tracks.length} tracks</span>
              ) : (
                <div className="preview-empty">
                  <span className="preview-empty-icon" aria-hidden="true">
                    <Icon name="overlay" size={26} />
                  </span>
                  <p className="preview-hint">Your canvas is empty</p>
                  <div className="row" style={{ justifyContent: "center" }}>
                    <button className="btn btn-accent" onClick={() => setMediaOpen(true)}>
                      <Icon name="plus" size={14} /> Add media
                    </button>
                    <button
                      className="btn"
                      onClick={() => onChange(addTextClip(project, playhead, "Title"))}
                    >
                      <Icon name="text" size={14} /> Add text
                    </button>
                  </div>
                </div>
              );
            })()
          )}
        </div>
      </div>

      {/* ---- transport ---- */}
      <div className="transport">
        <span className="transport-side">
          <button className="icon-btn" aria-label="Fullscreen" onClick={fullscreen}>
            <Icon name="expand" />
          </button>
          <button
            className={`icon-btn${loopPlayback ? " icon-btn-active" : ""}`}
            aria-label={loopPlayback ? "Repeat is on" : "Repeat is off"}
            aria-pressed={loopPlayback}
            title={loopPlayback ? "Repeat: on (loops)" : "Repeat: off (stops at the end)"}
            onClick={() => setLoopPlayback((v) => !v)}
          >
            <Icon name="repeat" />
          </button>
        </span>
        <button
          className="play-btn"
          aria-label={playing ? "Pause" : "Play"}
          onClick={() => setPlaying((v) => !v)}
        >
          <Icon name={playing ? "pause" : "play"} size={26} />
        </button>
        <span className="transport-side transport-side-end">
          <button
            className="icon-btn"
            aria-label="Add keyframe"
            title="Add an opacity keyframe at the playhead"
            disabled={!selected || !selection}
            onClick={() =>
              selected &&
              selection &&
              apply((p) =>
                addKeyframe(
                  p,
                  selection.trackId,
                  selection.clipId,
                  "opacity",
                  playhead,
                  Number((selected.composite as { opacity?: number } | undefined)?.opacity ?? 1),
                ),
              )
            }
          >
            <Icon name="diamond" />
          </button>
          <button className="icon-btn" aria-label="Undo" disabled={!history.current.canUndo()} onClick={undo}>
            <Icon name="undo" />
          </button>
          <button className="icon-btn" aria-label="Redo" disabled={!history.current.canRedo()} onClick={redo}>
            <Icon name="redo" />
          </button>
          <span className="zoom-controls">
            <button
              className="icon-btn"
              aria-label="Zoom timeline out"
              onClick={() => setPxPerFrame((z) => Math.max(0.5, z / 1.5))}
            >
              −
            </button>
            <button
              className="icon-btn"
              aria-label="Zoom timeline in"
              onClick={() => setPxPerFrame((z) => Math.min(12, z * 1.5))}
            >
              +
            </button>
          </span>
        </span>
      </div>

      {/* ---- timeline ---- */}
      <div className="timeline">
        <span className="tl-timecode" ref={timecodeRef}>
          {timeLabel(playhead)} / {timeLabel(total)}
        </span>
        <div className="timeline-ruler" />
        <div className="timeline-body">
          <div className="timeline-rail" aria-hidden="true">
            <span className="tl-ruler-spacer" />
            {project.timeline.tracks.map((track) => (
              <div key={track.id} className="tl-rail-row" data-kind={track.kind}>
                <button
                  type="button"
                  className="tl-label tl-label-btn"
                  title={`${track.kind} track - tap for options`}
                  onClick={() => setTrackSheet(track.id)}
                >
                  {track.name}
                </button>
                <div className="tl-track-controls">
                  <button
                    type="button"
                    className={`tl-mini${track.muted ? " tl-mini-on" : ""}`}
                    aria-label={track.muted ? `Unmute ${track.name}` : `Mute ${track.name}`}
                    aria-pressed={track.muted ?? false}
                    onClick={() => onChange(toggleTrackFlag(project, track.id, "muted") ?? project)}
                  >
                    <Icon name="mute" size={14} />
                  </button>
                  <button
                    type="button"
                    className={`tl-mini${track.locked ? " tl-mini-on" : ""}`}
                    aria-label={track.locked ? `Unlock ${track.name}` : `Lock ${track.name}`}
                    aria-pressed={track.locked}
                    onClick={() => onChange(toggleTrackFlag(project, track.id, "locked") ?? project)}
                  >
                    <Icon name="lock" size={14} />
                  </button>
                </div>
              </div>
            ))}
            <div className="tl-rail-add">
              <button
                type="button"
                className="tl-mini"
                title="Add video track"
                aria-label="Add video track"
                onClick={() => onChange(addTrack(project, "Video"))}
              >
                <Icon name="plus" size={14} />
              </button>
              <button
                type="button"
                className="tl-mini"
                title="Add audio track"
                aria-label="Add audio track"
                onClick={() => onChange(addTrack(project, "Audio"))}
              >
                <Icon name="audio" size={14} />
              </button>
              <button
                type="button"
                className="tl-mini"
                title="Add text track"
                aria-label="Add text track"
                onClick={() => onChange(addTrack(project, "Text"))}
              >
                <Icon name="text" size={14} />
              </button>
            </div>
          </div>
          <div
            className="timeline-scroll"
            ref={scrollRef}
            tabIndex={-1}
            onScroll={onScroll}
            onPointerDown={onTimelinePointerDown}
            onPointerMove={onTimelinePointerMove}
            onPointerUp={onTimelinePointerEnd}
            onPointerCancel={onTimelinePointerEnd}
          >
            <div
              className="timeline-content"
              style={{ width: (total + 60) * pxPerFrame + 400 }}
              onClick={() => setSelection(null)}
            >
              <div
                className="tl-ruler"
                onPointerDown={(e) => {
                  e.currentTarget.setPointerCapture(e.pointerId);
                  const rect = e.currentTarget.getBoundingClientRect();
                  seek(Math.round((e.clientX - rect.left) / pxPerFrame));
                }}
                onPointerMove={(e) => {
                  if (e.buttons === 0) return;
                  const rect = e.currentTarget.getBoundingClientRect();
                  seek(Math.round((e.clientX - rect.left) / pxPerFrame));
                }}
              >
                {(() => {
                  const fpsInt = Math.max(1, fps);
                  // Label every N seconds so ticks never crowd at any zoom.
                  const step = Math.max(1, Math.ceil(64 / (fpsInt * pxPerFrame)));
                  const count = Math.ceil(total / (fpsInt * step)) + 2;
                  return Array.from({ length: count }, (_, i) => {
                    const secs = i * step;
                    return (
                      <span
                        key={secs}
                        className="tl-tick"
                        style={{ left: secs * fpsInt * pxPerFrame }}
                      >
                        {String(Math.floor(secs / 60)).padStart(2, "0")}:
                        {String(secs % 60).padStart(2, "0")}
                      </span>
                    );
                  });
                })()}
              </div>
              {project.timeline.tracks.map((track) => (
                <div
                  key={track.id}
                  className={`tl-track${drag?.targetTrackId === track.id ? " tl-track-drop" : ""}`}
                  data-track-id={track.id}
                  data-locked={track.locked}
                >
                  <div className="tl-strip">
                    {track.clips.map((clip) => {
                      const active =
                        selection?.trackId === track.id && selection.clipId === clip.id;
                      const shown = drag && drag.clipId === clip.id ? drag : clip;
                      // Virtualized: keep the selection and the clip being
                      // dragged mounted even when they leave the window.
                      const nearViewport =
                        shown.start <= visEnd && shown.start + shown.duration >= visStart;
                      if (!nearViewport && !active && drag?.clipId !== clip.id) return null;
                      return (
                        <ClipPill
                          key={clip.id}
                          clip={clip}
                          trackId={track.id}
                          trackKind={track.kind}
                          active={active}
                          start={shown.start}
                          duration={shown.duration}
                          pxPerFrame={pxPerFrame}
                          fps={fps}
                          thumb={
                            typeof clip.media_path === "string" && thumbs[clip.media_path]
                              ? assetSrc(thumbs[clip.media_path])
                              : undefined
                          }
                          onStartDrag={startDrag}
                          onMoveDrag={moveDrag}
                          onEndDrag={endDrag}
                          onSelect={selectClip}
                        />
                      );
                    })}
                  </div>
                </div>
              ))}
              <button
                type="button"
                className="tl-add-audio"
                onClick={() => onChange(addTrack(project, "Audio"))}
              >
                <Icon name="plus" size={14} /> Add audio
              </button>
            </div>
          </div>
        </div>
        {project.timeline.tracks.length === 0 && (
          <div className="timeline-empty">
            <p className="hint">No tracks yet</p>
            <div className="row">
              <button className="btn" onClick={() => onChange(addTrack(project, "Video"))}>
                <Icon name="video" size={14} /> Video track
              </button>
              <button className="btn" onClick={() => onChange(addTrack(project, "Audio"))}>
                <Icon name="audio" size={14} /> Audio track
              </button>
              <button className="btn" onClick={() => onChange(addTrack(project, "Text"))}>
                <Icon name="text" size={14} /> Text track
              </button>
            </div>
          </div>
        )}
        <div className="playhead" />
      </div>

      {/* ---- context toolbar (permanent, CapCut-style) ---- */}
      <div className="toolbar">
        <button className="tool" onClick={() => setMediaOpen(true)}>
          <Icon name="plus" /> Media
        </button>
        <button className="tool" onClick={() => { void refreshLibraryMedia(); setMediaLibrarySheet(true); }}>
          <Icon name="library" /> Library
        </button>
        <button
          className="tool"
          title="Select the clip under the playhead"
          onClick={() => selectClipAtPlayhead()}
        >
          <Icon name="scissors" /> Cut
        </button>
        <button
          className="tool"
          title="Split the selected clip at the playhead"
          onClick={() => {
            if (selected) apply((p) => splitClip(p, selection.trackId, selection.clipId, playhead));
            else toast("Select a clip first");
          }}
          disabled={!selected}
        >
          <Icon name="scissors" /> Split
        </button>
        <button className="tool" onClick={() => onChange(addTrack(project, "Audio"))}>
          <Icon name="audio" /> Audio
        </button>
        <button
          className="tool"
          title="Detach audio from selected video clip"
          onClick={() => {
            if (selected)
              onChange(detachAudio(project, selection.trackId, selection.clipId) ?? project);
            else toast("Select a clip first");
          }}
          disabled={!selected}
        >
          <Icon name="audio" /> Detach
        </button>
        <button className="tool" onClick={() => setToolPanel(toolPanel === "text" ? null : "text")}>
          <Icon name="text" /> Text
        </button>
        <button className="tool" onClick={() => onChange(addTrack(project, "Video"))}>
          <Icon name="overlay" /> Overlay
        </button>
        <button className="tool" onClick={() => setToolPanel(toolPanel === "effects" ? null : "effects")}>
          <Icon name="effects" /> Effects
        </button>
        <button className="tool" onClick={() => setCaptionsSheet(true)}>
          <Icon name="captions" /> Captions
        </button>
        <button className="tool" onClick={() => setAspectSheet(true)}>
          <Icon name="aspect" /> Aspect ratio
        </button>
        <button
          className="tool"
          onClick={() => {
            if (selectClipAtPlayhead()) setFiltersSheet(true);
            else toast("Move playhead over a clip first");
          }}
        >
          <Icon name="filters" /> Filters
        </button>
        <button
          className="tool"
          title="Brightness, Contrast, Saturation, Rotation"
          onClick={() => {
            if (selectClipAtPlayhead()) setShowAdjust(true);
            else toast("Move playhead over a clip first");
          }}
        >
          <Icon name="sliders" /> Adjust
        </button>
        <button className="tool" onClick={() => void openStickers()}>
          <Icon name="sparkles" /> Stickers
        </button>
        <button className="tool" onClick={() => setProjectSheet(true)}>
          <Icon name="background" /> Background
        </button>
        <button className="tool" onClick={() => setCollageSheet(true)}>
          <Icon name="collage" /> Collage
        </button>
        <button className="tool tool-danger" onClick={() => setSpeedSheet(true)}>
          <Icon name="speed" /> Speed
        </button>
        <button className="tool tool-danger" onClick={() => setAnimateSheet(true)}>
          <Icon name="animate" /> Animate
        </button>
        <button className="tool tool-danger" onClick={() => setTransitionSheet(true)}>
          <Icon name="transition" /> Transition
        </button>
        <button
          className="tool tool-danger"
          onClick={() => {
            if (selected) {
              apply((p) => deleteClip(p, selection.trackId, selection.clipId));
              setSelection(null);
            } else {
              toast("Select a clip first");
            }
          }}
        >
          <Icon name="trash" /> Delete
        </button>
        <button className="tool tool-danger" onClick={() => setMaskSheet(true)}>
          <Icon name="mask" /> Mask
        </button>
        <button className="tool" onClick={onSave} disabled={!canSave}>
          <Icon name="save" /> Save
        </button>
      </div>
      {toolPanel === "text" && (
        <div className="tool-sheet">
          <div className="row">
            <input className="input grow" value={textDraft} onChange={(e) => setTextDraft(e.target.value)} />
            <button
              className="btn btn-accent"
              onClick={() => {
                onChange(addTextClip(project, playhead, textDraft));
                setToolPanel(null);
              }}
            >
              <Icon name="plus" size={14} /> Add text
            </button>
          </div>
        </div>
      )}
      {toolPanel === "effects" && (
        <div className="tool-sheet">
          <div className="row" style={{ gap: 6 }}>
            {(
              [
                ["Filters", () => setFiltersSheet(true)],
                ["Animations", () => setAnimateSheet(true)],
                ["Transition", () => setTransitionSheet(true)],
                ["Mask", () => setMaskSheet(true)],
                ["Stickers", () => void openStickers()],
              ] as const
            ).map(([label, open]) => (
              <button
                key={label}
                className="btn"
                onClick={() => {
                  if (selectClipAtPlayhead()) open();
                  setToolPanel(null);
                }}
              >
                {label}
              </button>
            ))}
          </div>
          <p className="hint" style={{ margin: "6px 0 0" }}>
            These open on the clip under the playhead.
          </p>
        </div>
      )}

      {clipSheet && selected && selection && (
        <div className="sheet-backdrop" onClick={() => setClipSheet(false)}>
          <div className="sheet" onClick={(e) => e.stopPropagation()}>
            <SheetHeader title="Clip" icon="sliders" />
            <div className="row" style={{ margin: "12px 0" }}>
              <input
                className="input grow"
                aria-label="Clip name"
                defaultValue={selected.name}
                onBlur={(e) =>
                  onChange(renameClip(project, selection.trackId, selection.clipId, e.target.value) ?? project)
                }
              />
            </div>
            <div className="row" style={{ gap: 10 }}>
              {(
                [
                  ["Start", selected.start],
                  ["Duration", selected.duration],
                  ["Source in", selected.source_in],
                ] as const
              ).map(([label, value]) => (
                <label key={label} className="hint" style={{ display: "flex", flexDirection: "column", gap: 2 }}>
                  {label}
                  <input
                    className="input"
                    type="number"
                    min={label === "Duration" ? 1 : 0}
                    defaultValue={value}
                    style={{ width: 84 }}
                    onBlur={(e) => {
                      const n = Number(e.target.value);
                      if (!Number.isFinite(n)) return;
                      const start = label === "Start" ? n : selected.start;
                      const duration = label === "Duration" ? n : selected.duration;
                      const sourceIn = label === "Source in" ? n : selected.source_in;
                      onChange(
                        setClipTiming(project, selection.trackId, selection.clipId, start, duration, sourceIn) ??
                          project,
                      );
                    }}
                  />
                </label>
              ))}
            </div>
            <h3 className="section-title">Facts</h3>
            <p className="hint">
              speed {(selected.speed_milli / 1000).toFixed(2)}x
              {selected.reversed ? " · reversed" : ""}
              {selected.freeze_frame !== null ? " · frozen" : ""}
              {selected.transition_in ? ` · transition ${selected.transition_in.kind}` : ""}
              {keyframeCount(selected) > 0 ? ` · ${keyframeCount(selected)} keyframes` : ""}
              {(() => {
                const c = (selected.composite ?? {}) as { masks?: unknown[] };
                return c.masks && c.masks.length > 0 ? ` · ${c.masks.length} masks` : "";
              })()}
              {(() => {
                const g = (selected.color_grade ?? {}) as { filter?: string };
                return g.filter ? ` · filter ${g.filter}` : "";
              })()}
            </p>
            <h3 className="section-title">Transform</h3>
            {(() => {
              const comp = (selected.composite ?? {}) as {
                transform?: {
                  position?: [number, number];
                  scale?: number;
                  rotation_deg?: number;
                  flip_h?: boolean;
                  flip_v?: boolean;
                };
              };
              const tr = comp.transform ?? {};
              const pos: [number, number] = tr.position ?? [0.5, 0.5];
              const scale = tr.scale ?? 1;
              const rot = tr.rotation_deg ?? 0;
              const setT = (patch: {
                position?: [number, number];
                scale?: number;
                rotation_deg?: number;
                flip_h?: boolean;
                flip_v?: boolean;
              }) =>
                onChange(setClipTransform(project, selection.trackId, selection.clipId, patch) ?? project);
              const clipKey = `${selection.trackId}-${selection.clipId}`;
              return (
                <div>
                  <label className="hint" style={{ display: "block", marginTop: 8 }}>
                    Scale {Math.round(scale * 100)}%
                    <input
                      type="range"
                      min={10}
                      max={300}
                      key={`scale-${clipKey}`}
                      defaultValue={Math.round(scale * 100)}
                      aria-label="Clip scale percent"
                      style={{ width: "100%" }}
                      onChange={(e) => setT({ scale: Number(e.target.value) / 100 })}
                    />
                  </label>
                  <label className="hint" style={{ display: "block", marginTop: 8 }}>
                    Position X {Math.round(pos[0] * 100)}% · Y {Math.round(pos[1] * 100)}%
                    <input
                      type="range"
                      min={0}
                      max={100}
                      key={`posx-${clipKey}`}
                      defaultValue={Math.round(pos[0] * 100)}
                      aria-label="Clip position X percent"
                      style={{ width: "100%" }}
                      onChange={(e) => setT({ position: [Number(e.target.value) / 100, pos[1]] })}
                    />
                    <input
                      type="range"
                      min={0}
                      max={100}
                      key={`posy-${clipKey}`}
                      defaultValue={Math.round(pos[1] * 100)}
                      aria-label="Clip position Y percent"
                      style={{ width: "100%" }}
                      onChange={(e) => setT({ position: [pos[0], Number(e.target.value) / 100] })}
                    />
                  </label>
                  <label className="hint" style={{ display: "block", marginTop: 8 }}>
                    Rotation {Math.round(rot)}°
                    <input
                      type="range"
                      min={-180}
                      max={180}
                      key={`rot-${clipKey}`}
                      defaultValue={Math.round(rot)}
                      aria-label="Clip rotation degrees"
                      style={{ width: "100%" }}
                      onChange={(e) => setT({ rotation_deg: Number(e.target.value) })}
                    />
                  </label>
                  <div className="row" style={{ gap: 6, marginTop: 8 }}>
                    {(
                      [
                        ["Key X", "position_x", pos[0]],
                        ["Key Y", "position_y", pos[1]],
                        ["Key scale", "scale", scale],
                      ] as const
                    ).map(([label, prop, value]) => (
                      <button
                        key={prop}
                        className="chip"
                        title={`Add a ${prop} keyframe at the playhead`}
                        onClick={() =>
                          apply((p) =>
                            addKeyframe(p, selection.trackId, selection.clipId, prop, playhead, value),
                          )
                        }
                      >
                        <Icon name="diamond" size={12} /> {label}
                      </button>
                    ))}
                  </div>
                  <div className="row" style={{ gap: 6, marginTop: 8 }}>
                    <button
                      className={`chip${tr.flip_h ? " chip-active" : ""}`}
                      aria-pressed={!!tr.flip_h}
                      onClick={() => setT({ flip_h: !tr.flip_h })}
                    >
                      <Icon name="reverse" size={13} /> Flip H
                    </button>
                    <button
                      className={`chip${tr.flip_v ? " chip-active" : ""}`}
                      aria-pressed={!!tr.flip_v}
                      onClick={() => setT({ flip_v: !tr.flip_v })}
                    >
                      <Icon name="reverse" size={13} /> Flip V
                    </button>
                  </div>
                </div>
              );
            })()}
            {(() => {
              const composite = (selected.composite ?? {}) as Record<string, unknown>;
              const crop = (composite.crop ?? null) as
                | { x: number; y: number; w: number; h: number }
                | null;
              const setCrop = (patch: Partial<{ x: number; y: number; w: number; h: number }>) =>
                onChange(
                  setComposite(project, selection.trackId, selection.clipId, {
                    ...composite,
                    crop: { x: 0, y: 0, w: 1, h: 1, ...(crop ?? {}), ...patch },
                  }) ?? project,
                );
              return (
                <>
                  <h3 className="section-title">Crop</h3>
                  {crop === null ? (
                    <button
                      className="btn"
                      onClick={() =>
                        setCrop({ x: 0.1, y: 0.1, w: 0.8, h: 0.8 })
                      }
                    >
                      <Icon name="aspect" size={14} /> Crop this clip
                    </button>
                  ) : (
                    <>
                      {(
                        [
                          ["x", "Left", crop.x],
                          ["y", "Top", crop.y],
                          ["w", "Width", crop.w],
                          ["h", "Height", crop.h],
                        ] as const
                      ).map(([key, label, value]) => (
                        <label key={key} className="hint" style={{ display: "block", marginTop: 6 }}>
                          {label} {Math.round(value * 100)}%
                          <input
                            type="range"
                            min={0}
                            max={1}
                            step={0.01}
                            defaultValue={value}
                            aria-label={`Crop ${label}`}
                            style={{ width: "100%" }}
                            onChange={(e) => setCrop({ [key]: Number(e.target.value) })}
                          />
                        </label>
                      ))}
                      <button
                        className="btn"
                        style={{ marginTop: 6 }}
                        onClick={() =>
                          onChange(
                            setComposite(project, selection.trackId, selection.clipId, {
                              ...composite,
                              crop: null,
                            }) ?? project,
                          )
                        }
                      >
                        <Icon name="close" size={14} /> Reset crop
                      </button>
                    </>
                  )}
                </>
              );
            })()}
            <div className="row" style={{ justifyContent: "flex-end", marginTop: 8 }}>
              <button className="btn btn-accent" onClick={() => setClipSheet(false)}>
                <Icon name="check" size={14} /> Done
              </button>
            </div>
          </div>
        </div>
      )}

      {projectSheet && (
        <div className="sheet-backdrop" onClick={() => setProjectSheet(false)}>
          <div className="sheet" onClick={(e) => e.stopPropagation()}>
            <SheetHeader title="Project" icon="background" />
            <div className="row" style={{ margin: "12px 0" }}>
              <input
                className="input grow"
                aria-label="Project name"
                defaultValue={project.name}
                onBlur={(e) => {
                  const name = e.target.value.trim();
                  if (name && name !== project.name) onChange({ ...project, name });
                }}
              />
            </div>
            <h3 className="section-title">Canvas</h3>
            <div className="row" style={{ gap: 6 }}>
              {(
                [
                  ["9:16", [1080, 1920]],
                  ["16:9", [1920, 1080]],
                  ["1:1", [1080, 1080]],
                  ["4:5", [1080, 1350]],
                ] as [string, [number, number]][]
              ).map(([label, size]) => {
                const active = project.aspect?.[0] === size[0] && project.aspect?.[1] === size[1];
                return (
                  <button
                    key={label}
                    className={`chip${active ? " chip-active" : ""}`}
                    aria-pressed={active}
                    onClick={() => onChange(setCanvasAspect(project, size))}
                  >
                    {label}
                  </button>
                );
              })}
            </div>
            <h3 className="section-title">Background</h3>
            <div className="row" style={{ gap: 6 }}>
              {["#000000", "#101010", "#1a1918", "#2b1b3d", "#0b2a2a", "#ffffff"].map((color) => (
                <button
                  key={color}
                  aria-label={`Canvas ${color}`}
                  className={`chip${project.canvas_color === color ? " chip-active" : ""}`}
                  style={{ padding: 4 }}
                  onClick={() => onChange({ ...project, canvas_color: color })}
                >
                  <span
                    className="chip-dot"
                    style={{ background: color, border: "1px solid var(--border)" }}
                  />
                </button>
              ))}
              <label className="hint">
                Custom{" "}
                <input
                  type="color"
                  defaultValue={project.canvas_color ?? "#000000"}
                  onChange={(e) => onChange({ ...project, canvas_color: e.target.value })}
                />
              </label>
            </div>
            <h3 className="section-title">Cover</h3>
            <label className="hint" style={{ display: "block" }}>
              Cover at frame {project.cover ?? 0}
              <input
                type="range"
                min={0}
                max={Math.max(1, total)}
                defaultValue={project.cover ?? 0}
                style={{ width: "100%" }}
                onChange={(e) => onChange({ ...project, cover: Number(e.target.value) })}
              />
            </label>
            <h3 className="section-title">Info</h3>
            <p className="hint">
              {project.timeline.tracks.length} tracks ·{" "}
              {project.timeline.tracks.reduce((n, t) => n + t.clips.length, 0)} clips ·{" "}
              {(total / Math.max(1, fps)).toFixed(1)}s at {fps.toFixed(2)} fps · schema v
              {project.schema_version}
            </p>
            <div className="row" style={{ justifyContent: "flex-end", marginTop: 8 }}>
              <button className="btn btn-accent" onClick={() => setProjectSheet(false)}>
                Done
              </button>
            </div>
          </div>
        </div>
      )}

      {trackSheet !== null && (() => {
        const track = project.timeline.tracks.find((t) => t.id === trackSheet);
        if (!track) return null;
        const index = project.timeline.tracks.indexOf(track);
        const last = project.timeline.tracks.length - 1;
        return (
          <div className="sheet-backdrop" onClick={() => setTrackSheet(null)}>
            <div className="sheet" onClick={(e) => e.stopPropagation()}>
              <strong>Track {track.name}</strong>
              <div className="row" style={{ margin: "12px 0" }}>
                <input
                  className="input grow"
                  aria-label="Track name"
                  key={track.id}
                  defaultValue={track.name}
                  onBlur={(e) => {
                    apply((p) => renameTrack(p, track.id, e.target.value));
                  }}
                />
              </div>
              <p className="hint">
                {track.kind} · {track.clips.length} clips{track.locked ? " · locked" : ""}
                {track.muted ? " · muted" : ""}
              </p>
              <div className="row" style={{ marginTop: 10 }}>
                <button
                  className="btn"
                  disabled={index === 0}
                  onClick={() => apply((p) => moveTrack(p, track.id, -1))}
                >
                  Move up
                </button>
                <button
                  className="btn"
                  disabled={index === last}
                  onClick={() => apply((p) => moveTrack(p, track.id, 1))}
                >
                  Move down
                </button>
                <button
                  className="btn"
                  onClick={() => apply((p) => toggleTrackFlag(p, track.id, "muted"))}
                >
                  {track.muted ? "Unmute" : "Mute"}
                </button>
                <button
                  className="btn"
                  onClick={() => apply((p) => toggleTrackFlag(p, track.id, "locked"))}
                >
                  {track.locked ? "Unlock" : "Lock"}
                </button>
              </div>
              <div className="row sheet-footer" style={{ justifyContent: "space-between" }}>
                <button
                  className="btn tool-danger"
                  onClick={() => {
                    apply((p) => deleteTrack(p, track.id));
                    if (selection?.trackId === track.id) setSelection(null);
                    setTrackSheet(null);
                  }}
                >
                  Delete track
                </button>
                <button className="btn btn-accent" onClick={() => setTrackSheet(null)}>
                  Done
                </button>
              </div>
            </div>
          </div>
        );
      })()}

      {clipMenu !== null && (() => {
        const track = project.timeline.tracks.find((t) => t.id === clipMenu.trackId);
        const clip = track?.clips.find((c) => c.id === clipMenu.clipId);
        if (!track || !clip) return null;
        const close = () => setClipMenu(null);
        return (
          <div className="sheet-backdrop" onClick={close}>
            <div className="sheet" onClick={(e) => e.stopPropagation()}>
              <strong>{clip.name}</strong>
              <p className="hint" style={{ margin: "4px 0 12px" }}>
                {track.name} · {clip.duration}f
              </p>
              <div className="menu-list">
                <button
                  className="menu-item"
                  onClick={() => {
                    setClipboard({
                      trackKind: track.kind,
                      clip: JSON.parse(JSON.stringify(clip)) as Clip,
                    });
                    close();
                    toast("Clip copied");
                  }}
                >
                  <Icon name="duplicate" /> Copy
                </button>
                <button
                  className="menu-item"
                  disabled={!clipboard}
                  onClick={() => {
                    if (clipboard) apply((p) => pasteClip(p, clipboard, playhead));
                    close();
                  }}
                >
                  <Icon name="plus" /> Paste at playhead
                </button>
                <button
                  className="menu-item"
                  onClick={() => {
                    apply((p) => splitClip(p, track.id, clip.id, playhead));
                    close();
                  }}
                >
                  <Icon name="split" /> Split at playhead
                </button>
                <button
                  className="menu-item"
                  onClick={() => {
                    apply((p) => duplicateClip(p, track.id, clip.id));
                    close();
                  }}
                >
                  <Icon name="duplicate" /> Duplicate
                </button>
                <button
                  className="menu-item"
                  onClick={() => {
                    apply((p) => detachAudio(p, track.id, clip.id));
                    close();
                  }}
                >
                  <Icon name="audio" /> Detach audio
                </button>
                <button
                  className="menu-item"
                  onClick={() => {
                    apply((p) => closeGap(p, track.id, clip.id));
                    close();
                  }}
                >
                  <Icon name="trim_right" /> Close gap
                </button>
                <button
                  className="menu-item"
                  onClick={() => {
                    apply((p) => rippleDeleteClip(p, track.id, clip.id));
                    if (selection?.clipId === clip.id) setSelection(null);
                    close();
                  }}
                >
                  <Icon name="trash" /> Ripple delete
                </button>
                <button
                  className="menu-item menu-item-danger"
                  onClick={() => {
                    apply((p) => deleteClip(p, track.id, clip.id));
                    if (selection?.clipId === clip.id) setSelection(null);
                    close();
                  }}
                >
                  <Icon name="trash" /> Delete
                </button>
              </div>
              <div className="row sheet-footer">
                <button className="btn" onClick={close}>
                  Done
                </button>
              </div>
            </div>
          </div>
        );
      })()}

      {aspectSheet && (
        <div className="sheet-backdrop" onClick={() => setAspectSheet(false)}>
          <div className="sheet" onClick={(e) => e.stopPropagation()}>
            <SheetHeader title="Aspect ratio" icon="aspect" />
            <div className="row" style={{ gap: 6, margin: "12px 0" }}>
              {(
                [
                  ["9:16", [1080, 1920]],
                  ["16:9", [1920, 1080]],
                  ["1:1", [1080, 1080]],
                  ["4:3", [1440, 1080]],
                  ["4:5", [1080, 1350]],
                  ["2.35:1", [2048, 872]],
                ] as [string, [number, number]][]
              ).map(([label, size]) => {
                const active = project.aspect?.[0] === size[0] && project.aspect?.[1] === size[1];
                return (
                  <button
                    key={label}
                    className={`chip${active ? " chip-active" : ""}`}
                    aria-pressed={active}
                    onClick={() => onChange(setCanvasAspect(project, size))}
                  >
                    {label}
                  </button>
                );
              })}
              <button className="chip" onClick={() => onChange(setCanvasAspect(project, null))}>
                Fit
              </button>
            </div>
            <p className="hint">
              {project.aspect ? `${project.aspect[0]}×${project.aspect[1]} canvas` : "Follows the source"}
            </p>
            <div className="row" style={{ justifyContent: "flex-end" }}>
              <button className="btn btn-accent" onClick={() => setAspectSheet(false)}>
                Done
              </button>
            </div>
          </div>
        </div>
      )}

      {filtersSheet && selected && selection && (() => {
        const grade = (selected.color_grade ?? {}) as Record<string, unknown>;
        const current = typeof grade.filter === "string" ? (grade.filter as string) : null;
        const strength = typeof grade.filter_strength === "number" ? (grade.filter_strength as number) : 1;
        return (
          <div className="sheet-backdrop" onClick={() => setFiltersSheet(false)}>
            <div className="sheet" onClick={(e) => e.stopPropagation()}>
              <SheetHeader title="Filters" icon="filters" />
              {/* Option grid; per-filter previews need renderer data that the
                  catalog does not carry yet. */}
              <div className="filter-grid">
                {(catalog["color_filters"] ?? []).map((name) => (
                  <button
                    key={name}
                    className="filter-card"
                    aria-pressed={current === name}
                    onClick={() =>
                      onChange(setColorFilter(project, selection.trackId, selection.clipId, name, strength) ?? project)
                    }
                  >
                    {name}
                  </button>
                ))}
              </div>
              {current && (
                <label className="hint" style={{ display: "block" }}>
                  Intensity {(strength * 100).toFixed(0)}%
                  <input
                    type="range"
                    min={0}
                    max={100}
                    defaultValue={strength * 100}
                    style={{ width: "100%" }}
                    onChange={(e) =>
                      onChange(
                        setColorFilter(project, selection.trackId, selection.clipId, current, Number(e.target.value) / 100) ?? project,
                      )
                    }
                  />
                </label>
              )}
              <h3 className="section-title">Video effects</h3>
              <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
                {["Shake", "Glitch", "Vignette", "Blur"].map((effect) => {
                  const active = (
                    ((selected.composite ?? {}) as { effects?: string[] }).effects ?? []
                  ).includes(effect);
                  return (
                    <button
                      key={effect}
                      className={`chip${active ? " chip-active" : ""}`}
                      aria-pressed={active}
                      onClick={() => {
                        const composite = (selected.composite ?? {}) as {
                          effects?: string[];
                        } & Record<string, unknown>;
                        const list = composite.effects ?? [];
                        onChange(
                          setComposite(project, selection.trackId, selection.clipId, {
                            ...composite,
                            effects: active
                              ? list.filter((e) => e !== effect)
                              : [...list, effect],
                          }) ?? project,
                        );
                      }}
                    >
                      {effect}
                    </button>
                  );
                })}
              </div>
              <div className="row" style={{ justifyContent: "flex-end", marginTop: 8 }}>
                <button
                  className="btn"
                  onClick={() =>
                    onChange(setColorFilter(project, selection.trackId, selection.clipId, null) ?? project)
                  }
                >
                  Clear
                </button>
                <button className="btn btn-accent" onClick={() => setFiltersSheet(false)}>
                  Done
                </button>
              </div>
            </div>
          </div>
        );
      })()}

      {speedSheet && selected && selection && (
        <div className="sheet-backdrop" onClick={() => setSpeedSheet(false)}>
          <div className="sheet" onClick={(e) => e.stopPropagation()}>
            <SheetHeader title="Speed" icon="speed" />
            <h3 className="section-title">Constant</h3>
            <label className="hint" style={{ display: "block", margin: "0 0 8px" }}>
              {(selected.speed_milli / 1000).toFixed(2)}x
              <input
                type="range"
                min={25}
                max={400}
                defaultValue={selected.speed_milli / 10}
                aria-label="Speed"
                style={{ width: "100%" }}
                onChange={(e) =>
                  onChange(
                    setSpeed(project, selection.trackId, selection.clipId, Number(e.target.value) * 10) ??
                      project,
                  )
                }
              />
            </label>
            <div className="row" style={{ gap: 6 }}>
              {[250, 500, 1000, 1500, 2000, 4000].map((milli) => (
                <button
                  key={milli}
                  className={`chip${selected.speed_milli === milli ? " chip-active" : ""}`}
                  aria-pressed={selected.speed_milli === milli}
                  onClick={() =>
                    onChange(setSpeed(project, selection.trackId, selection.clipId, milli) ?? project)
                  }
                >
                  {milli / 1000}x
                </button>
              ))}
            </div>
            <h3 className="section-title">Curve</h3>
            <div className="row" style={{ gap: 6 }}>
              {(["Montage", "Hero", "Bullet", "JumpCut"] as const).map((preset) => (
                <button
                  key={preset}
                  className="chip"
                  onClick={() =>
                    onChange(setSpeedRamp(project, selection.trackId, selection.clipId, preset) ?? project)
                  }
                >
                  {preset}
                </button>
              ))}
              <button
                className="chip"
                onClick={() =>
                  onChange(setSpeedRamp(project, selection.trackId, selection.clipId, null) ?? project)
                }
              >
                Remove curve
              </button>
            </div>
            <div className="row" style={{ justifyContent: "flex-end", marginTop: 10 }}>
              <button className="btn btn-accent" onClick={() => setSpeedSheet(false)}>
                Done
              </button>
            </div>
          </div>
        </div>
      )}

      {animateSheet && selected && selection && (
        <div className="sheet-backdrop" onClick={() => setAnimateSheet(false)}>
          <div className="sheet" onClick={(e) => e.stopPropagation()}>
            <SheetHeader title="Animate" icon="effects" />
            <p className="hint">Keyframe presets, written into the clip's animation curves.</p>
            <div className="row" style={{ gap: 6, margin: "12px 0" }}>
              {(
                [
                  ["fadeIn", "Fade In"],
                  ["fadeOut", "Fade Out"],
                  ["popIn", "Pop In"],
                  ["slowZoom", "Slow Zoom"],
                ] as const
              ).map(([preset, label]) => (
                <button
                  key={preset}
                  className="chip"
                  onClick={() =>
                    onChange(
                      addAnimationPreset(project, selection.trackId, selection.clipId, preset) ??
                        project,
                    )
                  }
                >
                  {label}
                </button>
              ))}
            </div>
            <div className="row" style={{ justifyContent: "flex-end" }}>
              <button className="btn btn-accent" onClick={() => setAnimateSheet(false)}>
                Done
              </button>
            </div>
          </div>
        </div>
      )}

      {stickersSheet && (
        <div className="sheet-backdrop" onClick={() => setStickersSheet(false)}>
          <div className="sheet" onClick={(e) => e.stopPropagation()}>
            <SheetHeader title="Stickers" icon="sparkles" />
            <div className="row" style={{ gap: 6, margin: "12px 0", maxHeight: 220, overflowY: "auto" }}>
              {stickers.length === 0 && <p className="hint">No stickers found in the catalog.</p>}
              {stickers.map((sticker) => (
                <button
                  key={sticker.file}
                  className="chip"
                  onClick={() => void addSticker(sticker)}
                >
                  {sticker.preview_path && (
                    <img
                      src={`./catalog/${sticker.preview_path}`}
                      alt=""
                      style={{ width: 16, height: 16 }}
                    />
                  )}
                  {sticker.file.replace(/\.[^.]+$/, "")}
                </button>
              ))}
            </div>
            <div className="row" style={{ justifyContent: "flex-end" }}>
              <button className="btn" onClick={() => setStickersSheet(false)}>
                Close
              </button>
            </div>
          </div>
        </div>
      )}

      {captionsSheet && (
        <div className="sheet-backdrop" onClick={() => setCaptionsSheet(false)}>
          <div className="sheet" onClick={(e) => e.stopPropagation()}>
            <SheetHeader title="Captions" icon="captions" />
            <div className="row" style={{ margin: "8px 0 2px", justifyContent: "space-between" }}>
              <span className="hint">Paste SRT/VTT or pick a file</span>
              <span className="row" style={{ gap: 6 }}>
                <button
                  className="btn"
                  onClick={() => {
                    void (async () => {
                      try {
                        const cuesJson = await invoke<string>("caption_import", {
                          text: captionsText,
                          fpsNum: 30,
                          fpsDen: 1,
                        });
                        const cuts = JSON.parse(
                          await invoke<string>("find_filler_cuts", { cuesJson }),
                        ) as { start: number; end: number }[];
                        const cues = JSON.parse(cuesJson) as unknown[];
                        setFillerNote(
                          `${cues.length} cues · ` +
                            (cuts.length === 0
                              ? "no filler words found"
                              : `${cuts.length} filler cut(s)`),
                        );
                      } catch {
                        setFillerNote("Could not read those captions");
                      }
                    })();
                  }}
                >
                  <Icon name="scissors" size={14} /> Fillers
                </button>
                <button
                  className="btn"
                  onClick={() => {
                    void pickTextFile(".srt,.vtt,text/plain").then((picked) => {
                      if (picked) setCaptionsText(picked.text);
                    });
                  }}
                >
                  <Icon name="folder" size={14} /> From file…
                </button>
              </span>
            </div>
            {fillerNote && <p className="hint">{fillerNote}</p>}
            <textarea
              className="textarea"
              rows={5}
              style={{ margin: "12px 0" }}
              aria-label="SRT or VTT captions"
              value={captionsText}
              onChange={(e) => setCaptionsText(e.target.value)}
            />
            <div className="row" style={{ justifyContent: "flex-end" }}>
              <button className="btn" onClick={() => setCaptionsSheet(false)}>
                Cancel
              </button>
              <button
                className="btn btn-accent"
                onClick={() => {
                  void (async () => {
                    try {
                      const json = await invoke<string>("caption_import", {
                        text: captionsText,
                        fpsNum: 30,
                        fpsDen: 1,
                      });
                      const cues = JSON.parse(json) as { start: number; end: number; text: string }[];
                      onChange(addCaptionClips(project, cues, playhead));
                      setCaptionsSheet(false);
                    } catch {
                      // Bad caption text: keep the sheet open with the input.
                    }
                  })();
                }}
              >
                <Icon name="plus" size={14} /> Add to timeline
              </button>
            </div>
          </div>
        </div>
      )}

      {audioSheet && selected && selection && (() => {
        const strip = (selected.audio_strip ?? {}) as Record<string, unknown>;
        const number = (key: string, fallback: number) =>
          typeof strip[key] === "number" ? (strip[key] as number) : fallback;
        const flag = (key: string) => strip[key] === true;
        const fades = (strip.fades ?? {}) as Record<string, unknown>;
        const fade = (key: string) => (typeof fades[key] === "number" ? (fades[key] as number) : 0);
        const update = (patch: Record<string, unknown>) =>
          onChange(
            setAudioStrip(project, selection.trackId, selection.clipId, { ...strip, ...patch }) ??
              project,
          );
        return (
          <div className="sheet-backdrop" onClick={() => setAudioSheet(false)}>
            <div className="sheet" onClick={(e) => e.stopPropagation()}>
              <SheetHeader title="Audio" icon="audio" />

              <label className="hint" style={{ display: "block", marginTop: 10 }}>
                Volume {number("gain_db", 0).toFixed(0)} dB
                <input
                  type="range"
                  min={-30}
                  max={12}
                  defaultValue={number("gain_db", 0)}
                  style={{ width: "100%" }}
                  onChange={(e) => update({ gain_db: Number(e.target.value) })}
                />
              </label>

              <h3 className="section-title">EQ</h3>
              {(
                [
                  [200, "Low"],
                  [1000, "Mid"],
                  [6000, "High"],
                ] as const
              ).map(([freq, label]) => {
                const bands = (strip.eq ?? []) as { freq_hz: number; gain_db: number; q: number }[];
                const gain = bands.find((b) => Math.abs(b.freq_hz - freq) < 10)?.gain_db ?? 0;
                return (
                  <label key={label} className="hint" style={{ display: "block" }}>
                    {label} {gain.toFixed(0)} dB
                    <input
                      type="range"
                      min={-20}
                      max={20}
                      defaultValue={gain}
                      aria-label={`${label} EQ`}
                      style={{ width: "100%" }}
                      onChange={(e) => {
                        const g = Number(e.target.value);
                        const rest = bands.filter((b) => Math.abs(b.freq_hz - freq) >= 10);
                        update({
                          eq: g === 0 ? rest : [...rest, { freq_hz: freq, gain_db: g, q: 1.0 }],
                        });
                      }}
                    />
                  </label>
                );
              })}

              {(
                [
                  ["Fade in", "fade_in"],
                  ["Fade out", "fade_out"],
                ] as const
              ).map(([label, key]) => (
                <label key={key} className="hint" style={{ display: "block", marginTop: 10 }}>
                  {label} {fade(key)}f
                  <input
                    type="range"
                    min={0}
                    max={90}
                    defaultValue={fade(key)}
                    style={{ width: "100%" }}
                    aria-label={`${label} frames`}
                    onChange={(e) =>
                      update({ fades: { ...fades, [key]: Number(e.target.value) } })
                    }
                  />
                </label>
              ))}

              <h3 className="section-title">Ducking</h3>
              <label className="hint" style={{ display: "flex", alignItems: "center", gap: 6, marginTop: 6 }}>
                <input
                  type="checkbox"
                  checked={selected.ducking === true}
                  onChange={(e) =>
                    onChange(setDucking(project, selection.trackId, selection.clipId, e.target.checked) ?? project)
                  }
                />
                Lower this clip while other audio plays
              </label>
              {selected.ducking === true && (
                <label className="hint" style={{ display: "block", marginTop: 6 }}>
                  Ducked level {Math.round((selected.duck_depth ?? 0.35) * 100)}%
                  <input
                    type="range"
                    min={0}
                    max={100}
                    defaultValue={Math.round((selected.duck_depth ?? 0.35) * 100)}
                    style={{ width: "100%" }}
                    onChange={(e) =>
                      onChange(
                        setDucking(project, selection.trackId, selection.clipId, true, Number(e.target.value) / 100) ??
                          project,
                      )
                    }
                  />
                </label>
              )}

              {(
                [
                  ["normalize_loudness", "Normalize loudness"],
                  ["noise_reduction_enabled", "Noise reduction"],
                  ["voice_isolation_enabled", "Voice isolation"],
                  ["room_tone_match", "Room tone match"],
                ] as const
              ).map(([key, label]) => (
                <label key={key} className="hint" style={{ display: "block", marginTop: 8 }}>
                  <input
                    type="checkbox"
                    checked={flag(key)}
                    onChange={(e) => update({ [key]: e.target.checked })}
                  />{" "}
                  {label}
                </label>
              ))}

              <div className="row" style={{ justifyContent: "flex-end", marginTop: 10 }}>
                <button
                  className="btn"
                  onClick={() => update({ gain_db: 0, pan: 0, fades: { fade_in: 0, fade_out: 0 }, normalize_loudness: false, noise_reduction_enabled: false, voice_isolation_enabled: false, room_tone_match: false })}
                >
                  Reset
                </button>
                <button className="btn btn-accent" onClick={() => setAudioSheet(false)}>
                  Done
                </button>
              </div>
            </div>
          </div>
        );
      })()}

      {showAdjust && selected && selection && (
        <div className="sheet-backdrop" onClick={() => setShowAdjust(false)}>
          <div className="sheet" onClick={(e) => e.stopPropagation()}>
            <SheetHeader title="Video Adjustments" icon="sliders" />

            <label className="hint" style={{ display: "block", marginTop: 10 }}>
              Brightness {Number(selected.brightness ?? 0).toFixed(2)}
              <input
                type="range"
                min={-50}
                max={50}
                defaultValue={Math.round((selected.brightness ?? 0) * 100)}
                style={{ width: "100%" }}
                onChange={(e) => {
                  const v = Number(e.target.value) / 100;
                  onChange(setBrightness(project, selection.trackId, selection.clipId, v) ?? project);
                }}
              />
            </label>

            <label className="hint" style={{ display: "block", marginTop: 10 }}>
              Contrast {Number(selected.contrast ?? 1).toFixed(2)}
              <input
                type="range"
                min={50}
                max={150}
                defaultValue={Math.round((selected.contrast ?? 1) * 100)}
                style={{ width: "100%" }}
                onChange={(e) => {
                  const v = Number(e.target.value) / 100;
                  onChange(setContrast(project, selection.trackId, selection.clipId, v) ?? project);
                }}
              />
            </label>

            <label className="hint" style={{ display: "block", marginTop: 10 }}>
              Saturation {Number(selected.saturation ?? 1).toFixed(2)}
              <input
                type="range"
                min={0}
                max={200}
                defaultValue={Math.round((selected.saturation ?? 1) * 100)}
                style={{ width: "100%" }}
                onChange={(e) => {
                  const v = Number(e.target.value) / 100;
                  onChange(setSaturation(project, selection.trackId, selection.clipId, v) ?? project);
                }}
              />
            </label>

            <label className="hint" style={{ display: "block", marginTop: 10 }}>
              Vibrance {Number(selected.vibrance ?? 0).toFixed(2)}
              <input
                type="range"
                min={-100}
                max={100}
                defaultValue={Math.round((selected.vibrance ?? 0) * 100)}
                style={{ width: "100%" }}
                onChange={(e) => {
                  const v = Number(e.target.value) / 100;
                  onChange(setVibrance(project, selection.trackId, selection.clipId, v) ?? project);
                }}
              />
            </label>

            <label className="hint" style={{ display: "block", marginTop: 10 }}>
              Temperature {Number(selected.temperature ?? 0).toFixed(2)}
              <input
                type="range"
                min={-100}
                max={100}
                defaultValue={Math.round((selected.temperature ?? 0) * 100)}
                style={{ width: "100%" }}
                onChange={(e) => {
                  const v = Number(e.target.value) / 100;
                  onChange(setTemperature(project, selection.trackId, selection.clipId, v) ?? project);
                }}
              />
            </label>

            <h3 className="section-title">Rotation</h3>
            <div className="row" style={{ gap: 8, marginTop: 6 }}>
              {[0, 90, 180, 270].map((deg) => (
                <button
                  key={deg}
                  className={`chip${(selected.rotation ?? 0) === deg ? " chip-active" : ""}`}
                  onClick={() =>
                    onChange(setRotation(project, selection.trackId, selection.clipId, deg) ?? project)
                  }
                >
                  {deg}°
                </button>
              ))}
            </div>

            <h3 className="section-title">Stabilization</h3>
            <label className="hint" style={{ display: "flex", alignItems: "center", gap: 6, marginTop: 6 }}>
              <input
                type="checkbox"
                checked={selected.stabilize === true}
                onChange={(e) =>
                  onChange(setStabilize(project, selection.trackId, selection.clipId, e.target.checked) ?? project)
                }
              />
              Stabilize clip (crop-smoothing in preview &amp; export)
            </label>

            <h3 className="section-title">Templates</h3>
            <div className="row" style={{ gap: 6, marginTop: 6 }}>
              <input
                type="text"
                value={templateName}
                placeholder="Template name"
                aria-label="Template name"
                onChange={(e) => setTemplateName(e.target.value)}
                style={{ flex: 1 }}
              />
              <button
                className="btn"
                onClick={() => {
                  const name = templateName.trim() || "My template";
                  const next = [...clipTemplates.filter((t) => t.name !== name), captureClipTemplate(selected, name)];
                  setClipTemplates(next);
                  saveClipTemplates(next);
                  setTemplateName("");
                }}
              >
                Save current
              </button>
            </div>
            {clipTemplates.length === 0 ? (
              <p className="hint" style={{ marginTop: 6 }}>No saved templates yet.</p>
            ) : (
              <div style={{ marginTop: 6 }}>
                {clipTemplates.map((t) => (
                  <div key={t.name} className="row" style={{ gap: 6, marginBottom: 4 }}>
                    <span style={{ flex: 1 }}>{t.name}</span>
                    <button
                      className="btn"
                      onClick={() =>
                        onChange(applyClipTemplate(project, selection.trackId, selection.clipId, t) ?? project)
                      }
                    >
                      Apply
                    </button>
                    <button
                      className="btn"
                      aria-label={`Delete template ${t.name}`}
                      onClick={() => {
                        const next = clipTemplates.filter((x) => x.name !== t.name);
                        setClipTemplates(next);
                        saveClipTemplates(next);
                      }}
                    >
                      Delete
                    </button>
                  </div>
                ))}
              </div>
            )}

            <div className="row" style={{ justifyContent: "flex-end", marginTop: 10 }}>
              <button
                className="btn"
                onClick={() =>
                  onChange(
                    setBrightness(project, selection.trackId, selection.clipId, 0) ??
                      setContrast(project, selection.trackId, selection.clipId, 1) ??
                      setSaturation(project, selection.trackId, selection.clipId, 1) ??
                      setRotation(project, selection.trackId, selection.clipId, 0) ??
                      project,
                  )
                }
              >
                Reset
              </button>
              <button className="btn btn-accent" onClick={() => setShowAdjust(false)}>
                Done
              </button>
            </div>
          </div>
        </div>
      )}

      {mediaLibrarySheet && (
        <div className="sheet-backdrop" onClick={() => setMediaLibrarySheet(false)}>
          <div className="sheet" onClick={(e) => e.stopPropagation()}>
            <SheetHeader title="Media Library" icon="library" />

            <div className="row" style={{ justifyContent: "space-between", marginBottom: 10 }}>
              <strong>{libraryMedia.length} item{libraryMedia.length === 1 ? "" : "s"}</strong>
              <button
                className="btn"
                onClick={() => { void refreshLibraryMedia(); toast("Library refreshed"); }}
              >
                <Icon name="refresh" size={14} /> Refresh
              </button>
            </div>

            {libraryMedia.length === 0 ? (
              <div className="media-empty">
                <span className="media-empty-icon" aria-hidden="true">
                  <Icon name="image" size={36} />
                </span>
                <p>No media in library</p>
                <button className="btn btn-accent" onClick={() => setMediaOpen(true)}>
                  <Icon name="plus" size={14} /> Import media
                </button>
              </div>
            ) : (
              <div className="media-grid" style={{ gap: 10 }}>
                {libraryMedia.map((item) => {
                  const kind = mediaKind(item.name);
                  const thumb = thumbs[item.path];
                  const isRenaming = libraryRenaming?.path === item.path;
                  return (
                    <div
                      key={item.path}
                      className="media-library-item"
                      onClick={() => {
                        onChange(addMediaClips(project, [{ kind, name: item.name, path: item.path }], playhead));
                        setMediaLibrarySheet(false);
                      }}
                    >
                      <div className="media-library-thumb">
                        {thumb ? (
                          <img src={assetSrc(thumb)} alt="" />
                        ) : kind === "image" ? (
                          <img src={assetSrc(item.path)} alt="" />
                        ) : (
                          <Icon name={kind === "audio" ? "audio" : "overlay"} size={26} />
                        )}
                      </div>
                      <div className="media-library-name">
                        {isRenaming ? (
                          <input
                            className="input"
                            autoFocus
                            defaultValue={item.name}
                            onChange={(e) => setLibraryRenaming({ ...libraryRenaming!, name: e.target.value })}
                            onBlur={() => {
                              if (libraryRenaming) {
                                void invoke("rename_media", {
                                  path: libraryRenaming.path,
                                  newName: libraryRenaming.name,
                                })
                                  .then(() => {
                                    void refreshLibraryMedia();
                                    setLibraryRenaming(null);
                                  })
                                  .catch(() => toast("Rename failed"));
                              }
                            }}
                            onKeyDown={(e) => {
                              if (e.key === "Enter") {
                                e.currentTarget.blur();
                              } else if (e.key === "Escape") {
                                setLibraryRenaming(null);
                              }
                            }}
                          />
                        ) : (
                          <span className="media-library-name-text">{item.name}</span>
                        )}
                        <div className="media-library-actions">
                          <button
                            className="icon-btn"
                            onClick={(e) => {
                              e.stopPropagation();
                              setLibraryRenaming({ path: item.path, name: item.name });
                            }}
                            title="Rename"
                          >
                            <Icon name="edit" size={14} />
                          </button>
                          <button
                            className="icon-btn"
                            onClick={(e) => {
                              e.stopPropagation();
                              void invoke("delete_media", { path: item.path })
                                .then(() => {
                                  void refreshLibraryMedia();
                                  toast("Media deleted");
                                })
                                .catch(() => toast("Delete failed"));
                            }}
                            title="Delete"
                          >
                            <Icon name="trash" size={14} />
                          </button>
                        </div>
                      </div>
                      <div className="media-library-kind">{kind}</div>
                    </div>
                  );
                })}
              </div>
            )}

            <div className="row" style={{ justifyContent: "flex-end", marginTop: 10 }}>
              <button className="btn btn-accent" onClick={() => setMediaLibrarySheet(false)}>
                Done
              </button>
            </div>
          </div>
        </div>
      )}

      {transitionSheet && selected && selection && (
        <div className="sheet-backdrop" onClick={() => setTransitionSheet(false)}>
          <div className="sheet" onClick={(e) => e.stopPropagation()}>
            <SheetHeader title="Transition into this clip" icon="transition" />
            <div className="row" style={{ gap: 6, margin: "12px 0" }}>
              {(catalog["transitions"] ?? []).map((kind) => (
                <button
                  key={kind}
                  className={`chip${selected.transition_in?.kind === kind ? " chip-active" : ""}`}
                  aria-pressed={selected.transition_in?.kind === kind}
                  onClick={() =>
                    onChange(
                      setTransition(project, selection.trackId, selection.clipId, {
                        kind,
                        duration: selected.transition_in?.duration ?? 15,
                      }) ?? project,
                    )
                  }
                >
                  {kind}
                </button>
              ))}
            </div>
            {selected.transition_in && (
              <label className="hint" style={{ display: "block" }}>
                Duration {selected.transition_in.duration}f
                <input
                  type="range"
                  min={1}
                  max={60}
                  defaultValue={selected.transition_in.duration}
                  style={{ width: "100%" }}
                  onChange={(e) =>
                    onChange(
                      setTransition(project, selection.trackId, selection.clipId, {
                        kind: selected.transition_in!.kind,
                        duration: Number(e.target.value),
                      }) ?? project,
                    )
                  }
                />
              </label>
            )}
            <div className="row" style={{ justifyContent: "flex-end", marginTop: 8 }}>
              <button
                className="btn"
                onClick={() =>
                  onChange(setTransition(project, selection.trackId, selection.clipId, null) ?? project)
                }
              >
                Remove
              </button>
              <button className="btn btn-accent" onClick={() => setTransitionSheet(false)}>
                Done
              </button>
            </div>
          </div>
        </div>
      )}

      {maskSheet && selected && selection && (() => {
        const composite = (selected.composite ?? {}) as Record<string, unknown>;
        const masks = (composite.masks ?? []) as {
          shape: Record<string, unknown>;
          invert: boolean;
          feather_px: number;
          tracked_target_id: number | null;
        }[];
        const update = (nextMasks: unknown[]) =>
          onChange(
            setComposite(project, selection.trackId, selection.clipId, {
              ...composite,
              masks: nextMasks,
            }) ?? project,
          );
        const addMask = (shape: Record<string, unknown>) =>
          update([...masks, { shape, invert: false, feather_px: 0, tracked_target_id: null }]);
        return (
          <div className="sheet-backdrop" onClick={() => setMaskSheet(false)}>
            <div className="sheet" onClick={(e) => e.stopPropagation()}>
              <SheetHeader title="Mask" icon="eye" />
              <div className="shape-row" style={{ margin: "12px 0" }}>
                <button
                  className="shape-card"
                  onClick={() => addMask({ Rect: { x: 0.1, y: 0.1, w: 0.8, h: 0.8 } })}
                >
                  <svg viewBox="0 0 40 24" aria-hidden="true">
                    <rect x="7" y="4" width="26" height="16" rx="2" />
                  </svg>
                  Rectangle
                </button>
                <button
                  className="shape-card"
                  onClick={() => addMask({ Ellipse: { cx: 0.5, cy: 0.5, rx: 0.4, ry: 0.4 } })}
                >
                  <svg viewBox="0 0 40 24" aria-hidden="true">
                    <ellipse cx="20" cy="12" rx="13" ry="8" />
                  </svg>
                  Ellipse
                </button>
                <button
                  className="shape-card"
                  onClick={() => addMask({ Luma: { min: 0.2, max: 0.8 } })}
                >
                  <svg viewBox="0 0 40 24" aria-hidden="true">
                    <defs>
                      <linearGradient id="luma-grad">
                        <stop offset="0" stopColor="#000" />
                        <stop offset="1" stopColor="#fff" />
                      </linearGradient>
                    </defs>
                    <rect x="7" y="4" width="26" height="16" rx="2" fill="url(#luma-grad)" />
                  </svg>
                  Luma
                </button>
                <button
                  className="shape-card"
                  onClick={() =>
                    addMask({
                      Freeform: {
                        points: [
                          [0.5, 0.1],
                          [0.9, 0.9],
                          [0.1, 0.9],
                        ],
                      },
                    })
                  }
                >
                  <svg viewBox="0 0 40 24" aria-hidden="true">
                    <polygon points="20,4 33,20 7,20" />
                  </svg>
                  Freeform
                </button>
                <button
                  className="shape-card"
                  onClick={() => addMask({ Color: { key_rgb: [0, 1, 0], tolerance: 0.2 } })}
                >
                  <svg viewBox="0 0 40 24" aria-hidden="true">
                    <rect x="7" y="4" width="26" height="16" rx="2" />
                    <circle cx="20" cy="12" r="5" fill="var(--bg)" />
                  </svg>
                  Color
                </button>
              </div>
              {masks.length === 0 && <p className="hint">No masks on this clip yet.</p>}
              {masks.map((mask, index) => (
                <div
                  key={index}
                  style={{
                    border: "1px solid var(--border)",
                    borderRadius: 8,
                    padding: 8,
                    marginBottom: 6,
                  }}
                >
                  <div className="row" style={{ justifyContent: "space-between" }}>
                    <span style={{ fontSize: 12 }}>
                      {Object.keys(mask.shape)[0]} #{index + 1}
                    </span>
                    <div className="row" style={{ gap: 6 }}>
                      <label className="hint">
                        <input
                          type="checkbox"
                          checked={mask.invert}
                          onChange={(e) =>
                            update(
                              masks.map((m, i) =>
                                i === index ? { ...m, invert: e.target.checked } : m,
                              ),
                            )
                          }
                        />{" "}
                        Invert
                      </label>
                      <button
                        className="btn"
                        onClick={() => update(masks.filter((_, i) => i !== index))}
                      >
                        Remove
                      </button>
                    </div>
                  </div>
                  <label className="hint" style={{ display: "block", marginTop: 6 }}>
                    Feather {mask.feather_px.toFixed(0)}px
                    <input
                      type="range"
                      min={0}
                      max={50}
                      defaultValue={mask.feather_px}
                      style={{ width: "100%" }}
                      onChange={(e) =>
                        update(
                          masks.map((m, i) =>
                            i === index ? { ...m, feather_px: Number(e.target.value) } : m,
                          ),
                        )
                      }
                    />
                  </label>
                  {/* Shape geometry: normalized 0..1 sliders per parameter. */}
                  {Object.entries(mask.shape).map(([kind, params]) => (
                    <div key={kind} style={{ marginTop: 4 }}>
                      {Object.entries(params as Record<string, number>)
                        .filter(([, value]) => typeof value === "number")
                        .map(([param, value]) => (
                        <label key={param} className="hint" style={{ display: "block" }}>
                          {kind} {param} {(value * 100).toFixed(0)}%
                          <input
                            type="range"
                            min={0}
                            max={1}
                            step={0.01}
                            defaultValue={value}
                            aria-label={`${kind} ${param}`}
                            style={{ width: "100%" }}
                            onChange={(e) =>
                              update(
                                masks.map((m, i) =>
                                  i === index
                                    ? {
                                        ...m,
                                        shape: {
                                          [kind]: {
                                            ...(params as Record<string, number>),
                                            [param]: Number(e.target.value),
                                          },
                                        },
                                      }
                                    : m,
                                ),
                              )
                            }
                          />
                        </label>
                      ))}
                    </div>
                  ))}
                </div>
              ))}
              {/* Chroma key: remove one colour (green screen) in the export. */}
              {(() => {
                const ck = ((selected.composite as { chroma_key?: Record<string, unknown> } | undefined)
                  ?.chroma_key ?? {}) as Record<string, unknown>;
                const enabled = ck.enabled === true;
                const keyRgb = Array.isArray(ck.key_rgb) ? (ck.key_rgb as number[]) : [0, 1, 0];
                const num = (k: string, d: number) =>
                  typeof ck[k] === "number" ? (ck[k] as number) : d;
                const setCk = (patch: Record<string, unknown>) =>
                  onChange(
                    setComposite(project, selection.trackId, selection.clipId, {
                      ...(selected.composite ?? {}),
                      chroma_key: {
                        enabled: false,
                        key_rgb: [0, 1, 0],
                        similarity: 0.35,
                        smoothness: 0.1,
                        despill: 0.5,
                        edge_px: 0,
                        ...ck,
                        ...patch,
                      },
                    }) ?? project,
                  );
                const hex = `#${keyRgb
                  .map((v) => Math.round(Math.min(1, Math.max(0, v)) * 255).toString(16).padStart(2, "0"))
                  .join("")}`;
                return (
                  <>
                    <h3 className="section-title">Chroma key</h3>
                    <label className="hint" style={{ display: "flex", alignItems: "center", gap: 6 }}>
                      <input
                        type="checkbox"
                        checked={enabled}
                        onChange={(e) => setCk({ enabled: e.target.checked })}
                      />
                      Remove one colour (green screen)
                    </label>
                    {enabled && (
                      <>
                        <label className="hint" style={{ display: "block", marginTop: 6 }}>
                          Key colour{" "}
                          <input
                            type="color"
                            aria-label="Key colour"
                            value={hex}
                            onChange={(e) => {
                              const h = e.target.value;
                              setCk({
                                key_rgb: [1, 3, 5].map(
                                  (i) => parseInt(h.slice(i, i + 2), 16) / 255,
                                ),
                              });
                            }}
                          />
                        </label>
                        <label className="hint" style={{ display: "block" }}>
                          Similarity {(num("similarity", 0.35) * 100).toFixed(0)}%
                          <input
                            type="range"
                            min={0}
                            max={1}
                            step={0.01}
                            defaultValue={num("similarity", 0.35)}
                            style={{ width: "100%" }}
                            onChange={(e) => setCk({ similarity: Number(e.target.value) })}
                          />
                        </label>
                        <label className="hint" style={{ display: "block" }}>
                          Smoothness {(num("smoothness", 0.1) * 100).toFixed(0)}%
                          <input
                            type="range"
                            min={0}
                            max={1}
                            step={0.01}
                            defaultValue={num("smoothness", 0.1)}
                            style={{ width: "100%" }}
                            onChange={(e) => setCk({ smoothness: Number(e.target.value) })}
                          />
                        </label>
                      </>
                    )}
                  </>
                );
              })()}
              <div className="row" style={{ justifyContent: "flex-end", marginTop: 8 }}>
                <button className="btn btn-accent" onClick={() => setMaskSheet(false)}>
                  <Icon name="check" size={14} /> Done
                </button>
              </div>
            </div>
          </div>
        );
      })()}

      {textSheet && selected && selection && (
        <div className="sheet-backdrop" onClick={() => setTextSheet(false)}>
          <div className="sheet" onClick={(e) => e.stopPropagation()}>
            <SheetHeader title="Text" icon="text" />
            <div className="row" style={{ margin: "12px 0" }}>
              <input
                className="input grow"
                value={textContent}
                aria-label="Text content"
                onChange={(e) => {
                  setTextContent(e.target.value);
                  onChange(
                    setRichText(
                      project,
                      selection.trackId,
                      selection.clipId,
                      { ...(selected.rich_text ?? { content: "" }), content: e.target.value },
                    ) ?? project,
                  );
                }}
              />
            </div>
            <div className="tab-row" role="tablist" aria-label="Text options">
              {(["style", "animate", "look"] as const).map((t) => (
                <button
                  key={t}
                  role="tab"
                  aria-selected={textSheetTab === t}
                  className={`tab${textSheetTab === t ? " tab-active" : ""}`}
                  onClick={() => setTextSheetTab(t)}
                >
                  <Icon name={t === "style" ? "text" : t === "animate" ? "effects" : "filters"} size={14} />{" "}
                  {t === "style" ? "Style" : t === "animate" ? "Animate" : "Look"}
                </button>
              ))}
            </div>

            {textSheetTab === "style" && (
              <div className="style-grid">
                {(catalog["text_styles"] ?? []).map((style) => {
                  const preview = stylePreviews[style] ?? {};
                  const size = Number(preview.font_size_px ?? 32);
                  const color = String(preview.color ?? "var(--text)");
                  const effects = (preview.effects ?? {}) as Record<string, unknown>;
                  const px = (key: string) => Number(effects[key] ?? 0);
                  const shadows = [
                    px("stroke_px") > 0
                      ? `0 0 ${px("stroke_px")}px ${String(effects.stroke_color ?? "#000")}`
                      : "",
                    px("shadow_px") > 0
                      ? `${Math.round(px("shadow_px") / 2)}px ${Math.round(px("shadow_px") / 2)}px ${px("shadow_px")}px ${String(effects.shadow_color ?? "#000")}`
                      : "",
                    px("glow_radius") > 0
                      ? `0 0 ${px("glow_radius")}px ${String(effects.glow_color ?? color)}`
                      : "",
                  ]
                    .filter(Boolean)
                    .join(", ");
                  return (
                    <button
                      key={style}
                      className="style-card"
                      onClick={() =>
                        void invoke<string>("apply_text_style", {
                          richTextJson: JSON.stringify(selected.rich_text ?? { content: textContent }),
                          style,
                        }).then((json) => {
                          const parsed = JSON.parse(json) as unknown;
                          onChange(setRichText(project, selection.trackId, selection.clipId, parsed) ?? project);
                        })
                      }
                    >
                      <span
                        className="style-card-sample"
                        style={{
                          fontSize: Math.min(28, Math.max(14, size / 2)),
                          color,
                          textShadow: shadows || undefined,
                        }}
                      >
                        Aa
                      </span>
                      <span className="style-card-name">{style}</span>
                    </button>
                  );
                })}
              </div>
            )}

            {textSheetTab === "animate" && (
              <>
                <div className="row" style={{ gap: 6 }}>
                  {(catalog["text_animations"] ?? []).map((animation) => (
                    <button
                      key={animation}
                      className={`chip${animPreview?.name === animation ? " chip-active" : ""}`}
                      aria-pressed={animPreview?.name === animation}
                      onClick={() => {
                        void startAnimPreview(animation);
                        void invoke<string>("set_text_animation", {
                          richTextJson: JSON.stringify(
                            selected.rich_text ?? { content: textContent },
                          ),
                          animation,
                        }).then((json) => {
                          const parsed = JSON.parse(json) as unknown;
                          onChange(
                            setRichText(project, selection.trackId, selection.clipId, parsed) ??
                              project,
                          );
                        });
                      }}
                    >
                      {animation}
                    </button>
                  ))}
                </div>
                {animPreview && (
                  <div className="anim-stage">
                    {(() => {
                      const state = animPreview.states[animPreviewFrame];
                      if (!state) return null;
                      const text =
                        state.visible_chars === null
                          ? "FreeCuts"
                          : "FreeCuts".slice(0, state.visible_chars);
                      return (
                        <span
                          style={{
                            display: "inline-block",
                            fontSize: 28,
                            fontWeight: 600,
                            color: "var(--accent)",
                            opacity: state.opacity,
                            transform: `translate(${state.offset[0]}px, ${state.offset[1]}px) scale(${state.scale}) rotate(${state.rotation_deg}deg)`,
                          }}
                        >
                          {text || " "}
                        </span>
                      );
                    })()}
                  </div>
                )}
              </>
            )}

            {textSheetTab === "look" && (
              <>
                <div className="row" style={{ gap: 10 }}>
                  <label className="hint">
                    Size{" "}
                    <input
                      type="range"
                      min={12}
                      max={160}
                      defaultValue={(selected.rich_text as { font_size_px?: number } | undefined)?.font_size_px ?? 48}
                      onChange={(e) =>
                        onChange(
                          setRichText(project, selection.trackId, selection.clipId, {
                            ...(selected.rich_text ?? { content: textContent }),
                            font_size_px: Number(e.target.value),
                          }) ?? project,
                        )
                      }
                    />
                  </label>
                  <label className="hint">
                    Color{" "}
                    <input
                      type="color"
                      defaultValue={
                        ((selected.rich_text as { color?: string } | undefined)?.color ?? "#E4E4E7")
                      }
                      onChange={(e) =>
                        onChange(
                          setRichText(project, selection.trackId, selection.clipId, {
                            ...(selected.rich_text ?? { content: textContent }),
                            color: e.target.value,
                          }) ?? project,
                        )
                      }
                    />
                  </label>
                </div>

                <h3 className="section-title">Effects</h3>
                {(() => {
                  const effects = (((selected.rich_text as { effects?: Record<string, unknown> } | undefined)
                    ?.effects ?? {}) as Record<string, unknown>);
                  const num = (key: string) => (typeof effects[key] === "number" ? (effects[key] as number) : 0);
                  const col = (key: string, fallback: string) =>
                    typeof effects[key] === "string" ? (effects[key] as string) : fallback;
                  const setEffect = (patch: Record<string, unknown>) =>
                    onChange(
                      setRichText(project, selection.trackId, selection.clipId, {
                        ...(selected.rich_text ?? { content: textContent }),
                        effects: { ...effects, ...patch },
                      }) ?? project,
                    );
                  return (
                    <>
                      {(
                        [
                          ["Stroke", "stroke_px", "stroke_color", "#000000", 20],
                          ["Shadow", "shadow_px", "shadow_color", "#000000", 24],
                          ["Glow", "glow_radius", "glow_color", "#a78bfa", 30],
                        ] as const
                      ).map(([label, pxKey, colorKey, fallback, max]) => (
                        <div key={pxKey} className="row" style={{ gap: 10, marginBottom: 6 }}>
                          <span className="hint" style={{ minWidth: 46 }}>
                            {label}
                          </span>
                          <input
                            type="range"
                            min={0}
                            max={max}
                            defaultValue={num(pxKey)}
                            aria-label={`${label} amount`}
                            style={{ flex: 1 }}
                            onChange={(e) => setEffect({ [pxKey]: Number(e.target.value) })}
                          />
                          <input
                            type="color"
                            aria-label={`${label} color`}
                            defaultValue={col(colorKey, fallback)}
                            onChange={(e) => setEffect({ [colorKey]: e.target.value })}
                          />
                        </div>
                      ))}
                    </>
                  );
                })()}
              </>
            )}

            <div className="row" style={{ justifyContent: "flex-end", marginTop: 10 }}>
              <button className="btn btn-accent" onClick={() => setTextSheet(false)}>
                Done
              </button>
            </div>
          </div>
        </div>
      )}

      {collageSheet && (
        <div className="sheet-backdrop" onClick={() => setCollageSheet(false)}>
          <div className="sheet" onClick={(e) => e.stopPropagation()}>
            <SheetHeader title="Collage" icon="collage" />
            <div className="row" style={{ gap: 6, margin: "12px 0" }}>
              {([2, 3, 4] as const).map((n) => (
                <button
                  key={n}
                  className={`chip${collageLayout === n ? " chip-active" : ""}`}
                  aria-pressed={collageLayout === n}
                  onClick={() => {
                    setCollageLayout(n);
                    setCollagePicked(new Set());
                  }}
                >
                  {n} photos
                </button>
              ))}
            </div>
            <p className="hint">
              Pick {collageLayout} photos — they land as stacked tiles you can move with Transform.
            </p>
            {mediaItems.filter((i) => mediaKind(i.name) !== "audio").length === 0 ? (
              <div className="media-empty" style={{ height: "auto", padding: "24px 0" }}>
                <span className="media-empty-icon" aria-hidden="true">
                  <Icon name="image" size={36} />
                </span>
                <p>No media yet</p>
                <button
                  type="button"
                  className="btn btn-accent"
                  onClick={() => {
                    importMedia("video/*,image/*");
                  }}
                >
                  <Icon name="plus" size={14} /> Import from device
                </button>
              </div>
            ) : (
              <div className="media-grid" style={{ maxHeight: 240, overflowY: "auto" }}>
                {mediaItems
                  .filter((i) => mediaKind(i.name) !== "audio")
                  .map((item) => {
                    const picked = collagePicked.has(item.path);
                    return (
                      <button
                        key={item.path}
                        type="button"
                        className="media-tile"
                        aria-pressed={picked}
                        onClick={() =>
                          setCollagePicked((prev) => {
                            const next = new Set(prev);
                            if (next.has(item.path)) next.delete(item.path);
                            else if (next.size < collageLayout) next.add(item.path);
                            return next;
                          })
                        }
                      >
                        <span className="media-tile-thumb">
                          {thumbs[item.path] ? (
                            <img src={assetSrc(thumbs[item.path])} alt="" />
                          ) : mediaKind(item.name) === "image" ? (
                            <img src={assetSrc(item.path)} alt="" />
                          ) : (
                            <Icon name="overlay" size={26} />
                          )}
                        </span>
                        <span className="media-tile-name">{item.name}</span>
                        {picked && (
                          <span className="media-tile-check" aria-hidden="true">
                            <Icon name="check" size={13} />
                          </span>
                        )}
                      </button>
                    );
                  })}
              </div>
            )}
            <div className="sheet-footer row">
              <button type="button" className="btn" onClick={() => setCollageSheet(false)}>
                <Icon name="close" size={14} /> Cancel
              </button>
              <button
                type="button"
                className="btn btn-accent"
                disabled={collagePicked.size !== collageLayout}
                onClick={() => {
                  const items = mediaItems
                    .filter((m) => collagePicked.has(m.path))
                    .map((m) => ({ name: m.name, path: m.path }));
                  onChange(addCollageClips(project, items, playhead, collageLayout));
                  setCollagePicked(new Set());
                  setCollageSheet(false);
                }}
              >
                <Icon name="collage" size={14} /> Create collage ({collagePicked.size}/{collageLayout})
              </button>
            </div>
          </div>
        </div>
      )}

      {mediaOpen && (
        <div className="sheet-backdrop" onClick={() => setMediaOpen(false)}>
          <div className="sheet sheet-media" onClick={(e) => e.stopPropagation()}>
            <div className="media-head">
              <button
                type="button"
                className="icon-btn"
                aria-label="Close media picker"
                onClick={() => setMediaOpen(false)}
              >
                <Icon name="close" />
              </button>
              <button
                type="button"
                className="media-source"
                onClick={() => {
                  importMedia();
                }}
              >
                Albums
                <span className="media-source-badge" aria-hidden="true">
                  <Icon name="chevron_down" size={12} />
                </span>
              </button>
              <button type="button" className="media-source-inactive" disabled aria-disabled="true">
                Library
              </button>
              <span className="media-head-spacer" aria-hidden="true" />
              <button
                type="button"
                className="icon-btn"
                aria-label="Import media"
                title="Import media from this device"
                onClick={() => {
                  importMedia();
                }}
              >
                <Icon name="plus" size={20} />
              </button>
            </div>
            {importingMedia && (
              <p className="hint" style={{ margin: "4px 12px" }}>
                Importing…
              </p>
            )}
            <div className="media-tabs" role="tablist" aria-label="Media type">
              {(
                [
                  ["videos", "Videos"],
                  ["photos", "Photos"],
                  ["audio", "Audio"],
                ] as const
              ).map(([tab, label]) => (
                <button
                  key={tab}
                  type="button"
                  role="tab"
                  aria-selected={mediaTab === tab}
                  className={`media-tab${mediaTab === tab ? " media-tab-active" : ""}`}
                  onClick={() => setMediaTab(tab)}
                >
                  <Icon
                    name={tab === "videos" ? "video" : tab === "photos" ? "image" : "audio"}
                    size={14}
                  />{" "}
                  {label}
                </button>
              ))}
            </div>
            {mediaItems.length === 0 && !mediaBannerDismissed && (
              <div className="media-banner">
                <p>
                  Imported media appears here. Use{" "}
                  <button
                    type="button"
                    className="media-banner-link"
                    onClick={() => {
                      importMedia();
                    }}
                  >
                    Import
                  </button>{" "}
                  to add media from your device.
                </p>
                <button
                  type="button"
                  className="icon-btn"
                  aria-label="Dismiss"
                  onClick={() => setMediaBannerDismissed(true)}
                >
                  <Icon name="close" size={14} />
                </button>
              </div>
            )}
            <div className="media-body">
              {mediaItems.filter(
                (item) =>
                  mediaKind(item.name) ===
                  (mediaTab === "videos" ? "video" : mediaTab === "photos" ? "image" : "audio"),
              ).length === 0 ? (
                <div className="media-empty">
                  <span className="media-empty-icon" aria-hidden="true">
                    <Icon name="image" size={36} />
                  </span>
                  <p>{mediaItems.length === 0 ? "No media yet" : `No ${mediaTab} yet`}</p>
                  {mediaItems.length === 0 && (
                    <button
                      type="button"
                      className="btn btn-accent"
                      onClick={() => {
                        importMedia();
                      }}
                    >
                      Import from device
                    </button>
                  )}
                </div>
              ) : (
                <div className="media-grid">
                  {mediaItems
                    .filter(
                      (item) =>
                        mediaKind(item.name) ===
                        (mediaTab === "videos" ? "video" : mediaTab === "photos" ? "image" : "audio"),
                    )
                    .map((item) => {
                      const kind = mediaKind(item.name);
                      const picked = mediaPicked.has(item.path);
                      return (
                        <button
                          key={item.path}
                          type="button"
                          className="media-tile"
                          aria-pressed={picked}
                          onClick={() =>
                            setMediaPicked((prev) => {
                              const next = new Set(prev);
                              if (next.has(item.path)) next.delete(item.path);
                              else next.add(item.path);
                              return next;
                            })
                          }
                        >
                          <span className="media-tile-thumb">
                            {thumbs[item.path] ? (
                              <img src={assetSrc(thumbs[item.path])} alt="" />
                            ) : kind === "image" ? (
                              <img src={assetSrc(item.path)} alt="" />
                            ) : (
                              <Icon name={kind === "audio" ? "audio" : "overlay"} size={26} />
                            )}
                          </span>
                          <span className="media-tile-name">{item.name}</span>
                          {picked && (
                            <span className="media-tile-check" aria-hidden="true">
                              <Icon name="check" size={13} />
                            </span>
                          )}
                        </button>
                      );
                    })}
                </div>
              )}
            </div>
            <div className="media-foot">
              <span className="hint">{mediaPicked.size} selected</span>
              <div className="media-foot-row">
                <button type="button" className="btn" onClick={() => setMediaOpen(false)}>
                  Cancel
                </button>
                <button
                  type="button"
                  className="btn btn-accent"
                  disabled={mediaPicked.size === 0}
                  onClick={() => {
                    const items = mediaItems
                      .filter((m) => mediaPicked.has(m.path))
                      .map((m) => ({ kind: mediaKind(m.name), name: m.name, path: m.path }));
                    onChange(addMediaClips(project, items, playhead));
                    setMediaPicked(new Set());
                    setMediaOpen(false);
                  }}
                >
                  Add ({mediaPicked.size})
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
      {showExport && (
        <ExportSheet
          project={project}
          durationFrames={total}
          onClose={() => setShowExport(false)}
          onSaveProject={onSave}
          canSave={canSave}
          projectPath={projectPath}
        />
      )}
    </div>
  );
}

export type { Clip };
