# freecuts-playback

Preview playback: decode pool, clock, and the wgpu surface. Frames never live on
the GC heap; they are uploaded to GPU/pool buffers.
