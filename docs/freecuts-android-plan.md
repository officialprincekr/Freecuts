# FreeCuts Implementation Plan

## Overview
Build CapCut-like Android video editor using Kotlin + Jetpack Compose based on reverse engineering research from CAPCUT_REVERSE_ENGINEERING.md. Focus on core timeline editor, template system, and resource management.

## Phase 1: Foundation (Week 1)
- [ ] Project setup: Android Studio module structure, CMake for native timeline engine
- [ ] Timeline data model: Track, Layer, Clip, Keyframe
- [ ] Basic UI: Timeline viewport, track lanes, playhead
- [ ] Media picker integration
- [ ] Export pipeline skeleton

## Phase 2: Timeline Core (Week 2-3)
- [ ] Multi-track timeline implementation
  - Video, audio, text, sticker, effect tracks
  - Drag/drop reorder, trim/split operations
  - Speed curve support (not just linear)
- [ ] Keyframe system
  - Position, scale, rotation, opacity animation
  - Bezier curve editor for smooth transitions
- [ ] Playback controls with scrub
- [ ] Integration with CapCut-style AI features

## Phase 3: Template System (Week 4)
- [ ] Template browsing UI (RecyclerView)
- [ ] "Replicate" workflow: map user media to template slots
- [ ] Remote config integration (from CapCut research)
- [ ] Creator template publishing flow

## Phase 4: AI & Export (Week 5-6)
- [ ] AI features: AutoCut, captions, voice clone
- [ ] Export service with resolution/fps/bitrate controls
- [ ] Share integration to TikTok/IG/WhatsApp
- [ ] Cloud draft sync

## Technical Stack
- Kotlin + Jetpack Compose UI
- ExoPlayer for video playback
- Media3 for media selection
- WorkManager for exports
- Native C++ timeline engine (OpenGL/Vulkan)
- Retrofit for API calls

## Critical Files to Create
- `app/src/main/java/com/freecuts/app/timeline/` - timeline engine
- `app/src/main/java/com/freecuts/app/editor/` - UI components
- `app/src/main/java/com/freecuts/app/template/` - template system
- `app/src/main/res/layout/` - timeline layouts
- `app/src/main/cpp/` - native timeline rendering

## Dependencies
- androidx.media3:media3-session
- androidx.media3:media3-ui
- com.google.android.exoplayer:exoplayer-core
- com.squareup.picasso:picasso
- retrofit2:retrofit
- okhttp3:okhttp

## Success Criteria
- Timeline loads and plays media
- Templates can be browsed and applied
- Export produces valid MP4 files
- App matches CapCut UI patterns from research