# FreeCuts — Cloud‑Dependent CapCut Gaps

*Features that CapCut provides via hosted services and cannot be byte‑identical. Documented here so the parity matrix never pretends they are local.*

| Gap | CapCut behavior | FreeCuts resolution | Documentation |
|---|---|---|---|
| Hosted AI video generation | CapCut's cloud AI models (text→clip) | Pluggable provider adapters with BYO key; local models (SAM 2, RVM, faster‑whisper, MusicGen, Kokoro) | `docs/parity.md` row 126 |
| Hosted asset library | CapCut's built‑in music, stickers, effects store | User‑chosen folder sync; local CC0 SFX/music pack included; open‑source asset libraries | `docs/parity.md` rows 93‑101 |
| 1 TB cloud storage | CapCut's cloud project sync & storage | User‑chosen local folder sync; optional self‑hosted WebDAV/Nextcloud integration | Not in parity matrix |
| Hosted caption translation | CapCut's online translation service | Local NLLB/MADLAD models; optional cloud BYO key | `docs/parity.md` row 92 |
| Cloud voice TTS | CapCut's premium cloud voices | Local Piper TTS; optional cloud voices via BYO key | `docs/parity.md` rows 90‑91 |
| Hosted model updates | CapCut's automatic model updates in the cloud | ONNX Runtime model management; user‑installed model packages; CoreML/CUDA/ROCm EPs | `docs/parity.md` rows 133‑135 |
| Real‑timeTrending feed | CapCut's autoplay "Trending" template carousel | Static template library; user‑created templates via .fcts‑template | `docs/parity.md` row 102 |

*Key policy: all cloud features are **opt‑in** and require the user's own API key or self‑hosted service. Nothing is "coming soon" — if a CapCut feature is in the parity matrix, it works locally or via BYO key.*