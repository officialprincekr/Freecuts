# FreeCuts Android

Android client for FreeCuts: CapCut-style video editing with template browsing,
video import, multi-track timeline, FFmpeg-based export, and foreground render service.

## Layout

```
apps/android/
  app/
    src/main/java/com/freecuts/app/
      editor/              VideoEditor (FFmpeg engine), FreecutsRenderer, TemplateApplier
      model/               VideoClip, Timeline, TimelineTrack, Template
      network/             FreecutsTemplateLoader, ResourceClient, ResourceManager
      service/             RenderService (foreground export/render)
      ui/                  MainActivity, TemplateSelector, PreviewBridge, tool items
    src/main/res/
      layout/              activity_main.xml, item_tool.xml, template screens
      values/              colors.xml, strings.xml
      drawable/            app icons and tool icons
  docs/                    integration notes
  settings.gradle.kts
  app/build.gradle.kts
```

## Features

- **Timeline**: Multi-track video/audio editing with clips
- **Import**: Pick video from device gallery
- **Edit**: Trim, speed adjustment (0.1x-4.0x), volume, filters
- **Templates**: Browse and apply Freecuts templates from resource server
- **Export**: FFmpeg-based MP4 export with progress tracking
- **Foreground Service**: RenderService for background exports

## Build Requirements

- Android SDK 34
- Gradle 8.x
- JDK 17
- FFmpeg binary in app assets

```sh
cd apps/android
gradle wrapper  # Generate wrapper (first time only)
./gradlew assembleDebug
```

## Current State

**Implemented (✅):**
- VideoClip, Timeline, TimelineTrack data models
- VideoEditor with FFmpeg integration (trim, concat, speed, volume, filters, export)
- MainActivity with CapCut-style UI (toolbar, 4-column tool grid, timeline, composer)
- Template browsing and application
- Resource loading from Freecuts manifest server
- Foreground render service

**Known Gaps:**
- FFmpeg binary needs to be bundled in app assets (jniLibs or assets/)
- Drawable icons needed for tools
- APK not yet built/tested on device (requires Android SDK + Gradle)
- Video preview player (ExoPlayer) not yet integrated

## Related Pieces

- Web preview: `apps/web-preview`
- On-demand resource manifest and server: `resources/`
- CapCut research: `docs/capcut-reverse-engineering.md`
- Rust engine: `crates/` (freecuts-core, freecuts-render, freecuts-gpu)