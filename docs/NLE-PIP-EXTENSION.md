# NLE Project Multi-Layer PIP/Compositing Extension Design

## Current NLE Structure Analysis

### Track Representation
- **<co>TrackKind enum</co: 5:[0]>**: <co>`Main, Pip, Text, Audio, Adjust</co: 5:[0]>` <co>(Android)</co: 5:[0]> / <co>string</co: 10:[0]> <co>(TypeScript)</co: 10:[0]>
- **<co>NleTrack</co: 5:[0]>**: Contains <co>`clips: List<NleClip</co: 5:[0]>`, <co>`kind`, `muted`, `name`, `id</co: 5:[0]>`
- **<co>Track ordering</co: 10:[0]>**: <co>Determined by list position, not explicit z-index</co: 10:[0]>

### Clip Representation
- **<co>NleClip (Android)</co: 5:[0]>**: <co>`id, name, mediaPath, start, duration, sourceIn, speedMilli, volume, effects: List<String>, keyframes, reversed, freezeFrame</co: 5:[0]>`
- **<co>Clip (TypeScript)</co: 10:[0]>**: <co>`id, name, start, duration, source_in, reversed, speed_milli, freeze_frame, animations, transition_in, rich_text</co: 10:[0]>`
- **<co>Missing</co: 10:[0]>**: <co>No layer ordering, no transform origin, no explicit blend mode</co: 10:[0]>

### Effects Representation
- **<co>Currently</co: 5:[0]>**: <co>List of string identifiers (e.g., `"transition-zoom"`, `"filter-vibrant"</co: 11:[0]>`)<co>
- **<co>Stored in</co: 5:[0]>**: <co>`effects: List<String>` in NleClip, loaded from JSON</co: 5:[0]>
- **<co>Rendered</co: 14:[0]>**: <co>Via shader effects in `freecuts-core/compositing.rs</co: 14:[0]>`
- **<co>Gap</co: 10:[0]>**: <co>No type safety, no UI management, no preset system</co: 10:[0]>

### Compositing State
- **<co>CompositeState (TypeScript)</co: 10:[0]>**: <co>Added later for advanced features</co: 10:[0]>
- **<co>Fields</co: 10:[0]>**: <co>`blend_mode, opacity, alpha_matte_clip, masks, chroma_key, background_removal, transform, crop, effects: ClipEffect[]</co: 10:[0]>`
- **<co>Effects</co: 10:[0]>**: <co>Strongly typed `ClipEffect` enum (Shake, Glitch, Vignette, Blur)</co: 10:[0]>
- **<co>Transform</co: 10:[0]>**: <co>Position, scale, rotation, size, flip flags</co: 10:[0]> 

## Gap Analysis for Multi-Layer PIP

| Area | Current State | Required for Multi-Layer PIP | Priority |
|------|---------------|----------------------------|----------|
| **Track Types** | Single `Pip` track | Multiple overlay tracks (Overlay1, Overlay2...) | High |
| **Layer Ordering** | Implicit by track position | Explicit z-index/layer hierarchy | High |
| **Transform Origin** | Default (0,0) | Per-clip anchor point | Medium |
| **Blend Modes** | None in clip data | Per-clip blend mode selection | Medium |
| **Effects System** | String identifiers | Typed presets with UI management | Medium |
| **Timeline Visualization** | Single track rendering | Layer hierarchy display | Low |

## Proposed Extension Design

### 1. TrackKind Extension
```typescript
// TypeScript
<co>export enum TrackKind</co: 10:[0]> { <co>Main, Pip, Overlay, Text, Audio, Adjust</co: 10:[0]>
}

// Kotlin
<co>enum class TrackKind</co: 5:[0]> { <co>Main, Pip, Overlay, Text, Audio, Adjust</co: 5:[0]>
}
```
- **<co>Overlay tracks</co: 10:[0]>** for additional PIP layers
- **<co>Z-index ordering</co: 10:[0]>**: <co>Track order determines base layer stacking</co: 10:[0]>
- **<co>Migration</co: 10:[0]>**: <co>Existing Pip clips moved to Overlay tracks</co: 10:[0]>

### 2. Clip Layer Fields
```typescript
<co>export interface Clip</co: 10:[0]> {
  // ... existing fields
  layerIndex: number;      // 0 = bottom layer in track
  zIndex: number;          // Final stacking order (track.zIndex * 1000 + layerIndex)
  anchor: [number, number]; // Transform origin [x,y] in [0,1] range
  blendMode: BlendMode;    // Compositing blend mode
}
```

### 3. Enhanced CompositeState
```typescript
<co>export interface CompositeState</co: 10:[0]> {
  // ... existing fields
  // New per-clip properties moved from Clip to CompositeState
  anchor: [number, number];   // Transform origin
  zIndex: number;            // Layer stacking order
  blendMode: BlendMode;      // Compositing mode
  // Effects converted from string[] to ClipEffect[]
  effects: <co>ClipEffect</co: 10:[0]>[]; 
}
```

### 4. ClipPill UI Enhancements
- **<co>Blend mode dropdown</co: 10:[0]>** using existing <co>`BlendMode` enum</co: 10:[0]> from <co>`compositing.rs</co: 14:[0]>`
- **<co>Layer indicator</co: 10:[0]>** badge showing overlay level
- **<co>Anchor point controls</co: 10:[0]>** in transform panel
- **<co>Z-index display</co: 10:[0]>** for context

### 5. Effects System Upgrade
- **<co>Convert</co: 10:[0]>**: <co>`List<String>` → `ClipEffect[]`</co: 10:[0]>
- **<co>Add preset management</co: 10:[0]>** UI with favorites
- **<co>Map existing strings</co: 10:[0]>** to enum values during migration

## Migration Strategy

### Phase 1: Data Model (Low Risk)
1. <co>Add new fields with defaults to existing interfaces</co: 10:[0]>
2. <co>Convert effects strings to enum values</co: 10:[0]>
3. <co>Update JSON serialization to include new fields</co: 10:[0]>
4. <co>Add backward compatibility in deserialization</co: 10:[0]>

### Phase 2: UI Components (Medium Risk)
1. <co>Extend ClipPill with blend mode selector</co: 10:[0]>
2. <co>Add layer management panel</co: 10:[0]>
3. <co>Update timeline rendering for overlays</co: 10:[0]>
4. <co>Add preset effects browser</co: 10:[0]>

### Phase 3: Rendering (High Risk)
1. <co>Update compositor to respect z-index ordering</co: 10:[0]>
2. <co>Apply per-clip anchor points</co: 10:[0]>
3. <co>Implement blend mode per layer</co: 10:[0]>
4. <co>Add layer visualization in preview</co: 10:[0]>

## Implementation Notes

- **<co>Performance</co: 10:[0]>**: <co>Layer sorting done once per frame, cached</co: 10:[0]>
- **<co>Undo/Redo</co: 10:[0]>**: <co>Extend EditHistory to handle composite state changes</co: 10:[0]>
- **<co>Validation</co: 10:[0]>**: <co>Reuse existing validation logic from compositing.rs</co: 10:[0]>
- **<co>File Format</co: 10:[0]>**: <co>Maintain backward compatibility - old files load with defaults</co: 10:[0]>
- **<co>Testing</co: 10:[0]>**: <co>Extend unit tests for new fields and ordering logic</co: 10:[0]>

## Conclusion

The current NLE architecture provides a solid foundation with <co>CompositeState</co: 10:[0]> and <co>typed effects.</co: 10:[0]> Extending it for multi-layer PIP requires:

1. <co>Adding explicit overlay tracks for layer separation</co: 10:[0]>
2. <co>Introducing z-index/layer ordering</co: 10:[0]>
3. <co>Enhancing transform with anchor points</co: 10:[0]>
4. <co>Adding blend mode selection</co: 10:[0]>
5. <co>Converting string effects to typed enums</co: 10:[0]>

This design maintains backward compatibility while enabling professional compositing workflows with multiple overlay layers.