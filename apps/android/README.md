# FreeCuts Android

Android client for FreeCuts: template browsing, template application, resource
fetching and a foreground render service.

## Layout

```
apps/android/
  app/                     Android application module (package com.freecuts.app)
    src/main/java/com/freecuts/app/
      editor/              template application and timeline rendering
      model/               Template model
      network/             template loader and resource cache
      service/             RenderService (foreground export/render)
      ui/                  template selector, preview bridge, tool items
    src/main/res/layout/   template screens
  docs/                    integration notes recovered during the split
```

## State

Work in progress, imported from a shared working tree during the project split.
Known gaps: the timeline classes (`TimelineTrack`, `TrackItem`), the editor host
activity and some drawables/layouts referenced here still need to be written.
The app does not build yet.

## Related pieces

- Web preview: `apps/web-preview` (`index.html`, Vite/Express dev server)
- On-demand resource manifest and server: `resources/`
- CapCut research: `docs/capcut-reverse-engineering.md`
- Original plan: `docs/freecuts-android-plan.md`
