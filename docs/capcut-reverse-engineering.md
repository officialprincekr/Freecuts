# CapCut (International) — Reverse Engineering & Workflow Reference

**Source analyzed:** `CapCut_base.apk` (~325 MB, 27 multidex files, R8-obfuscated, 155 native libraries)
**App identity:** Package `com.lemon.lvoverseas`; internal codename **Vega** (`com.vega.*`); Play Store: **CapCut** (international)
**Version:** `SS_VERSION_NAME = 14.2.0`, `SS_VERSION_CODE = 14200500`, `compileSdk 34`
**Language/stack:** Kotlin + Jetpack Compose UI, R8 obfuscation (single-letter class/package names), heavy native C++ engine, ByteDance in-house SDKs throughout

---

## 1. High-level architecture

The app is split into these module clusters (visible in `AndroidManifest.xml` activities and `assets/easygo.json` activity map):

| Module | Package prefix | Responsibility |
|---|---|---|
| Launcher / entry | `com.vega.launcher` | Splash, preconditions, share-import entry points (fonts, video, image, remove-background, retouch), deep links |
| Home | `com.vega.main` | `MainActivity` — feed, tool grid, templates, projects, profile, VIP center |
| Gallery / media pick | `com.vega.gallery` | `MediaSelectActivity` — asset selection for new projects |
| Video editor | `com.vega.edit.editpage` | `EditActivity` — the core timeline editor |
| Export | `com.vega.export.edit` | `ExportActivity` — render settings, encode, save/share |
| Audio | `com.vega.audio.library` | `AddAudioActivity` — music/SFX/voiceover picker |
| Frame adjust | `com.vega.edit.video.view` | `VideoFrameAdjustActivity` — crop/aspect/rotate |
| AI clipping | `com.vega.multicutsame` | `MultiCutSamePreviewActivity` — AutoCut / "CutSame" smart clipping |
| Template publishing | `com.vega.publish.template.publish` | `PublishChooseActivity`, `TemplatePublishActivity` — creator uploads templates |
| Text-to-video | `com.vega.texttovideo.*`, `com.vega.ttv.edit` | AI article/URL → video generation |
| Digital human | `com.vega.edit.digitalhuman` | AI avatar creation and video synthesis |
| Camera / teleprompter | `com.vega.edit.videocapture`, `screenrecord` | `VideoCaptureEditActivity`, `ScreenRecordActivity` |
| Photo / retouch | delegates via deep link | `retouchoversea://...` (Hypic/retouch companion app) |

**Keep-alive & processes:** `KeepAliveService` / `NewKeepAliveService`, `:downloader` process (ByteDance SocialBase downloader), `:safemode` process, Firebase JobDispatcher/WorkManager for background jobs.

---

## 2. End-to-end user workflow

```
Install → Age gate / consent → Login or guest → Home
                                                  │
              ┌───────────┬───────────┬───────────┴───────────┐
              ▼           ▼           ▼                       ▼
         New project   Templates   AI tools (AutoCut,   All tools / photo edit
         (media pick)   (replicate)  text-to-video,     / remove background)
              │           │           │                       │
              ▼           ▼           ▼                       ▼
         ┌─────────────────────────────────────────────────────┐
         │             EDITOR (timeline + tracks)              │
         │  cut/trim/split · speed/curve · keyframes ·         │
         │  music/voiceover · captions · stickers/text ·       │
         │  filters/effects/transitions · masks/cutout ·       │
         │  PiP · chromakey · beauty · retouch brushes · AI    │
         └─────────────────────────────────────────────────────┘
              │
              ▼
         Preview → Export (resolution/fps/bitrate/format)
              │                      │
              ▼                      ▼
         Save draft          Share to TikTok/IG/WhatsApp/etc.
                            or publish as template (creator)
```

---

## 3. Every option, grouped by workflow stage

### 3.1 Onboarding & account
- **Age gate** — `/lv/v1/user/age_gate`, `/check_age_and_trigger_dl`; birthday confirmation (`confirm_birthday`, `update_birthday`) — gating minors from some features.
- **Login / bind** — Google OAuth (`accounts.google.com/o/oauth2`), TikTok (`open.tiktokapis.com/v2/user/info`), Facebook, third-party bind/unbind (`bind_third_party`, `third_party_info`). Guest usage supported; logged-in state syncs cloud drafts and VIP.
- **Terms/privacy** — `get_agreement`, `sign_agreement`, `sign_tos`; links to capcut.net clauses (privacy, terms, creator agreement, community convention, music usage, DSA compliance).
- **VIP / subscription** — "Hypic VIP", "Pro kopen", "Pusat VIP", `purchase_templates`, `/commerce/get_entrances`, `/trial/batch_query_eligibility` (free trials of Pro features), receipt validation via `%sviap.%s/api/v1/android/validate_purchase` (Google Play Billing 7.1.1).
- **Credits** — `credit_balance_adding.json`, `credit_watching_ad_enter.json` — watch-aad-for-credits model for some AI tools.
- **Language/region** — `/lv/v1/get_region`; multi-language string resources (~60 `values-*/strings.xml`).

### 3.2 Home screen (dynamic tool grid)
The home tool menu is **remote-config driven** via `assets/default_tools_config_v4.json` (overridable from server). Each tool is a `capcut://` deep link:

| Category | Tools (deep link target) |
|---|---|
| Quick actions | Auto captions (`editor/create?component=infoSticker_addSubtitle`), Teleprompter (`edit/camera_shoot?type=prompt`), Camera, Adjust speed, Recording |
| AI tools | AutoCut (`template/smart_recommend`) |
| Photo editing | Photo editor (`retouch/tool` — opens companion Hypic/retouch app), Remove background (`retouch/4b?tab_name=remove_background`) |
| Global | All tools page (`homepage/all_tools`) |

**Discovery surfaces:** homepage templates, video_works, related_templates, VIP templates, topics, scripts, `replicate_work` ("make a video like this one"), feed recommendations, banners/campaigns (`/campaign/get_banner_info`), popups (`/popup/exposure`).

### 3.3 Starting a project
- **Media picker** — `MediaSelectActivity`: choose videos/photos from gallery (READ_MEDIA_* permissions, ACCESS_MEDIA_LOCATION). Drafts can be created from media.
- **Camera** — `VideoCaptureEditActivity` + `VideoCaptureMiddleWareActivity`; record within app; Camera permission.
- **Teleprompter** — `camera_shoot?type=prompt`: script scrolls while recording front camera.
- **Screen record** — `ScreenRecordActivity` / `RecordProxyActivity`.
- **Import from other apps** — `ImportFontsShareActivity`, `EditShareActivity` (image/video → editor), `UploadShareActivity`, `RemoveBackgroundShareActivity`, `RetouchShareActivity` (send `image/*`/`video/*` into CapCut).
- **Deep links** — scheme `capcut://` and `capcut1380://` (`DeeplinkActivity`) route to editor, template, retouch, etc.

### 3.4 The timeline editor (`EditActivity`)
The central workspace is a multi-track timeline:

- **Tracks/layers:** video, audio, text, sticker, effect, overlay (PiP), mask layers; `xt_layer_order_guide` assets show layer-reordering guidance.
- **Trim/split/split:** cut clips, split at playhead, delete, duplicate, reverse (`Omdraaien` / `Terugloop` strings), freeze frame (`Stopframe`).
- **Speed:** normal speed adjustment plus **curve/speed ramp** (`curve` — 729 string hits), with beat markers.
- **Keyframes:** 1,937 hits — animatable properties (position, scale, rotation, opacity) per property over time; `Move mask`, mask keyframing.
- **3D / zoom / animation:** `Kartun 3D` (3D cartoon), `I-animate`, zoom in/out (`Aproximar`), HDR, stabilize (`Stabilize`, 24 hits — electronic image stabilization).
- **Aspect ratio/crop:** `VideoFrameAdjustActivity` — 9:16, 16:9, 1:1, 4:5, etc.; background fill/blur for mismatched ratios (`Auto size`, `Ubah saiz`).
- **Color:** filters, HSL (`hsl.zip`), curves, `smart_color`, `Smart HDR`, night_enhance, image_enhance.
- **Beauty / retouch:** `faceBeautify.zip`, `liquefy.zip` (face/body reshape), `blusher_none.zip`, `eyebrow_none.zip`, `eyelash_none.zip`, `eyelid_none.zip`, `lips_none.zip`, `pupil_none.zip`, `eye_line_none.zip`, `facial_none.zip` — AI face detection (`fd_v5_face_eye.zip`, `fd_v5_brow_mouth.zip`) drives makeup and face-shape tools.
- **Brush tools:** `xt_brush_simple.zip`, `xt_brush_cutout*.zip` (AI cutout brush: auto/manual/eraser/recognition/new-model), `xt_brush_mosaic_eraser.zip`, `Brush2D_Mosiac_Grid.zip`, `Brush2D_StickerEraser.zip`, `Brush2D_StickerPainter.zip`, `ManualReshape.zip`, `XT_Removal_Pen.zip` — finger-paint object removal, mosaic, cutout refinement.
- **AI eraser / Remove BG:** `AI eraser`, `Remove BG`, `remove_background/RemoveBG_60fps.mp4` guide — chroma key (`Chromakey`, `keying`, `green`) + AI segmentation cutout (`cutout`, 761 hits).
- **AI expand / outpainting:** `AI expand`, `VideoFrameAdjustNewActivity` / `Outpainting` activity — extend image/video beyond edges.
- **Masks:** `Mask` shapes (circle, rectangle, custom path), `Move mask` with tracking.
- **Tracking:** object tracking (`tracking`, 980 hits) — mask/sticker follows a moving point.
- **PiP (overlay):** `pip` (1,459 hits) — picture-in-picture layer, blend modes (`blendColors.txt`), chromakey on overlay.
- **Text:** `Text only`, `Edit text`, font size, `Add fonts` / `Cari font` / `Font saya`, `text_template.zip`, `text_template_typeface.zip`, `curve_text_new.zip` (curved text), `text_anim_*` (text animations), marquee, lyric (`%s lyrics`), `Stil text`, `Undertext` (subtitles).
- **Stickers & emoji:** `Stiker AI` (AI-generated stickers, `ai_emojis`, `MI-emojik`), `comment_emoji.json`, sticker packs.
- **Filters & effects:** `Filter AI`, `AI-Filter`, effect bundles downloaded from CDN (`lf16-tos-sg.capcutstatic.com/obj/...`); `EffectUtil`, effect categories via `/artist/v1/effect/get_categories`, `/search`, `/recommend_items`; favorites via `/artist/v1/effect/batch_favorite`.
- **Transitions:** between clips on the timeline (`transition`, 1,149 hits; `Dynamic1.webp`, `Shake1.webp`, `Soft1.webp`, `Zoom1.webp` preview guides).
- **Music & audio:** `Add sound`, `Add audio`, `Bande son`, `Byt musik` (beat), music library (`AddAudioActivity`), `Maintrack` vs min video audio ducking, voiceover recording (`audio_record`), sound effects, `text_to_audio`, `text_to_speech` (TTS with `voice_options`, `pronunciations`), `voice clone` (`tone_clone`, `tone_clone_legal_dialog`, `voice_clone_condition`, `release_voice_clone`, `delete_voice_clone`).
- **Beat sync:** `Beat sync`, `rhythm_motion.json`, `music_beat` endpoint — auto-detect beats and snap cuts/markers (`music_beat`, `template_music_recommend`, `similar_music_rec`).
- **Auto captions / subtitles:** `captions` tool, `Subtitle`/`Undertext`, `/audio_subtitle/process_subtitle`, `/submit`, `/query`, `/get_keyword`, `/highlight`, `/calc_subtitle_duration` — speech-to-text with word-level timing, keyword highlighting, styling, `transcriptedit/` (text-based editing via transcript).
- **Image interpretation / OCR:** `photo_to_text/recognize`, `image_interpretation/` assets — extract text from image, describe image content.
- **Stickers/brand watermark:** `brand_watermark_left/right.zip`, `/watermark/get_watermark` — add/remove watermarks; `smart_ads_remove_watermark_loading`.
- **AI Writer:** `ai_writer_template`, `AI writer` (`Naskah AI`, `Pisarz AI`) — `/ai_writer/text`, `/ai_writer/image` — AI-generated scripts and image prompts.
- **AI Script / Smart script (Ad maker):** `/ad_maker/smart_script/generate`, `/generate_action`, `/generate_v2`, `/cancel` — auto-generate ad scripts from product URL or brief.

### 3.5 AI video generation features
- **Text-to-video:** `TextToVideoHomeActivity`, `UrlToArticleActivity`, `EditArticleActivity`, `TextToVideoEditActivity`; endpoints `/text_to_video/submit_generate_video_task`, `/query_generate_video_task`, `/text_to_video/parse_article_url`, `/text_to_video/prompt_to_text` — paste URL/article → AI writes script → generates video.
- **URL-to-text:** `/url_to_text/new`, `/query`.
- **AI Musician:** `jianying_ai_musician.html` (draftstatic CDN) — AI background music generation.
- **Digital human / AI avatar:** `DigitalHumanTemplateDetailActivity`, endpoints `/digital_human/create_item`, `/delete`, `/recustom`, `/omni_profile_recognize`, `/ad_maker/digital_human/*` — upload a video to train/customize an avatar, then generate talking-head videos (Ad maker digital human panel).
- **U2V (URL-to-video):** `/ad_maker/u2v/async_generate`, `/async_generate_result`, `/custom_generate` — product page → video ad.
- **Smart video:** `/smart_video/generate`, `/get_edit_option`, `/sug` — one-click AI video assembly.
- **Intelligent edit assistant:** `/intelligent_edit/prompt_understanding`, `/style_advice`, `/security_audit`, `/prompt_sug`, drafts status/upload — AI reviews draft and suggests edits.
- **Multi-photo AI:** `ai_multi_photo_rainbow_lottie.json` — AI effects over photo stacks.

### 3.6 Templates & "replicate" (the core viral loop)
- **Template browse:** `/feed/category_template_list`, `/multi_get_templates`, `/recommend_templates`, `/recommend_smart_template`, `/get_collections`, `/vip_templates`, `/homepage/templates`, search (`/search/templates`, `/search/sug`, `/search/guess`).
- **Replicate ("Use this template"):** `/replicate/add`, `/replicate_work_add`, `/replicate_work_list`, `/replicate/translate`, `/replicate/get_slot_material_cut`, `/replicate/get_template_effects` — user picks a template, app maps their media into the template's slots (text, clips, music), exports a near-identical video.
- **Smart templates:** `/feed/recommend_effect_list`, `/feed/multi_get_templates`; `template_detail/default-tool` web view.
- **Creator publish:** `PublishChooseActivity` → `TemplatePublishActivity` — creators upload templates; `workspaces` (`/cc/v1/workspace/*`) — team/brand workspaces, brand kit (`Brand kit`), shared drafts, member invites (`get_invitation_link`), brand resources.
- **Purchase templates:** `/purchase/purchase_templates` — paid templates (VIP).

### 3.7 Export & publish
- **Export settings:** MP4 / MOV, H.264 / HEVC, resolutions (720p, 1080p, 4K), frame rates (incl. 60fps), bitrate control (`Bitrate`, 711 hits), `ExportActivity` renders via native engine (`libeffect.so`, `libbytevc0/1/2`, `libavmdl`, `libhelios_bm` GPU path, OpenCL).
- **Foreground service** for long exports (`FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_DATA_SYNC`, `WAKE_LOCK`).
- **Cloud drafts:** `/cloud/auto_upload/get_setting|update_setting`, `cloud_upload*` assets — drafts sync to ByteDance TOS (`sf16-sg.tiktokcdn.com/obj/eden-sg/.../cloudDraft/...`), `Recycle` (`/recycle/delete|list|restore`) — trash bin with restore.
- **Share:** `ShareOtherReceiver`, system share sheet to TikTok, Instagram, WhatsApp, Facebook, YouTube, Snapchat, Line, Twitter, Zalo (queries listed in `<queries>`); `snssdk1340.onelink.me` referral links (`capcut_referral`, `publish_share`); `capcut://watch/...` web views; `www.capcut.com/watch?use_new_ui=0|1` template/result pages.
- **Publish as template:** creators can publish edited works as reusable templates (`publish.template.publish`).

### 3.8 Commerce & monetization
- **Ads:** AppLovin MAX (`com.applovin.*`, 30+ activities incl. MaxDebugger), Google AdMob/UMP (`com.google.android.gms.ads.*`), Pangle/Bytedance Ads (`com.bytedance.sdk.openadsdk.*`, `pangle` version 6.3.1.1), Mintegral (`mbridge.msdk.*`), Vungle (`com.vungle.ads.*`), Meta Audience Network (`com.facebook.ads.*`). Ad revenue callbacks (`%sadrevenue.%s/api/v2/...`).
- **IAP:** `com.android.vending.BILLING`, Play Integrity, `validate_purchase*`, `fp-va.pipopay.com` / `pay-usp.pipopay.com` (PipoPay alt payments in SE Asia), ` dana.id` sandbox (Indonesia DANA wallet).
- **A/B testing & remote config:** `/abtest-sg.byteoversea.com/common`, `/general-api-us-looki.capcutapi.com/looki/client/ag/v1/abtest`, `persona/get_features`, `survey/get_config`; Feelgood surveys (`feelgood-api.tiktok.com/athena/survey/...`).
- **Analytics / crash:** Firebase (`firebase-*`, `AppMeasurement`), ByteDance monitor/collect (`log.byteoversea.com/service/2/app_log`, `mon.isnssdk.com`), CrashTrigger (`com.bytedance.crashtrigger.*`, ANRService), Godzilla memsponge/sysopt, proguard/R8 mappings.
- **Push:** FCM (`com.fcm.service.*`), ByteDance push (`com.ss.android.push.*`), Xiaomi push, notification badge for many launchers.

### 3.9 Safety, compliance & moderation
- **C2PA:** `/c2pa/cert`, `/c2pa/sign` — Content Authenticity Initiative signing of exports (provenance).
- **Spam/risk:** `/rick_control/check_spam`, `/shark/check_spam`, `/url_risk_check`, `/check_dirty_text`, `/material_audit`, `/check_voiceprint`, `punish/get_punish_status`.
- **Age/young check:** `/young_check`, age gate.
- **Compliance popups:** `/sc/compliance_popup/fetch_all|submit_consent` (DSA/AI-label consent).
- **AI disclaimers:** `via_ai_ad_agreement.html`, `via_ai_script_disclaimer_en.html` (light/dark themes) — shown before AI-generated content features.

---

## 4. Backend API map (by domain)

| Domain | Purpose |
|---|---|
| `editor-api.capcutapi.com` / `editor-api-va.capcutapi.com` | Editor settings, AI task submission/query, image enhance |
| `feed-api.capcutapi.com` | `/lv/v1/edit/get_config`, `/submit_img_enhance`, `/replicate/get_collections`, `/share/token_gen` |
| `feed-api-va.hypic.com` | Hypic AIGC: AI task submit/query/cancel, templates, music, effects, user settings |
| `general-api-us-looki.capcutapi.com` | A/B test (looki) |
| `rc-verification-va-us-looki.capcutapi.com` / `vcs.capcutapi-us.com` / `verification-*.capcutapi-us.com` | Captcha / account verification |
| `mon-boot.capcutapi.com` / `mon-va.byteoversea.com` | Monitoring / browser log collection |
| `lf16-tos-sg.capcutstatic.com/obj/` | Primary CDN for templates/effects/assets (ByteDance TOS) |
| `sf16-sg.tiktokcdn.com/obj/eden-sg/...` | Template thumbnails, editor overlay guides, remove-bg demo, cloud drafts |
| `lf9-cdn-tos.draftstatic.com` | Draft CDN, AI musician page |
| `open.tiktokapis.com` | TikTok Login Kit |
| `kefu-im-i18n.byteintl.com` | In-app help center / customer service |
| `everphoto-boei18n.byteintl.net` / `i18n-everphoto.faceueditor.com` | EverPhoto cloud photo sync |
| `gab.faceueditor.com` | Global app backend |
| `fp-va.pipopay.com` / `pay-usp.pipopay.com` | Alternative payments |

Most hosts use `%s` runtime substitution — domains are fetched via remote config, so the app can flip regions (sg/va/us) without an update.

---

## 5. Native engine (155 .so files)

- **Video encode/decode:** `libbytevc0.so`, `libbytevc1dec/enc.so`, `libbytevc2dec.so`, `libavmdl.so`, `libavmdlbase.so`, `libbvcparser.so`, `libheif.so`, `libgifimage.so`, `libec_jpeg_decoder.so`, `libfdk-aac.so` (AAC audio).
- **Rendering/GPU:** `libeffect.so` (core effect/composition), `libhelios_bm.so` (graphics bitmap), `libanimax.so` (animations), `libOpenCL.so`/`libpocl.so`/`libneural*` adapters (GPU compute), `libGLES_mali.so`, `libmali.so` (Mali GPU), `libfastcv.so` (Qualcomm CV), `libneuronusdk_adapter.mtk.so` + `libapuware*` (MediaTek NPU).
- **AI:** `libByteAINN.so`, `libByteAIDT.so`, `libbytenn.so`, `libbytennwrapper.so`, `libBDPythonVM.so` (embedded Python VM for AI scripts!), `libbytedt.so`.
- **Face/AR:** `libAndroidPitayaCore.so`, `libAndroidPitayaProxy.so`, `libPitayaObject.so` (Pitaya = ByteDance face AR SDK), `libanimax.so`.
- **Audio:** `libaudioeffect.so`.
- **Security:** `libEncryptor.so`, `libgecko_encrypt.so`, `libgeckox_bspatch.so` (hot-patch), `libbreakpad_client.so` (crashpad), `libgodzilla-memsponge.so` (memory protection).
- **Plugin:** `smart_cut.ofx.so-32/64` — OpenFX effect plugin support.

---

## 6. Deep links & inter-app routing

- `capcut://` / `capcut1380://` — internal router: `editor/create`, `edit/camera_shoot`, `template/smart_recommend`, `retouch/tool`, `homepage/all_tools`, etc.
- `retouchoversea://picture_edit/edit` — opens the companion Hypic/retouch app for photo editing (then returns).
- Share-intent activities accept `image/*`/`video/*` from TikTok, CapCut desktop, WhatsApp, Instagram, Facebook, YouTube, etc.
- Font import: `ImportFontsShareActivity` accepts `.ttf/.otf` via `android.intent.action.SEND`.

---

## 7. Takeaways / inspiration for building a similar app

1. **Remote-config-driven home tool grid** (`default_tools_config_v4.json`) — never hardcode entry points; A/B test tool placement and naming per region.
2. **Template-first growth loop** — "replicate" workflow (map user media into template slots) is CapCut's core mechanic; pair with a creator template marketplace and revenue share (`purchase_templates`).
3. **Tiered AI:** local (cutout brush, face detect, background removal via NPU/GPU) vs cloud (text-to-video, digital human, voice clone, AI script) with a credits/subscription gate and ad-for-credits fallback.
4. **Multi-track timeline with keyframeable everything** — position/scale/opacity/mask over time; separate speed curves from linear speed.
5. **Export pipeline as a foreground service** with resolution/fps/bitrate/format matrix; render to cloud (draftsync) as well as local.
6. **Social distribution built in** — direct share to every short-video platform, referral deep links, watch pages on the web (`capcut.com/watch`).
7. **Compliance by design** — C2PA signing, age gates, dirty-text/voiceprint/spam checks, AI disclaimer screens, region-flippable domains (`%s` host substitution).
8. **Modular plug-ins** — `com.vega.plugin.*` (bytenn AI, openlive, publish) and OFX effect plugins let you ship features as separate modules.
9. **Companion-app delegation** — photo-heavy edits route to a sibling app (Hypic/retouchoversea) via deep link; keeps the video app focused.
10. **Tech stack worth copying:** Kotlin + Compose, ExoPlayer for playback, WorkManager/foreground service for exports, ByteDance SocialBase downloader for asset bundles, Lynx webview for dynamic HTML pages, Firebase + AppsFlyer for attribution, Play Billing + PipoPay for monetization.

Files worth reading in the extracted APK for implementers:
- `AndroidManifest.xml` — full activity/service/receiver roster and permissions
- `assets/default_tools_config_v4.json` — home tool deep-link map
- `assets/easygo.json` — core activity transition map ("magic window")
- `assets/plugins.json` — plugin package registry
- `assets/builddatas.json` — analytics event keys (report events like `2000090` alertShow)
- `res/layout/*.xml` (3,920 obfuscated layouts) and `res/values-*/strings.xml` — UI copy in ~60 languages
