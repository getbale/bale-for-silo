# UI artwork residency

> **Record.** This document holds measurements and what they led to. The names of C# files, classes, XAML styles and debug switches in it are those of the app that Bale was
> until 2026-12-28; its code is deleted. What the pages do now is in `native/bale-app` and
> `native/bale-native/src/app_abi/window`.

> **Since every page is Rust's (2026-12-27)** the pages, the shell's bar and what is open
> over them are in one window of Rust's (`native/bale-native/src/app_abi/window`): a page that nobody sees gives its pictures
> back as it leaves the screen, and a covered shell too; none is kept drawn to make a return faster. What this document says of
> PageFrame, ShellPage, Browse, Detail, `AmbientTint`, `DitheredGradient`, the `reentry` switches (with `shell-cache`),
> `PlaybackMenus`, `UiResidencyState`, `Artwork` and `UiShadow` and the timings of a return to Home or a Detail opening is how it
> was, kept for its measurements. What happens when Bale leaves the
> screen is `native/bale-app/src/coming_back.rs`'s; the page on screen keeps its pictures then, and the driver's caches go.

**UI off screen → release decoded artwork; visible again → restore from disk, visible art first.**
This applies to EnteredBackground/Suspending and to pages underneath PlayerPage. During playback, heavy
menu trees are also torn down ("Playback menu teardown" below); background alone keeps their existing trees. Pause does not change residency. There is no navigation reset, cache eviction timer,
periodic foreground GC, or foreground driver Trim.

An **uncached Detail page also retires its artwork when navigation leaves it**, after PageFrame's
outgoing fade unloads it. Returning uses the existing data-only journal snapshot and local disk art,
not the departed visual tree. Browse's page, focus and scroll state stay cached during ordinary menu navigation,
but Home now rebuilds its rails/cards from held data on return (owner trial 2026-12-01, "Home rebuild default" below).
Playback also drops every hidden Browse feed's rails/cards, holding only row data and return positions.

The implementation is locally tested; push CI verifies the Windows build. The memory and foreground-app GPU
acceptance targets below still require the parent's console measurements. Object counts are not
freed-byte measurements, and Bale cannot explicitly trim the OS-owned XAML compositor device.

## Console evidence before this change

The owner measured another app's D3D12 work while Bale stayed **suspended**, at comparable
input-idle offsets. No playback is needed to reproduce the slowdown. App memory is MiB.

| Bale state before suspension | App memory | Other app GPU busy/frame | Other app texture-heavy pass |
|---|---:|---:|---:|
| Fresh, profile picker only | ~75 | 18.8 ms | 1.4 ms |
| Fresh, Browse/Home; no Detail or playback | ~303 | 50.6 ms (2.7×) | 19 ms |
| Fresh, one Detail; no playback | ~317 | Same slowdown | Same slowdown |
| After playback, including player release/trim from c98e28c; owned D3D11=0 | ~410–460 | Same slowdown | Same slowdown |

The ~300 MiB browsing footprint, rather than a surviving Bale-owned playback device or an infinite
animation, is enough to squeeze the other app. Xbox has a single ~3.25 GiB shared app pool.
During 4K VP9 playback the owner measured ~1358 MiB, with ~300–500 MiB attributable to the UI
underneath; releasing that art should give the player the same headroom.

Earlier navigation-only measurements also grew from ~70 MiB at profiles to ~260 MiB at Home,
~311 MiB on the first Detail, then ~550–650 MiB after repeated Detail/Back trips. Forced GC freed
almost none of it. Those were native/WinRT/Composition allocations, not proof of a managed leak.
The audit found both decoded model bitmaps and explicit surfaces/shadows with longer lifetimes.

### Detail / Back audit (owner, 2026-11-30; measured 2026-11-29)

The debug build started at roughly **350 MiB** on Home. Ten different Home → Detail → Back trips
swung between **560–740 MiB**, ended near **670 MiB**, and still used **555 MiB** after forced GC.
The first Detail added roughly **210 MiB**. Those numbers are the baseline for this change, not a
post-fix result. The parent still needs to measure native memory and verify the UI on the console.

The source audit found:

- Detail already had UWP's default `NavigationCacheMode.Disabled`; it is now explicit. The root/nested
  Frame cache sizes and Shell/Browse caches are unchanged. `DetailReturnEntry` contains Core data,
  playback choices and return identities, with no BitmapImages, controls or page references.
  `DetailFeed`'s bounded 40-entry/five-minute cache likewise contains data, not decoded artwork.
- Ordinary Back disposed Detail's backdrop, and Unloaded shadows released their Composition graphs,
  but there was no terminal release of **model bitmaps**, including unrealized cast, trailer,
  episode, related and collection items. Their native allocations waited for wrapper collection.
  Detail also put its logo into `Artwork.Kept`, the shared 48-entry decoded marquee-logo cache.
- The initial shared Detail read was not canceled/guarded on departure. A late response could still
  build hero/rail models and decode art on a page already left with Back. Similar/collection reads
  had cancellation and active-page checks; episode reads already had request generations.
- A retiring `MaskedArt` layer's native Composition batch callback captured its layer, root and
  owner. Disposing the visual graph did not detach/dispose an unfinished batch; a stopped fade
  need not deliver completion. Art layers now own and close that subscription on every release.
- No additional static/service event root was found in Detail. Residency registries/tables are
  weak; `Rail` detaches its scroller on Unloaded, `FocusRetry` removes pending moves on Unloaded,
  and `CardMenuHost` stops its hold timer and clears its static active-menu reference on Unloaded.
  Detail's logo grace timer now belongs to the page and is stopped on departure and detached on retirement.

Each Detail now has a `UiResourceOwner` containing **weak** artwork registrations. When its outgoing
fade unloads it, the owner closes permanently, cancels pending bitmap decodes and clears every owned
bitmap source. Existing decode versions and the closed-owner gate reject late completion/restore,
including registrations made after closure. A replaced season/rail is not retained by the owner.
Bitmap waits detach promptly from shared downloads on release, so a network timeout cannot keep
an abandoned bitmap wrapper and its WinRT listeners alive; the shared disk download still completes.
The retired page then disposes its host recipes (backdrop, tint and shadows), detaches logo handlers,
and clears ItemsSources, remembered rail items and page-held art models. Cached Browse and the
Frame journal are untouched. `NavigateWithReturn` still snapshots before departure; Back from
Player, Person, related titles and collections rebuilds from that snapshot with the same focus/scroll
logic. An active page's temporary Unloaded remains reversible.

The page's title/season/episode/audio-policy reads and backdrop/tint host waits are canceled when navigation leaves; cancellation
of a shared `DetailFeed.GetAsync` wait does **not** cancel Home's data prefetch. Detail logos use an
independent bitmap from the unchanged disk cache, fitted to their **325×80 logical-pixel** slot using
the source header and one decode dimension to preserve aspect ratio (a failed logo read keeps the
text-title fallback). Card/photo/still/trailer bounds
and MaskedArt's host-sized decodes were already present and remain.

One separate bounded allocation is deliberate: a resting Home with an AV1 title on it, or an eligible AV1 Detail,
can request **process-wide rav1g prewarm**. It does not own the page, and this change preserves the owner's playback policy.
Its historical estimate is about 77 MiB (`native/bale-native/src/console/rav1g.rs`), not a measurement of the current package.
Use the new `rav1g-prewarm=requested|not-requested` diagnostic and native ledger to distinguish it
from repeated-page growth; `requested` is not a completion or byte count.

## Ownership and release/restore

`Services/UiResidency.cs` coordinates a weak resource registry (`UiResidencyState`), weak page
tracking from **every** PageFrame (including the nested shell frame), and per-host recipes. Lazy restore observes both layout and ScrollViewer.ViewChanged, since
composited scrolling can reveal already-realized cards without a layout pass. Background release preserves Frame caches, journal parameters/Detail return entries, view/model/container identity,
selected tabs, FocusRetry and RailScrollState. Playback keeps the caches/journal but replaces heavy menu containers from
data when their page returns. The registry cannot root a page by itself.

| Owner | Release | Restore |
|---|---|---|
| `Artwork.Load` BitmapImages in card/poster/episode/cast/trailer/avatar models, current and cached pages, and unrealized rail items | Cancel pending SetSourceAsync and set BitmapImage.UriSource=null. This resets the encoded source and decoded software/hardware surfaces even for a stream-backed bitmap. Leave the empty BitmapImage bound; clearing a visual Image.Source alone would leave the model's decoded bitmap resident. | The visible Image/ImageBrush requests the same bitmap's saved URI/priority/decode recipe. Per-bitmap serialization and request versions stop late decode callbacks from refilling a suppressed source. |
| XAML/package ImageBrushes (including profile backgrounds) | Discover them in the root, cached page trees and open popups; clear their bitmap URI too. Small recipes are anchored to the page so clearing the logo cache cannot lose a reload recipe whose managed wrapper was held only by native XAML. | Visible brush owners restore their sources; collapsed pages and offscreen scroll/rail content wait. Opacity-zero logos/incoming fade slots still load, since they wait for ImageOpened. |
| `Artwork.Kept` (up to 48 decoded logos) | Drop only the strong memory cache and reject late cache inserts. Browse/Detail logo handlers now belong to their Image controls, not cached bitmaps that could retain old pages. | Local decode through the existing artwork loader. |
| `MaskedArt` (Browse, Detail, Requests) | Dispose pending/current/retiring LoadedImageSurfaces, pending streams, image/mask brushes, mask surface and Composition visual graph. Retain only the requested URI/host recipe. Detail also disposes its backdrop on Unloaded. | Recreate the visible host's graph and decode from disk. The first returning image snaps in; subsequent art changes retain the existing 500 ms crossfade. Backdrop and fallback-mask decodes are bounded to the measured host in DIPs. The generated mask decodes at its own half-raster size and replaces the fallback once ready. |
| `AmbientTint` | Cancel pending decoder/pixel-sampling work and clear the Color cache. It never cached sample bitmaps: each decoder/stream/pixel array was local to the async sample. Keep only the tiny applied Color in the host recipe. | Reapply the saved color, or resample an interrupted request from disk when that host becomes visible. Version checks reject stale results. |
| `DitheredGradient` (marquee, Calendar, Browse header, auth Aurora and Profiles scrim) | Cancel pending work, detach the compositor tree and close its bitmap surfaces, including an outgoing wash. Unloaded hosts release immediately. | Rebuild from the saved gradient stops and measured raster when visible. The original gradient covers the first decode. Up to two opaque surfaces are resident during a tint crossfade. |
| `UiShadow` (SurfaceShadow, Detail text, SkylinePanel, card-menu glow) | Detach each DropShadow.Mask and dispose the app-owned DropShadow/visual graph. GetAlphaMask returns a XAML-owned cached brush: drop our reference, never Close it (that would permanently break resumed shadows). XAML releases its mask backing on unload/platform suspend. Unloaded hosts also release immediately. | Recreate from host/mask/settings only when loaded and visible again; text sizing and themed focus-glow settings are preserved. |

**The disk art cache is unchanged.** `ApplicationData.LocalCacheFolder/art` still has its existing
512 MB cap / 400 MB trim target, keyed by the existing artwork identity. Background/suspend and
playback do not delete, evict, move, or clear those files. Resume and Back use `Artwork.FileAsync`
/ `ReadAsync`: a cached image is decoded locally without refetching it. A cache miss still uses
the normal downloader. Existing card/logo decode widths/heights remain in logical pixels;
Calendar continues to take its poster decode width from the measured themed layout. The newly
bounded backdrop decode also reduces foreground memory.

`App` closes the UI residency gate synchronously before awaiting the existing idempotent player
suspend shutdown. Then the existing off-thread WinRT-finalizer backstop runs (bounded wait, capped by the remaining
OS suspend deadline with time reserved for Trim/Complete), and
`PlaybackResources.ReleaseIdle` invokes the existing Bale-owned-device IDXGIDevice3::Trim path
**after** UI release. No compositor device is borrowed or trimmed. A generation check prevents
late shutdown/trim from affecting a quickly resumed foreground app. Resuming dispatches to the
UI thread; an app still off screen does not restore art. LeavingBackground restores visible art
and preserves the existing stopped-player Retry behavior.

PlayerPage waits for PageFrame's outgoing fade, then releases the underlying UI before
allocating its attempt's player/decoder/presenter. It stays released through play, pause, seek,
in-page retry/replan and an in-player error/Retry screen. Root navigation away from PlayerPage
(Back, end-of-playback return, or another-page error/replan) opens the playback gate and restores
the incoming page. Background and player gates are independent: resuming to the stopped player's
Retry screen must not refill hidden Browse/Detail art. There is no pause event subscription.

## Diagnostics and acceptance (parent on console)

`scripts/bale-debug.sh mem` now includes:

```text
UI residency: background|playback|foreground releases=… resumes=… resident images=… surfaces=… shadows=… samples=…; released …; restored …
UI lifetime: live pages=… Detail=… Detail models=… Detail created=…; registered recipes images=… surfaces=… shadows=… samples=…; rav1g-prewarm=requested|not-requested
```

`images` counts registered active bitmap sources (decoding or decoded), `surfaces` counts explicitly
owned LoadedImageSurfaces (including masks/pending/retiring art), `shadows` counts DropShadows,
and `samples` counts pending tint samples. Released totals accumulate through overlapping gates;
restored counts are requests initiated for visible hosts, not bytes or a claim of decode completion.
The debug worker reads a UI-thread snapshot, so it does not dispatch into a suspended UI. Existing
App/Xbox memory and `Playback resources: … trimmed=… owned D3D11=…` lines remain.
The lifetime line is **DEBUG_SERVER only**, uses weak references and no reflection, and can count
collected wrappers directly on the debug worker even when the UI is suspended. Pages are identities
visited by all PageFrames (including the nested shell frame). Detail models are page-owned
`EpisodeView`, `CastView`, `TrailerView` and `CardView` artwork models; the Core data-only feed cache
is not counted as an artwork model. Registered counts are live **recipes** (one per bitmap/backdrop
host, each configured shadow, and tint host), while resident surface/shadow counts describe the
actual current/pending/retiring native objects. They are not byte measurements. Resident counts
are UI-thread snapshots refreshed on foreground layout/navigation, including before the first
background/playback release; weak lifetime counts are current at each `mem`, including `mem gc`.
Safe lifecycle logs are `ui resources: suspend released images=N surfaces=M shadows=… samples=…`,
`ui resources: resume restored …`, and the corresponding `playback released` /
`playback-return restored` triggers. They contain no artwork URLs or media names.

1. Install the **normal push-CI debug build**. Fresh launch at profiles, record `mem`. Open Browse/Home,
   wait at least 20 s after real input (the console throttles after ~10–15 s), then record `mem`.
   Foreground images should be present; bounded backdrops may already lower the former ~303 MiB.
2. Open the other app to background/suspend Bale. Record Bale's App/Xbox memory using the debug
   endpoint during EnteredBackground if available, or the platform's suspended-process accounting.
   A fully suspended process may not answer HTTP: do not relaunch it to obtain a suspended reading.
   Expect a release log, a `background` UI snapshot with **resident images/surfaces/shadows/samples=0**,
   and App memory moving toward **~75–120 MiB** without `mem gc`. Trim counts describe Bale-owned
   devices only and may stay unchanged when none exist; `owned D3D11=0` should remain.
3. While Bale **stays suspended**, measure the other app at the same input-idle offset. Its GPU work
   must return to the profile-picker baseline (~18.8 ms busy/frame and ~1.4 ms texture-heavy pass),
   rather than ~50.6 / ~19 ms. Freed object counts or a successful build alone do not pass this test.
4. Return to Browse: expect `resume restored`, visible art reloading from local disk, the same focus,
   selected tab and vertical/horizontal scroll offsets. Move through offscreen rails, switch cached
   tabs, open Detail and Back, checking posters, logos, ambient tint, crossfades and shadows. Repeat
   steps 1–3 on fresh Detail with no playback (previously ~317 MiB), then after several Detail/Back
   trips. Use screenshots and real key/press input; FocusRetry and RailScrollState must still work.
5. From Detail, record `mem`, then play a 4K VP9 item. After the player fade, expect `playback released`,
   a `playback` UI line with resident art/surface/shadow/sample counts zero, and App memory lower by
   the former UI share (roughly 300–500 MiB against the owner's ~1358 MiB baseline, content/cache
   dependent). At equal input-idle offsets compare memory while opening/playing. Pause/resume must
   be instant and must **not** change UI release/restore counters or refill hidden art. Back/end/
   navigation away must log `playback-return restored` and reload only the visible returning page.
6. Repeat with native MP4/HLS, FFmpeg/system HEVC/VP9, AV1 8/10-bit, text and bitmap/PGS
   subtitles. Background during playback must still stop media, release display resources and trim;
   returning shows Retry, with hidden art still released. Retry must recreate playback/subtitles.
   Back from Retry must restore Detail correctly. Also try a quick app switch during shutdown and
   Back during opening: stale work must not erase resumed art, reset navigation/focus, or trim a new
   player. Verify debug server `where`, `navlog`, `mem`, and the existing player counters still work.

Local validation: the platform-independent registry tests cover idempotence, weak ownership,
late registration, both orders of background/player gating, lazy restore, stale generations,
suspend-deadline budgeting and
cleanup failures. The changed services can also be C#-compiled on Linux against the real UWP
projections; full XAML/Native AOT packaging is covered by push CI. No console verification is
performed by the implementation agent.

### Detail / Back acceptance (parent on console)

1. Install the normal push-CI debug package and **fresh launch**. Open Home, wait for artwork and
   reads to settle, then record `scripts/bale-debug.sh mem` and a screenshot. Use the same wait after
   input for every reading (at least 20 s for the console's input-idle state). Record App/Xbox memory,
   UI resident/registered counts, live Detail/pages/models and the prewarm flag.
2. Open **10 different titles from Home**, leave each with real Back input, wait at Home for the
   fade/reads/idle interval, and run `mem` after **each** trip. Include a series, cast/trailers and
   lower rails. Expect one `ui resources: detail retired …` log for each departed Detail. Home's
   card, focus, vertical position and rail offsets must remain the same; repeat with gamepad A/B.
   Resident images/surfaces/shadows should return to the Home set instead of growing per title.
3. After trip 10 run `scripts/bale-debug.sh mem gc`, then `mem` again after layout settles. At Home,
   **live Detail=0 and Detail models=0** should hold after GC; created should be at least 10.
   Registered recipes should return to Home plus the existing small bounded marquee cache,
   rather than increase for every departed Detail. Counts before forced GC may include wrappers
   awaiting collection, but terminally retired art must already be empty. **App memory must return
   close to the fresh Home reading plus a small bounded cache, not remain around 550+ MiB.**
   A passing object count with high native memory still fails the memory acceptance target.
4. Repeat on a fresh launch with titles that do not request AV1 prewarm, then with an eligible AV1
   title. Record the flag and native ledger separately; a one-time bounded playback cache is distinct
   from growth across ten titles, and does not explain away failure of the non-prewarm run.
5. Verify Detail → Player → Back, Detail → Person → Back, related-title push/replacement/return to
   the starting title, and collection navigation. Check hero-action memory, episode/season choices,
   cast/trailer/related/collection return cards, scroll anchoring, logos, backdrop, tint and shadows.
   Press Back during a slow initial load and during an art crossfade: late reads must not refill a
   retired page or steal focus. Repeat the existing suspend/playback residency checks above.

Linux coverage adds terminal owner cleanup (including unrealized/replaced/late resources and cleanup
failure), overlap with both global gates, weak debug page/model/recipe tracking and logo fit sizing.
The full existing residency suite still applies. Windows XAML/CsWinRT/Native AOT build validation is
CI's responsibility; this document does not claim console acceptance from a build or test pass.

### Console check (0.2.843, 2026-11-30)

Detail / Back acceptance steps 1–3, debug build, Bale Test profile, 10 different titles from one Home rail, `mem`
20 s after each Back. Compared with the same run on 0.2.826 (2026-11-29):

| | 0.2.826 | 0.2.843 |
|---|---:|---:|
| Home after launch | 354 MiB | 300 MiB |
| After trips 1–10 | 563–717 MiB | 453–530 MiB |
| After trip 10 | 669 MiB | 511 MiB |
| After `mem gc` | 554 MiB | 487 MiB |

- Pages are collected: after `mem gc`, live Detail=0, Detail models=0, Detail created=10; ten `detail retired`
  log lines. Before GC, one or two departed pages wait for collection.
- Memory levels off from trip 5 (about 510–530 MiB); it no longer swings up to 700+.
- Not met: the target of Home plus a small cache. About 185 MiB stays after GC (non-GC 440 MiB), most of it
  added on the first visit (+150 MiB). Registered images went 229 → 243 only because Home's rail scrolled to
  card 11. With pages and models gone, the rest is outside Bale's object graph (XAML/compositor or system
  caches, or native heap that isn't returned); next step is to find which.
- Focus returned to the same card after every Back.
- Follow-up: the cost is on the return to Home, from any page; see "Home re-entry bisect" below.

### Console check (0.1.491, 2026-11-14)

- Playback start released 270 images, 2 surfaces and 2 shadows. A 4K HEVC system-decoder playback
  then ran at 790 MiB app memory.
- Back on Detail: 247 MiB, art restored lazily (30 images within seconds), focus on Resume, backdrop,
  logo and cast photos visible.
- Browse → card in a lower rail → Detail → play → Back → Back: focus returned to the same card
  (same rail and index), hero and posters restored.
- Not yet checked on console: art restore after a real suspend/resume.
- The suspended-Bale GPU slowdown of another app is not caused by this memory (it persists after
  the release; the owner accepted it, see the bale-projects console rule).

## Home re-entry bisect (debug build, 2026-11-30)

Console readings that started this (debug build, `mem`, App memory = process commit):

- Fresh launch: Home ~295 MiB; scrolling all 12 Home rows adds nothing. Detail ~285, Settings ~281 MiB (Home's
  cached shell underneath, out of the visual tree).
- **Back to Home from any page adds 140–180 MiB within 1–2 s** (handles briefly double, ~1500 → 3100), settling at
  ~445 MiB, which survives `mem gc` (non-GC ~413–428). Later round trips add ~10 MiB each.
- The return logs `Shell: navigated to`, `Home events: subscribed` and two `Home: quiet refresh` / `Home: loaded 12
  rows`. MaskedArt surfaces go 2 → 0 while Home is covered and are recreated on return; shadows briefly 3–7.

### What a return does (the suspects)

The root `PageFrame` puts the cached `ShellPage` back into the tree, with the outgoing page still there for the
500 ms fade, and the shell's whole subtree is loaded again: XAML and Composition rebuild its render state. None of
the switches below can turn that off; it is what remains when every switch is off. On top of it:

1. `BrowsePage.Loaded` creates a new tint wash and a new `MaskedArt` (mask surface plus backdrop decode); every
   `UiShadow` host recreates its drop shadows on Loaded.
2. Home is shown again: the events socket subscribes, and its subscription asks for a quiet read.
3. PageFrame's prepare restores focus (`RestoreHomeFocusAsync`: remembered card, rail pin, row pin), then the
   deferred return refresh reads Home: the second quiet read.
4. Each quiet read parses Home and updates every row and card model (`RowView.Update`, `CardView.Update`): every
   realized card is told `PropertyChanged("")`, so x:Bind re-reads all its properties, including new badge lists.
   The marquee refreshes (facts, badges, logo, backdrop, tint).
5. Artwork URLs carry a signature the server reissues per window (silo-server `internal/artworkurl/artworkurl.go`,
   `internal/s3client/client.go`). Revisioned art (`original.<revision>.webp`-style keys) keeps its URL for a UTC day
   (45 min with Cloudflare token delivery, `verify=`: a quarter of the default 3 h token). Art without a revision in
   its key (older `original.webp`-style keys) keeps it for 15 minutes when the server serves it itself, but gets **a
   fresh URL on every read** when it comes straight from S3/Cloudflare ("a zero window issues a fresh URL"). **Before this
   change** every changed URL replaced the card's `BitmapImage` (a new decode, the old one waiting for collection),
   and a re-signed marquee backdrop got a second decode with a 500 ms crossfade and a new tint sample. With such art
   that happened for every affected card on both quiet reads of every return: the likeliest single cause of the
   +150 MiB, and of the doubled handles (hundreds of cache-file reads and decodes at once). `art-reuse=off` confirms
   or rules it out.
6. After a background or playback release only: residency scans restore visible art on layout passes.

**Fix kept on by default (all builds):** artwork is compared by its stable identity (`ArtworkIdentity`: host and path,
DiceBear avatars with their query), the identity the disk cache has always keyed files by. A re-signed URL keeps the
card's decoded bitmap, the shown backdrop and the cached tint colour; only the bitmap's reload URL moves to the newest
signature (`Artwork.RefreshSource`), so a later residency restore or download uses a valid one. A different path (a
new image revision or another image), a different drawn width, or art that comes or goes still loads anew. An image
replaced in place under the same path was already served from the disk cache by this identity, so nothing shows older
art than before. Home still re-reads on every return, and focus/scroll restore is unchanged. `card-art-resigned`
counts the cards a read re-signed; `art-reuse=off` brings the old comparison back for the A/B.

### Switches (`scripts/bale-debug.sh reentry`)

DEBUG_SERVER switches only (`Services/DebugReentrySwitches.cs`), memory only: `home-tree=off`, all others `on`
after a restart (production behavior, owner trial 2026-12-01). `reentry` prints them,
`reentry name=off [name=on …]` changes any of them (the `mem` output's `Reentry:` line repeats the state),
`reentry reset` restores those defaults. "Returning" means the cached shell came back on
Back (from Detail, Settings, a person or catalog page, the player); a Browse page counts as returning from its second
Loaded and stays so for the rest of its life (a tab switch creates a new page). Switches are read when the work
happens, so set them right after launch, before the Back being measured.

| Switch | `off` on a returning Home / shell | Visible side effects while off |
|---|---|---|
| `read` | Quiet reads keep the rows Home has: no request, nothing applied (`Home: re-entry read skipped`) | Home stops updating |
| `apply` | Quiet reads still run, but their rows don't reach the rails, marquee or focus (`Home: re-entry apply skipped`) | Same |
| `notify` | Row and card models take the new rows without `PropertyChanged`: x:Bind keeps the old values | Stale progress/badges |
| `art-reuse` | **Global A/B of the fix**: cards, backdrops and the tint cache compare by full signed URL again, everywhere | None (costs only) |
| `watch` | No events socket on a returning Home: no `Home events: subscribed`, no subscription-triggered read | No live updates |
| `marquee` | `ShowMarquee` does nothing: text, facts, badges, logo, backdrop and tint stay as they were | Marquee frozen |
| `backdrop` | No `MaskedArt` on a returning Home: no Composition graph, mask or backdrop decode | No marquee art |
| `tint` | No wash and no tint sampling on a returning Home | No tint |
| `shadows` | `UiShadow` hosts inside the returning shell recreate no drop shadows (any tab) | No shadows |
| `fade` | The shell cuts in once prepared instead of the page fade (root frame) | No fade |
| `overlap` | The outgoing page is unloaded before the shell enters, so the two are never in the tree together | Blank until prepared |
| `focus` | No return focus restore, and the return refresh doesn't re-focus either; Down from the top bar still works | Focus not restored |
| `rail` | Return focus restore without re-pinning the card's rail or the page (offsets stay) | None |
| `residency` | No visible-art restore scans under the returning shell (they run only after a background/playback release) | Art may stay empty |
| `shell-cache` | Nothing any more: the bar, the tabs and what they know are Rust's and outlive the page (see "`shell-cache=off`"). The name is still accepted | None |
| `home-tree` | **Production default (`off`)**: the cached shell stays, but Home drops its rails/cards and art while covered and rebuilds from held rows on return. `on` keeps the old cached tree for A/B. See "Home rebuild default" | Art decodes again; rows build as they come on screen ("Virtualized Home return") |

Library and For You Browse pages are never ablated; `shadows`, `fade`, `overlap` and `residency` act on the returning
shell whatever its tab, `art-reuse` on every page at once. `home-tree` is read when the shell is left, not when it returns.

### `mem` lines for the bisect

```text
UI lifetime: … ; cards=A/C rows=A/C bitmaps=A/C shells=A/C browse=A/C (alive/created)
UI activity: shell-return=… home-read=… home-apply=… row-update=… card-update=… card-notify=… card-art-new=…
  card-art-resigned=… watch-start=… watch-stop=… bitmap-fill=… bitmap-release=… backdrop-show=… backdrop-resigned=…
  surface-created=… surface-disposed=… art-graph-created=… art-graph-disposed=… wash-created=… wash-disposed=…
  tint-sample=… shadow-created=… shadow-disposed=… residency-scan=… rail-attach=… shell-uncached=… shell-restored=…
  shell-retired=… home-seeded=… home-tree-detached=… home-tree-rebuilt=…
Reentry: read=on apply=on … residency=on shell-cache=on home-tree=off playback-teardown=on
```

(`UI activity` is one line.) `cards`, `rows` and `bitmaps` are weak counts, alive now / created since launch, of
`CardView` models (every page, Detail included), Browse `RowView` models and `Artwork.Load` BitmapImages; `shells` and
`browse` of ShellPage and BrowsePage instances (by identity; they count in `live pages` too). Activity counters are
totals since launch; compare two readings:

- `shell-return`: cached shell returns. `home-read` / `home-apply`: Home reads started / applied to the rails.
- `row-update`, `card-update`: updates of existing row and card models (not their creation). `card-notify`: card
  `PropertyChanged` events delivered to a realized container's bindings.
- `card-art-resigned`: card updates whose image URL changed only in its signature, counted whether or not `art-reuse`
  keeps the bitmap; `card-art-new`: existing cards that replaced (or dropped) their bitmap.
- `bitmap-fill` / `bitmap-release`: Artwork decodes requested / residency releases.
- `backdrop-show` / `backdrop-resigned`: `MaskedArt` new image requested / same image re-signed (Home, Detail,
  Requests). `surface-created` / `surface-disposed`: its LoadedImageSurfaces (mask and art).
  `art-graph-created` / `art-graph-disposed`: its Composition graphs.
- `wash-created` / `wash-disposed`: tint washes; `tint-sample`: tint colours decoded (cache misses).
- `shadow-created` / `shadow-disposed`: DropShadows of every `UiShadow` host.
- `residency-scan`: visible-art restore scans. `rail-attach`: Browse row rails attached, one per row ListView;
  growth on a return means the row containers were rebuilt.
- `watch-start` / `watch-stop`: Home events socket subscriptions.
- `shell-uncached` / `shell-restored` / `shell-retired` / `home-seeded`, `home-tree-detached` / `home-tree-rebuilt`: the
  two experiments below. `shell-return` counts cached returns only.

### Console bisect plan (parent)

Memory does not come back down after a return, so every experiment starts from a **fresh launch** (same profile,
same Home, same Detail title, `mem` 20 s after the last input). Per run: launch → Home, wait, `mem` (H0) → set the
switches → open the title and wait, `mem` (D) → real Back (`press b`), `mem` at once (peak and handles) and again
after 20 s (H1) → `mem gc` (H1gc). Record App memory, non-GC, Handles and the activity deltas H0 → H1.

1. **Baseline**, this build, all on (the fix included). Compare H1 with the ~445 MiB from before. The deltas say
   what the return did: two `home-read`/`home-apply`, `card-notify` ≈ realized cards × 2, `card-art-resigned`
   (cards whose URL the two reads re-signed), `card-art-new` and `bitmap-fill` (≈ 0 now unless art really changed),
   `backdrop-show`, `surface-created`, `shadow-created`, `rail-attach` (0 if row containers survived).
2. **The old art comparison**: fresh launch, `reentry art-reuse=off`, same run. If H1 goes back to ≈ H0 + 150 with
   `card-art-new` and `bitmap-fill` up by about `card-art-resigned`, re-signed art was the cost and the default fix
   removes it; check trips 2–5 the same way (step 5). If both runs match, the fix isn't the answer: go on.
3. **Whatever the baseline still adds**, everything app-level off: `reentry read=off watch=off notify=off
   marquee=off backdrop=off tint=off shadows=off focus=off rail=off`. If H1 doesn't move, Bale's return work is not
   the cost: go to 4. If it drops, halve the set on the next fresh launches: {`read`, `watch`, `notify`} against
   {`marquee`, `backdrop`, `tint`, `shadows`} against {`focus`, `rail`}, then single switches. `apply=off` separates
   a read from its projection; `notify=off` separates the projection from binding updates.
4. **The page swap**: `overlap=off`, then `fade=off`, then both. A smaller H1 points at the two-page peak
   leaving a high-water mark rather than at the shell itself.
5. **Repeat the winner** for trips 2–5 (the ~10 MiB per later trip), and once via Settings (no Detail art) to
   separate Detail's own retirement from the shell's return.

Reading the result:

- `art-reuse` matters: the fix stands as shipped (on by default); verify on the console that posters, backdrop
  crossfades and tint still change when the art really changes (another title, a new revision).
- Only `overlap`/`fade` matter: avoid having both pages loaded at once on Back (e.g. drop the outgoing page before
  the shell enters, keeping the fade on the shell alone).
- Nothing matters: the cost is the cached shell re-entering the tree. Next experiments (not built): keep the
  covered shell in the tree but collapsed instead of removing it after the fade; release Home's art while it is
  covered, as under the player, and restore visible art lazily on return; or stop caching the shell and rebuild Home
  from data on Back, as Detail does.
- `notify` matters: binding churn. `CardView.Update` builds new `CornerTop`/`CornerBottom` lists on every refresh,
  so every realized card regenerates its badges; keeping unchanged lists would avoid it.
- `read`/`apply` matter but `notify` doesn't: the read itself or row/card reconciliation.
- `watch` matters: the socket (TLS and its own HTTP handler) or the second read it triggers.
- `marquee`, `backdrop`, `tint` or `shadows` matter: that Composition work on return.

No console result yet; record runs here.

### Bisect results (0.2.844, 2026-11-30)

Fresh launch each run, Bale Test profile, one Detail round trip from Home's second row, no playback:

| Switches | Home | Back +2 s | Back +20 s | After `mem gc` |
|---|---:|---:|---:|---:|
| none (fix on) | 294 MiB | 484 | 468 | 464 |
| every app-level switch off (read, watch, notify, marquee, backdrop, tint, shadows, focus, rail, residency) | 290 | 462 | 461 | 460 |
| `fade=off overlap=off` | 291 | 457 | 458 | 455 |

- `card-art-resigned=0`: this server's artwork is revisioned, so the stable-identity fix (on by default) changes
  nothing here; keep it for servers whose art is re-signed on every read.
- No app-level switch and neither transition switch moves the cost. What is left is XAML putting the cached
  shell back into the tree (or the platform's own caches on that first return), which no switch covers. It is
  paid once per process; later round trips add about 10 MiB each.
- Next experiments, not built: a non-cached shell (rebuild on return) to see whether the cached tree is the
  owner; and measuring memory during playback after a return against playback from a fresh launch, to see
  whether playback's UI release gives it back.
- Playback after a return (0.2.844, same 1080p HEVC title at 10 min, hardware decode, 25 s in): from a fresh launch
  508 MiB; after one Detail round trip to Home first, 625 MiB. Playback's UI release (resident images/surfaces/
  shadows 0 in both) does not give the return cost back: about 117 MiB of it stays during video.

## Memory pressure (debug build, 2026-11-30)

The first return to the cached Home leaves ~170 MiB that none of Bale's own pages, cards, images or shadows hold (bisect
above): it sits with the XAML framework, the compositor or the graphics stack inside the process. Memory like that may be
a cache the platform trims when the app runs short, or it may be held for good. `mem pressure` creates the shortage on
purpose so a console run can tell which. DEBUG_SERVER builds only (`native/bale-app/src/debug_server/memory_pressure.rs`;
the request forms and limit arithmetic are in `memory_pressure/plan.rs`, tested on Linux). Memory only: nothing is held after a restart.

| Command | Effect |
|---|---|
| `scripts/bale-debug.sh mem pressure <MiB>` | Holds that much more native memory, 1–4096 MiB per request; requests add up. 64 MiB zeroed blocks from the system's allocator (not Bale's, whose count they would swell) with one byte written per 4 KiB page, so every page is committed, private and resident. |
| `scripts/bale-debug.sh mem pressure gpu <MiB>` | The same as D3D11 textures on a Bale-owned device: RGBA8, 4096 wide, at most 64 MiB each, each cleared on the GPU and waited for. It reuses bale_gpu's debug memprobe ABI (`bale_memprobe_*`, docs/gpu-tone-map.md), so no native code was added. The device starts with memprobe's two 64 MiB copy-timing textures, which count toward the first GPU request, so that request must be at least 128 MiB. Each step also times one 64 MiB copy (the reply's `gpu:` line, with the DXGI budget). A failed step frees all GPU pressure. |
| `scripts/bale-debug.sh mem pressure release` | Frees all of it, blocks and device. |
| `scripts/bale-debug.sh mem pressure` | What is held, App memory and its level, and the platform's memory events. |

Rules:

- **Ceiling: AppMemoryUsageLimit − 200 MiB** (3128 MiB on the Series X). A request that would take App memory past it is
  refused before anything is allocated (HTTP 409; the reply says how much fits now). Every 64 MiB chunk checks again, so
  a request can stop early (`stopped early: the next chunk would cross the ceiling`) and keep what it took. CPU and GPU
  pressure share the ceiling: textures count in the same 3328 MiB pool (docs/gpu-tone-map.md, "Measured limits").
- **Held pressure goes by itself** when keeping it could end the app: on `AppMemoryUsageLevel` OverLimit, on an
  `AppMemoryUsageLimitChanging` to a limit whose ceiling App memory is already above (going to the background), or when
  App memory comes within 100 MiB of the limit (a 500 ms watch runs while anything is held). Each logs
  `Memory pressure: released … (reason)`. Don't navigate while pressure is held: a Home return adds 140–180 MiB within
  1–2 s (above), and a jump faster than the watch can still reach the limit.
- Requests run on a dedicated worker thread, never the UI thread, so XAML stays free to react. They share the media-probe
  gate (409 while memprobe or a playtest runs), and `memprobe` refuses while pressure is held. Release needs no gate and
  stops an allocation in flight before its next chunk.

A request answers with what it did and the new state:

```text
cpu +512.0 MiB in 8 chunks (… ms)
Memory pressure: held 512.0 MiB (cpu 512.0 MiB in 8 blocks · gpu 0.0 MiB) · App memory without it … · ceiling 3128.0 MiB (limit - 200 MiB) · room …
App memory: … of 3328.0 MiB · level …
```

`mem` now has these lines (the first one gained `level`):

```text
App memory: … of 3328.0 MiB · non-GC … · level Low|Medium|High|OverLimit
Memory pressure: held … (cpu … in N blocks · gpu …) · App memory without it … · ceiling … (limit - 200 MiB) · room …
Memory events: increased=… decreased=… limit-changing=… · last: <event>, N s ago
```

- `of …` is `AppMemoryUsageLimit` and `level` is `AppMemoryUsageLevel`. `non-GC` still includes the pressure.
- **App memory without it** is App memory minus what the tool holds: Bale's own memory, the number to watch.
- `Memory events` counts `AppMemoryUsageIncreased` and `AppMemoryUsageDecreased` (raised when the level changes) and
  `AppMemoryUsageLimitChanging` since launch, with the last one and its age. Each event is also logged from launch,
  with or without pressure: `Memory event: usage increased to Medium at … of … (pressure …, without it …)` or
  `Memory event: limit changing … -> … at …, level … (pressure …)`. Requests log `Memory pressure: …` lines.
- memprobe saw the level go from Low to Medium at ~1.7 GB and to High only at ~3.2 GB (docs/gpu-tone-map.md), which may be
  above this ceiling. If `level` never reaches High at the ceiling, that is why; a smaller headroom is one constant
  (`HEADROOM` in `memory_pressure/plan.rs`) and the owner's call.

### Console procedure (parent)

Same conditions as the bisect: a fresh launch for each run, Bale Test profile, the same Home, no playback, and every
reading 20 s after the last input (debug calls are not input; the console throttles 10–15 s after input). Follow the log
(`scripts/bale-debug.sh log`) in a second terminal for the `Memory event:` and `Memory pressure:` lines.

Run A, with a return:

1. Fresh launch to Home, wait, `mem` (H0). Expect level Low and nothing held.
2. One Detail round trip from Home's second row (`open <id>`, wait, then a real `press b`), wait, `mem` (H1, about
   H0 + 170 MiB).
3. `mem pressure 512`, then `mem` at once and again after 20 s. Repeat in +512 MiB steps while the reply shows room, then
   finish with `mem pressure <MiB>` a little under the room left (e.g. room − 20) to stand just below the ceiling. For each
   step record App memory, **without it**, level and the events.
4. Hold at the ceiling for 60 s with `mem` every 20 s.
5. `mem pressure release`, then `mem` at once, after 20 s, and `mem gc`: does memory that left stay away once the
   pressure is gone, or come back?

Run B, without a return: fresh launch to Home, wait, `mem` (H0), then the same steps 3–5 with no Detail trip.
Run C (optional): run A with `mem pressure gpu 512` steps (the first at least 128 MiB), in case texture pressure acts
differently from CPU pressure.

Reading the result:

- **Without it** falls by most of the ~170 MiB in run A and not in run B: the return cost is something the platform gives
  back under pressure, not memory Bale loses for good.
- **Without it** stays at H1 all the way to the ceiling: it is held, at least up to this ceiling. Go on with the next
  experiments under the bisect results (a non-cached shell, playback after a return).
- It falls only once the level reaches High, or right after a `Memory event`: that level or event is the trigger; note the
  App memory at which it happened.
- Run B falls too: the platform also trims what a fresh Home holds, so compare the size of the two drops, not whether
  there is one.

No console result yet; record runs here.

### Memory pressure result (0.2.845, 2026-11-30)

Run A: fresh Home 296 MiB → one Detail round trip → 455 MiB, then `mem pressure 512` five times (held 2560 MiB):
"App memory without it" stayed 456–459 MiB at every step and after 20 s idle, through the platform's
`usage increased to Medium` (≈2.0 GB) and `usage increased to High` (≈3.0 GB) events and a 60 s hold at High.
After `mem pressure release`: 453 MiB, level Low. The Home return cost is not a cache the platform gives back
under pressure; it stays until the process ends. Run B (no return) wasn't needed: nothing moved in run A.
Next: the non-cached shell experiment.

## Fresh shell and Home tree (debug build, 2026-11-30)

Historical experiment/procedure below describes 0.2.846 defaults. Since the owner's 2026-12-01 trial,
`home-tree=off` is production behavior in every build; only the A/B switch remains debug-only.
See "Home rebuild default" for current defaults and comparisons.

Everything Bale owns is freed after a Home return (bisect above), playback's UI release doesn't give the cost back, and
neither does memory pressure. What is left is the hypothesis that XAML putting the cached shell's large tree back into the
root Frame is what keeps the ~160 MiB. Two `reentry` switches test it (DEBUG_SERVER builds only, memory only, both `on`
after a restart, read when the shell is **left**: set them before the round trip):

- `scripts/bale-debug.sh reentry shell-cache=off`: no cached shell. Back builds a new ShellPage and Home page.
- `scripts/bale-debug.sh reentry home-tree=off`: the cached shell stays; only Home's rails and cards are dropped while
  it is covered and built again on return.

With both `on`, debug builds behave as before and release builds contain none of it (`DebugShellCacheTests` checks the
release view of the touched pages).

### `shell-cache=off`

This experiment is over since the shell is drawn and run by Rust: a new ShellPage would show the same bar over the same
state, so there is nothing left to compare. The switch is still accepted and `reentry` says
`shell-cache=does-nothing-any-more`; its counters and log lines are gone. What follows is how it worked.

- **Leaving** (`ShellPage.OnNavigatedFrom`, any page pushed over the shell: Detail, Settings, the player, a person or
  catalog page, Change Account…): the shell sets its `NavigationCacheMode` to Disabled. While a page still has its Frame
  that removes its cache entry at once (microsoft-ui-xaml `Page_Partial.cpp` → `Frame::RemovePageFromCache` →
  `NavigationCache::UncachePageContent`), so Back creates a new ShellPage; the new one is `Required` from its XAML and is
  cached as usual until it is left in turn. The dropped shell leaves a data-only hand-over (`DebugShellHandoffs`): its
  root tabs, the selected one, the Search / Settings / profile-menu return flags, the library-collections probe result
  and, if Home was showing, Home's rows as read and where its rails stood (remembered card, each row's remembered card,
  each rail's horizontal offset, the page's vertical offset, the marquee's card). Sign-out, Switch Profile and a shell
  left before its tab bar was built leave none; the next shell then starts as a first entry does (Home read again).
- **Back**: the new shell takes the hand-over (only a Back to a new ShellPage, for the same session and profile, once;
  any other shell navigation drops it). It builds its tabs from it (no library-tabs read), opens the same root (Home on
  the way back from Settings, as the cached shell does), and its Home builds its rails from the handed-over rows (no Home
  read). Return focus then runs the usual `IRestoresFocus` path: the other rails' offsets and the page's vertical offset
  are put back without animation, then the remembered card is focused and pinned as on a cached return. The return
  refresh (one quiet read once focus is back) and the events socket run as on a cached return.
- **The dropped shell** retires once its fade has unloaded it: Home's card bitmaps released (`UriSource=null`), its rails'
  ItemsSource cleared and models dropped, `UiResidency.RetirePage` over the whole shell (backdrop, tint, shadows, reload
  recipes), tab bar cleared. After `mem gc` it must be gone: `shells=1/N` (alive 1).
- **If the Frame kept it anyway** (the uncache did not take): Back hands back the retired shell, which logs `Shell: the
  Frame kept the dropped shell (its cache entry was not removed); rebuilding it`, makes itself cached again and rebuilds
  its tabs and Home from the hand-over. `shells` created stays 1 and `shell-return` counts it. Such a run measured
  nothing about a fresh shell: report it instead of its memory.
- **Not kept** by a fresh shell: Search comes back empty (no query); a library tab comes back on its Recommended page,
  For You on Recommendations (not a section or saved list opened from its dropdown), and both, like Calendar, read their
  rows again and focus their first card; a Requests page pushed inside the shell; personal-list sort/filter picks; an
  open dropdown. The profile header's subtitle is read again (one small request). Home's art decodes again from the disk
  cache, as on a first Home.

### `home-tree=off`

- **Leaving**: when Home's page unloads with its shell (after the fade), it records where its rails stood, releases the
  cards' bitmaps, clears the rails' ItemsSource and drops the row and card models. The marquee (text, logo), the tint
  colour and the rows' data stay. A late Unloaded of a page already back in the tree changes nothing.
- **Back**: at the start of the next Loaded, before the marquee art is created, Home builds the rows and cards again from
  the rows it holds (no read), reattaches them and puts back the remembered cards; offsets and focus follow as above.
- A tab switch or a Requests page pushed inside the shell also drops a Home page this way (it is discarded anyway).

### Counters, logs and timing

- `mem` → `UI lifetime: … shells=A/C browse=A/C (alive/created)`. A fresh launch at Home reads `shells=1/1 browse=1/1`.
- `mem` → `UI activity`: `shell-uncached` (shells dropped from the cache), `shell-restored` (fresh shells that took a
  hand-over), `shell-retired` (dropped shells that released their tree), `home-seeded` (fresh Homes built from handed-over
  rows), `home-tree-detached` / `home-tree-rebuilt`. Every rebuild also adds one `rail-attach` per row and one
  `bitmap-fill` per card.
- Log lines: `Shell: dropped from the page cache (shell-cache=off) handoff=kept|none`, `Shell: dropped shell retired
  rail-images=N images=… surfaces=… shadows=… samples=…`, `Shell: fresh shell restored tab=N home-rows=kept|none`,
  `Home: seeded N rows from the dropped shell (no read)`, `Browse: rebuilt rails offsets restored=N/M waiting=W`, `Home: tree detached
  (home-tree=off) rows=N images=M`, `Home: tree rebuilt rows=N (home-tree=off)`.
- `navlog`: every Back to the shell (switches on too) adds `page ShellPage return prepared ms=N shell=fresh|cached`: from
  the start of the Back until return focus has settled; the shell then fades in (300 ms since 2026-12-25). The log has the same line
  (`Shell: return prepared in N ms (fresh shell)`).

### Console procedure (parent)

Same conditions as the bisect: a fresh launch for each run, Bale Test profile, the same Home, the same Detail title, no
playback, every reading 20 s after the last input. Run 0 is the bisect's baseline (0.2.844, all on: Home 294 → Back +2 s
484 → +20 s 468 → `mem gc` 464 MiB); repeat it on this build if anything else changed. Run A: `shell-cache=off`. Run B:
`home-tree=off`.

1. Fresh launch to Home, wait, `mem` (H0): `shells=1/1 browse=1/1`, `Reentry: … shell-cache=on home-tree=on`.
2. `scripts/bale-debug.sh reentry shell-cache=off` (A) or `reentry home-tree=off` (B).
3. With real input, leave Home in a state worth restoring: e.g. `press down right right right` (the second row scrolled
   to its fourth card), then `press down right right` (the third row, its third card focused). Record `focus` and a
   screenshot.
4. `open <id>`, wait, `mem` (D). A: `shell-uncached=1`, then `shell-retired=1` once the fade is over. B:
   `home-tree-detached=1`.
5. Real Back (`press b`). `mem` at once (+2 s: peak, handles), `navlog 10` for the `return prepared` line, `focus` and a
   screenshot: the same tab, the same card focused, the second row still scrolled, the marquee on that card.
6. `mem` after 20 s (H1), then `mem gc` (H1gc). A: `shell-restored=1 home-seeded=1`, and after `gc` `shells=1/2
   browse=1/2`. B: `home-tree-rebuilt=1`, `rail-attach` up by the row count, cards created doubled with alive back to
   one Home's worth after `gc`.
7. Trips 2–5: steps 4–6 again (the bisect saw ~10 MiB per later trip). A: shells created grows by one per trip, alive
   stays 1.
8. Once through Settings instead of Detail (avatar → Settings → Back): Home comes back as after Settings on the cached
   shell, with its rows and focus.

Reading the result:

- **A: H1 near H0** (plus little): putting the cached shell back is the cost. The fix to build is a shell (or Home)
  rebuilt from data on return, as Detail already is, instead of a cached tree; A's return time says what that costs.
- **B near A**: Home's rails and cards are what costs; dropping them while the shell is covered keeps the shell cached
  and is the smaller fix.
- **A drops, B doesn't**: the cost is elsewhere in the shell's tree (top bar, panels, marquee) or the page itself.
- **Neither drops**: not the cached tree. Any Home tree built after a Detail costs it (platform or XAML caches filled on
  first use); trips 2–5 tell whether it grows.
- **A: `shells` alive 2 after `mem gc`**: something still holds the dropped shell, and A's memory includes it; find what
  before reading the numbers.

No console result yet; record runs here.

### Fresh shell / Home tree result (0.2.846, 2026-11-30)

Fresh launch each run, one Detail round trip from Home's second row:

| Run | Home | Back +2 s | Back +20 s | After `mem gc` | Return prepared |
|---|---:|---:|---:|---:|---:|
| default (cached shell and tree) | 291 MiB | 462 | 448 | 440 | 1000 ms |
| `shell-cache=off` | 301 | 377 | 341 | 336 | 1907 ms (fresh) |
| `home-tree=off` | 290 | 375 | 347 | 337 | 1641 ms (cached) |

- Confirmed: the return cost is Home's rails and cards being put back into the tree. Dropping and rebuilding
  them cuts it from about +150 MiB to about +45 MiB after GC; a whole fresh shell gains little more.
- `home-tree=off`, five different round trips: 336, 365, 370, 378, 381 MiB, then 340 after GC (default build:
  about 510 after ten, 487 after GC). The focused card came back every time, rails at the same offsets.
- Cost: the return is prepared about 0.6–0.7 s later (1.0 → 1.65–1.72 s, before the 500 ms fade).


## Playback menu teardown (production, 2026-12-01)

Owner's rule: memory during playback belongs to playback. Home's reattached rails leave about 150 MiB that bitmap
release and memory pressure do not reclaim; 117 MiB remained during video (508 MiB fresh-launch playback versus
625 MiB after one earlier Home return, 0.2.844). The 0.2.846 experiment above isolated the rails/cards as the cause.
0.2.847 introduced that tree-drop machinery **while playback covers menus**, initially leaving ordinary Home
navigation cached. The owner's 2026-12-01 trial below also rebuilds Home for ordinary navigation; the playback
teardown policy and its switch are unchanged.

### Takeover and return

- After PageFrame's outgoing fade, at `UiResidency.EnterPlayback`, before any attempt's player/decoder/presenter is
  allocated, `PlaybackMenus` tears down every registered hidden Browse feed. The shell and selected root stay cached;
  Home, library Recommended and For You Browse pages clear each rail's ItemsSource/remembered item, cards and row views,
  then the outer Rows ItemsSource. They release their model bitmap sources and marquee logo. Backdrop/tint animations
  were disposed on Unloaded; the existing art residency sweep releases all remaining images/surfaces/shadows/samples.
  It scans after teardown so its page-owned recipe lists cannot keep the dropped cards' empty bitmaps.
- What stays for Browse: Core `MediaRow`/`MediaCard` data (including Home's raw rows and local layout), the selected root,
  row/card identities, each row's remembered card, horizontal rail offsets, vertical page offset, marquee identity,
  small text/color state, and the lightweight page/shell skeleton. A first Home/For You/library read that finishes late
  stores data without constructing cards under playback. The registry holds pages weakly.
- The departing Detail already retires its owned art and clears cast, trailers, related, collection preview/cards,
  seasons, episodes and facts ItemsSources after the fade. Takeover additionally disconnects its hero, supporting
  sections, scroll content and root. Its existing `DetailReturnEntry` holds only Core data, playback selections,
  selected/shown season, episode and return focus identities, plus data-only rail/page offsets and a small teardown
  receipt (used only when playback tore down that tree, including an earlier Detail below another Detail). No departing Detail controls, artwork models or bitmaps are in the journal.
- Root navigation to a non-player opens the tree and art gates. Only the page being returned to rebuilds: Detail from
  its journal entry and disk art; Browse on its next Loaded, from held rows, then the usual `IRestoresFocus`/`FocusRetry`
  path restores rail/page offsets and remembered focus. Back to Detail keeps Home dropped until the next Back to Home.
  Home's existing playback prefetch and quiet return refresh still apply, including identity-first focus when a
  progress row moves. Detail's existing playback/series/track return rules still choose the played/next episode.
- A replacement PlayerPage for auto-play/next episode keeps the gate closed. Pause, seek, retry, replan, an error screen,
  background and suspend never rebuild menus. LeavingBackground closes a stopped player (behavior-spec PL-8), which
  uses the same return path as Back. Background-only menu residency behavior is unchanged.
- The artwork disk cache is unchanged (512 MB cap / 400 MB trim target). Returns decode from it; no disk data is cleared.
  The existing playback-start collection wait runs after teardown to reclaim abandoned XAML/WinRT wrappers before
  decoder allocations. No periodic foreground GC, new cache limit or player-buffer allocation is added; the change
  returns UI headroom in the shared 3328 MiB pool (practical playback ceiling about 1.2 GB).

### Switch, counters and timing

`reentry playback-teardown=off` restores the previous playback behavior (art release and existing Detail retirement,
retained cached Browse trees). `on` is the production/default behavior, reset on every launch. Set it **before** play;
changing it mid-playback takes effect at the next playback lifetime, not between episodes. At 0.2.847 the production
comparison used `home-tree=on shell-cache=on`. The current production/default comparison
uses `home-tree=off shell-cache=on`; use `home-tree=on` to isolate playback teardown with the old cached Home behavior.

`mem` → `UI activity` adds running totals:

- `playback-browse-detached` / `playback-browse-rebuilt`: Browse feeds whose heavy trees were dropped/restored.
- `playback-detail-detached` / `playback-detail-rebuilt`: Detail trees disconnected at takeover and rebuilt from the
  corresponding journal receipt. A return counts only if its old tree was actually torn down.

Logs include `Browse: tree detached (playback)`, `Browse: tree rebuilt (playback)`,
`Browse: rebuilt rails offsets restored=N/M waiting=W`, `Detail: tree detached (playback)` and
`Detail: tree rebuilt (playback return)`. The existing `UI residency`, lifetime and native memory lines remain.
`navlog` still gives `page ShellPage return prepared ms=N shell=cached|fresh` (before its fade); record it for
Back to Home; `page DetailPage return prepared ms=N` gives the same interval for Back to Detail. The older menu experiment measured an
extra 0.6–0.7 s for rebuilding Home; playback returns still need console timing on this implementation.

### Console acceptance (parent; no console measurements yet)

Fresh launch for every run, same profile, same Home, same 1080p title/version/start position/decoder. No input after
play starts; read `mem` **25 s into playback** (well after the console's 10–15 s input-idle throttle).

1. **Run A:** fresh launch → Home → Detail → play → 25 s → `mem`. Record App memory, non-GC, UI residency/activity,
   lifetime/native ledger. Expected: dropped Browse/Detail counters increase once, rebuilt counters stay zero,
   resident art stays zero, and playback memory is below the old 508 MiB fresh baseline.
2. **Run B:** fresh launch → Home → Detail → real Back → Home, then the same Detail → play → 25 s → `mem`.
   Expected: playback memory matches A within normal variance, below 508 MiB, without the old ~117 MiB return penalty.
   Object/counter results are not proof of freed bytes; only the console memory comparison establishes that.
3. For both, prepare a remembered Home card and scroll a different rail beforehand. Play from a Detail episode or
   trailer as well as hero Play. Real Back → Detail: focus, episode/season/version/audio/subtitle choices and other rail
   offsets survive; `playback-detail-rebuilt` increases, `playback-browse-rebuilt` stays zero. Real Back → Home:
   original card/row/marquee, other rail offsets and page position survive, `playback-browse-rebuilt` increases once.
   Capture focus/screenshots and timings from `navlog`; exercise a library Recommended root and For You too.
4. Next episode/auto-play: sample `mem` before/after advancing. Detached totals stay unchanged, rebuilt totals stay zero.
   Back only then rebuilds the menus and follows the existing series playback return landing.
5. Background/suspend during playback → resume: the player closes to Detail (behavior-spec PL-8), rebuilt like after
   Back; Back then restores Home, with focus/scroll intact.
6. **A/B control:** repeat A and B with `reentry playback-teardown=off` before play; the earlier memory gap should return
   and playback tree counters stay zero. Fresh launch/reset returns production defaults. Do one ordinary Home → Detail
   → Back and Home → Settings → Back without playback: no playback tree-counter changes; Home tree counters now increase
   under the trial default.

Linux tests execute the production playback lifetime policy (weak ownership, takeover/exit, replacement-player and
suspend/Retry behavior, independent A/B lifetime) and row/card focus restoration into new models, plus data-only return
receipts/offsets and source checks for the Windows page wiring. Windows CI compiles/packages XAML and Native AOT;
console memory, focus/scroll and timing acceptance remain the parent's verification.

### Playback teardown result (0.2.847, 2026-12-01)

Same 1080p HEVC title from 10 min, hardware decode, `mem` 25 s into playback, fresh launch each run:

| Run | During playback |
|---|---:|
| Fresh launch, old behaviour (0.2.844) | 508 MiB |
| Fresh launch, teardown on | 468 MiB |
| One Home return first, teardown off (old behaviour) | 628 MiB |
| One Home return first, teardown on | 596 MiB |
| Three Home returns with `home-tree=off`, teardown on | 487 MiB |

- Teardown works (`playback-browse-detached=1`, `playback-detail-detached=1`, art 0) and saves 30–40 MiB, but
  the Home return cost, once paid in the menus, stays through playback even with Home's tree gone. Only not
  paying it (rebuilding Home's rails on return, `home-tree=off`) keeps playback near the fresh figure.
- Back from the player: Detail rebuilt in 515 ms with Play focused; Home rebuilt in 1875 ms. From a normal Home
  card → Detail → Play → Back → Back, focus returned to the same card (row index 3/12).


## Home rebuild default (owner trial, 2026-12-01)

In every build, including production, Home now drops its heavy rails/cards after Unloaded and rebuilds from held
Core row data on Loaded. This is a deliberate Bale memory measure the official apps do not need. The 0.2.847 result
above showed that playback teardown alone cannot undo XAML's earlier Home-return cost: three returns with rebuilding
kept playback at 487 MiB, near fresh playback at 468 MiB, versus 596 MiB after one cached Home return.

The shell remains cached. The existing rebuild preserves row/card identity, every row's remembered card, all rail
horizontal offsets, the vertical page offset and marquee identity, then uses the usual return-focus path. A late
Unloaded while Home is visible again does nothing. Late reads retain data without building hidden cards. Playback
teardown (`playback-teardown=on` by default), library/For You behavior and the art disk cache are unchanged.

- `reentry home-tree=off`: production, launch and reset default; rebuild Home on every return.
- `reentry home-tree=on`: debug-only old cached Home for A/B; set before leaving Home. Playback teardown can still
  drop that tree at player takeover, as before. Restart or `reentry reset` returns to `off` (all other switches `on`).
- `shell-cache=on` stays the default; `shell-cache=off` remains the separate debug fresh-shell experiment.

At first every row rebuilt before focus restored, which made the return 1.65–1.9 s (~0.7 s over cached Home) before
the 500 ms fade. Since 2026-12-01 the rebuild builds only the rows the return shows and keeps the others as placeholders
of their measured height, so offsets and focus stay exact: see "Virtualized Home return" below. The parent measures
timing, memory and focus on the console before the owner decides whether to keep it.

Console comparison: fresh launch for each run, same Home/card/version/decoder, scroll another rail before leaving,
repeat Home → Detail → Back three times, then play and read `mem` after 25 s without input. Compare the default with
`home-tree=on`. Verify the same focused card/marquee, every rail and page offset on each return, and Home → Settings →
Back too. Default increments `home-tree-detached` / `home-tree-rebuilt`; playback counters still describe takeover.
Linux tests verify switch defaults/reset, release-path wiring and existing data-only focus/offset restoration;
Windows CI compiles/packages it. This commit has no new console measurement.

### Virtualized Home return (2026-12-01)

Owner, 2026-12-01: Back to Home from a title page or Settings felt sluggish on the console. Rebuilding every row
(~12 rows, ~230 cards) prepared the return in 1.65–1.9 s against ~1.0 s for the cached tree (0.2.846/0.2.849 above).
Memory during playback belongs to playback and menu memory matters less, but the return should feel quick. On the
960×540 canvas `RowsScroller`'s viewport below the 270 epx marquee band is 270 epx tall, and a pinned row fills it
(poster rows 223 epx plus the 5 epx gap, Continue Watching 188 after Stage 5): a return shows one rail (two under a landscape row)
of the twelve it built.

Home's rebuild (`BrowsePage.Tree.cs`, `Services/HomeRowVirtualization.cs`, `RowView`) now builds rows lazily:

- **Every row still comes back as a `RowView`**, so row order, identity, `Rows.ContainerFromIndex` and the page extent
  are as before. A waiting row has no `CardView`s (no bitmaps, decodes or card containers), its `ListView` is collapsed
  and its row `MediaRail` keeps `MinHeight` = the height measured when Home was left (`BrowseTreeView.RowHeights`,
  captured with the offsets; `HomeRowVirtualization.EstimateInnerRowHeight` from the Skyline geometry only for a row
  never measured, such as one a refresh added). Its title and optional progress icon show while it waits.
- **The return builds** the rows whose rail intersects the viewport at the offset Home reopens at, plus the focused row
  (`HomeRowVirtualization.RowsToBuild`, buffer 0); a row whose header alone peeks in at the bottom waits. That offset is
  the focused row's top in the rebuilt stack (`ReturnVerticalOffset`): the rows above are placeholders of their measured
  heights, so it equals the saved offset when nothing changed and follows the row when a refresh moved it.
  Home's focus memory re-reads that top from layout when it restores the card (`MoveStoredHomeFocus` → `RowPinOffset`,
  where `PinRow` scrolls), so a section layout changed in Settings still reopens exactly on the row, with no pin
  animation. (Until rail model phase 4, 2026-12-03, shipping builds did this in `RestoreTreeOffsets` on the legacy
  index-based Home return; that path is gone and every build uses the focus memory.)
- **After the return**, once `RestoreHomeFocusAsync` has settled focus (the shell is starting its fade), the rows one
  beyond the visible rails and the focused row are built, one per `CoreDispatcherPriority.Low` callback
  (`QueueRowsAhead`, held while a return is prepared so it never adds to it). Every later focus move or finished scroll
  queues the same, so Up/Down normally find the next row built. The rest wait until a scroll's destination shows their
  rail (`RowsScroller.ViewChanging` builds at `FinalView`) or focus needs them (`FocusRow` and
  `RestoreCardFocus` build their row first; a rail built a moment ago is entered once it has card containers, through
  `FocusRetry`). Built rows stay built until Home is left again.
- **Focus and scroll stay exact:** the focused row's rail and the page are put back before `FocusContent`, as before. A
  row built later gets its remembered card from `PendingFocusKey` and its rail offset once its `ScrollViewer` has
  measured enough extent (`FinishRailSetup`: at most 20 layout passes, forced in the last two), after
  `Rail.EnsureScroller` has wired the b57821c start-offset guard (Loaded already happened while it was collapsed). Focus
  entering a rail drops an offset still waiting there (`OnCardFocus`): the rail pins its card itself, as it was pinned
  when Home was left. Shared MediaCards (78ee2ab), dithered washes (09d4909/cf4a2e7) and `RailScrollState` are untouched.
  That ListView path is now only for rows without a slot layout (For You outside the compact marquee). A whole-slot row
  (Home, library landing and compact For You rows) is a `RailView` on the Rust rail model since phase 3 (2026-12-03,
  docs/rust-port.md "Rail model"): its offset is the model's, exact and never read back from a ScrollViewer, so a return
  places the saved offset at once (`RailView.PlaceSaved`, or Home focus memory's `PlaceAt`), binds the card and focuses it
  in one pass, and Home saves the model's offset. The stock-ListView slot machinery these rows needed is deleted from the
  Browse pages: the extent waits and hold (`RailSlotHold`, `Rail.SlotSettled`, 10 settle passes), the depart snapshot
  (`Rail.Depart`), drift repair and the measured-panel swap (`MeasuredHomeRail`). It existed because the virtualizing
  `ItemsStackPanel` only estimates its extent: on 0.2.884 a 21-card row at its end reported 2452 epx (one card width past
  the 2364 it lays out) while a card had focus, fell back as focus left for Detail and moved the offset 1404 → 1316, which a
  focus restore snapped to 1296 and Home saved. Detail's rails still use that machinery (`Rail.cs`) until they move to the
  rail view. Debug-server builds record each slot row in `bale-debug.sh navlog` as `rail` lines (shown, restore, capture)
  with the model's numbers (`kind=model`: items, offset, shown offset, extent, max offset, focus, pool and bound views).
- **Memory:** a return creates one or two rows' cards and containers instead of twelve, and the rest only as scrolling
  reaches them, so Home holds less than the 0.2.849 rebuild until scrolled through, never more. The tree is still
  dropped and recreated, never re-attached, so the ~150 MiB re-attach cost stays avoided. Playback teardown,
  `playback-teardown` and `home-tree=on` (the old cached tree, never virtualized) are unchanged.
- A first Home load, library and For You pages, and refreshes of a Home whose rows are all built still build every row.

#### Return breakdown (DEBUG_SERVER)

Every Back to the shell in the root frame adds a line after `ShellPage return prepared ms=…` in `navlog`, and the same
text after `Shell: return prepared in … ms` in the log (`Services/DebugHomeReturnTiming.cs`; numbers illustrative):

```text
page HomeReturn timing total=1100ms loaded=420ms wait=230ms prepare=300ms settle=150ms | rowData=60ms(rows=1/12,cards=20) decode=25ms(20) layout=240ms(calls=3,passes=6) firstLayout=120ms containers=9 rails=1ms(1) scroll=40ms focus=20ms
```

The first four follow one another and add up to `total` (the `return prepared` interval):

- `loaded`: Back → the shell's Loaded (the frame navigation; Home's rebuild in its own Loaded usually falls inside).
- `wait`: Loaded → PageFrame's low-priority prepare callback (XAML's own layout passes and other queued work).
- `prepare`: that callback: `UpdateLayout`, `RestoreFocus` (offsets, section layout, prefetched rows, first focus
  attempt), `UpdateLayout`.
- `settle`: → the focus retries are done and the fade starts.

The others overlap them:

- `rowData`: row and card models built during the return (`RebuildTreeRows` and rows built later in it): rows built of
  rows shown, cards made. `decode`: `Artwork.Load` decode kick-offs (time, count).
- `layout`: explicit `UpdateLayout` calls (time, count); `passes`: layout passes during the return.
- `firstLayout`: the rebuild → the end of the next layout pass, which creates the row and card containers (container
  creation; per row, divide by the rows built). `containers`: card containers in Home's rails when the remembered card
  took focus.
- `rails`: `Rail.Attach` (time, count). `scroll`: `RestoreTreeOffsets`. `focus`: `FocusContent` → the card focused.

A cached return (`home-tree=on`) reads `rowData=0ms(rows=0/0,cards=0)` with every container it kept. Rows built after
the return log `Home: row N/M built (ahead|view|focus) cards=C in T ms`; `Browse: rebuilt rails offsets restored=R/T
waiting=W` counts the rails put back during the return and those waiting for their row.

#### Console check (parent)

Debug build, Bale Test profile, the same Home and title each run, `mem` 20 s after the last input. No console
measurement yet.

1. Fresh launch → Home, 20 s, `mem` (H0): `Reentry: … home-tree=off`.
2. With real input, scroll a rail right on the third row and leave focus on the fourth row's fifth card (the fourth
   row pinned, its rail scrolled). Record `focus` and a screenshot.
3. `open <id>`, then real Back (`press b`). `navlog 10`: `ShellPage return prepared ms=…` against 1656–1735 ms
   (0.2.849, every row rebuilt) and ~1000 ms (cached tree), and `HomeReturn timing … rows=1/12` (2/12 under a landscape
   row) with ~20–40 cards. `focus` and a screenshot: the same card and marquee, the rail at the same offset, the page on
   the same row.
4. `navlog` a few seconds later: `Home: row … built (ahead)` for the rows above and below. Real `press up`: the third
   row at its remembered card and offset. Then `press down` to the last row and back up: each row arrives built
   (`built (ahead)`, now and then `(view)`), rails at their saved offsets with the first card on the 48 epx margin when
   at index 0 (b57821c), no stall on a press.
5. Three more Home → Detail → Back trips, `mem` 20 s after each and after `mem gc`: at or below the 0.2.849 rebuild
   (346–355 MiB), no +150 MiB step.
6. Home → Settings → Back, and once after hiding or showing a Home section above the focused row in Settings: the same
   card, the page on its row without a scroll animation.
7. A/B: fresh launch, `reentry home-tree=on`, steps 2–3: `return prepared` near 1.0 s and `rowData=0ms(rows=0/0,…)`.
8. Playback: Home → Detail → Play, `mem` 25 s in (near 468–477 MiB), Back → Back: Home rebuilt (`Browse: tree rebuilt
   (playback) rows=1/12`), focus on the same card.

Linux tests (`HomeRowVirtualizationTests`) cover the height estimates against the Skyline values, the rows each plan
builds, the reopening offset, a waiting `RowView` (no cards, placeholder height, remembered card taken up when built),
the breakdown's arithmetic and line, and the source wiring (scroll handlers guarded, offsets dropped on focus, rows ahead
held until focus settles, `EnsureScroller` before the offset, the breakdown absent from release builds and started only by
the root frame). Windows CI compiles and packages it; console timing, memory and focus remain the parent's check.


## Memory split (DEBUG_SERVER, 2026-12-01)

`scripts/bale-debug.sh mem` adds an attributed-memory line and exact Rust byte counters; the detailed ledger/residency lines stay:

```text
Memory split: total 508 MiB = video 210 (Bale/fork GPU, swap-chain estimate) + Rust 12 counted (core 3, gpu 9, rav1g n/a) + .NET 25 + artwork ~40 + other 221 (UI framework, system decode/MF, driver, uncounted)
Rust heap requested bytes: core 3145728, gpu 9437184, rav1g n/a (live Rust allocations; COM/D3D/MF and allocator overhead excluded)
```

Numbers here are illustrative, not console measurements. Components:

- **total:** the same `MemoryManager.AppMemoryUsage` sample as the App memory line, in the Xbox's shared CPU/GPU pool.
- **video (Bale/fork GPU, swap-chain estimate):** exactly the owned-resource ledger's counted total, using the
  same snapshot printed below the split. This includes tracked video/subtitle textures, buffers, engine targets,
  the fork's d3d11va decoder texture array/copy pools and dav1d/rav1g resources where instrumented. It already
  includes category 32, the real player's output size × format bytes × **two assumed swap-chain buffers**
  (BGRA8/RGB10A2 = 4 B/px, RGBA16F = 8). MF hides the true buffer count. Do not add that estimate a second time.
  It excludes **the system hardware decoder's internal surfaces/pool, Media Foundation's allocations, driver
  heaps and padding**; these remain in other. A 15.8 MiB ledger can be just two 1920×1080 4-B/px output buffers,
  not all video memory. An unavailable/old native ledger is `n/a`, never zero.
- **Rust:** live requested allocation bytes in each DLL's Rust global allocator, including Rust dependencies.
  `bale_core` and `bale_gpu` each wrap `std::alloc::System` with relaxed atomic add/subtract operations in every build.
  Successful alloc/alloc_zeroed add layout size, dealloc subtracts it, and successful realloc adjusts the size delta;
  failed calls do not change the total. No allocation/lock/logging on the counting path. This is not system heap
  committed memory: allocator metadata, fragmentation, retained pages and C/C++/COM allocations stay in other.
  GPU resources are ledger bytes, not Rust heap bytes, so they are not counted twice.
  Both `#[global_allocator]` statics are installed unconditionally, before the first allocation/read, with no init
  or reset. The exports and C# DLL/symbol imports match. The old 0.1-MiB display hid small live heaps: a nonzero
  heap that rounds to zero now prints **`<0.1`**, and the next line gives the exact requested bytes from the same
  samples. Zero remains a valid reading (Home's GPU calls can leave no live Rust allocations). Engine/tone-map/
  overlay COM objects and D3D allocations do not imply a large Rust heap. Core's playback transport/read-ahead
  buffers are Rust allocations; transient browse/policy calls need not leave a live heap at Home.
- **rav1g:** `n/a`. The version pinned at the time had no read-out of its live Rust heap. Since 0.9.0-alpha.3 there is
  `av1_heap_bytes` (live allocator bytes, without GPU resources), which Bale doesn't read yet.
  Until it does, rav1g's Rust heap stays in other. `Rust … counted` means the sum of available heaps; a missing heap
  is spelled `n/a`. If all are unavailable, Rust itself is `n/a`.
- **.NET:** `GC.GetGCMemoryInfo().TotalCommittedBytes`, the same committed value as the existing managed line.
- **artwork ~:** an **approximation** from Bale's weak UI residency registrations, counted once per resource.
  BitmapImage estimates wait for **ImageOpened** (ImageFailed and release clear that state), then use
  **DecodePixelWidth/Height**, inferring an unset dimension from the source aspect ratio. Logical decode sizes
  include the XAML/view rasterization scale; physical sizes do not multiply it again. Estimates cap dimensions
  at the source size. Without an explicit decode size, use the realized Image/brush owner's render size ×
  rasterization scale; without either a completed decode or a known render size count zero, not the source area.
  A package/XAML bitmap discovered after its ImageOpened is conservatively omitted until an observed decode;
  source dimensions alone cannot prove residency. Model art is observed before loading, and every restore
  waits for ImageOpened again. Host registrations and event targets are weak; sharing one source across
  elements counts its largest backing estimate once.
  MaskedArt uses **LoadedImageSurface.DecodedPhysicalSize** at four bytes per pixel for its mask, pending,
  current and retiring images (pending decode has no decoded pixels). Its loads already specify the host's
  desired DIP size; DecodedPhysicalSize includes rasterization scale, so do not multiply it a second time.
  This excludes the disk/encoded cache, tint samples, shadows, extra platform copies, texture alignment and
  unregistered framework art. Shared framework image backing may also differ from per-bitmap estimates.
  The UI thread refreshes the size snapshot alongside residency on layout/release/restore and queues a refresh
  after image load/failure and backdrop load/retirement; `mem` reads it without
  dispatching into a suspended UI, and without holding any bitmap/page alive. Before a snapshot or on a failed
  size read it is `n/a`. Like the existing residency snapshot it can lag the most recent decode/collection until
  the next UI update.
- **other:** total minus available counted parts, **clamped to zero**. It includes UI framework/compositor,
  system decode/Media Foundation, driver memory, native C/C++ decoder heaps, all missing counters and estimator
  error. It does not isolate a framework's heap. When counted parts exceed total the line explicitly flags
  the excess (including excess below the display precision), rather than displaying negative memory.

Values round to 0.1 MiB (trailing zero omitted). Rust sums available **raw bytes before rounding**; its displayed
subheaps can differ from that sum by rounding. Other subtracts the displayed top-level components so the line
adds up within that precision unless excess is flagged; `<0.1` means a positive rounded-down component.
Samples are independent, not an atomic process snapshot. The detailed ledger's residual also clamps/flags excess.

The read-outs `bale_core::heap_bytes` and the export `bale_gpu_debug_heap_bytes` need Cargo's `debug-probes`,
and only the debug server calls them. CI's required/absent export lists, the source gate tests and the package
marker checker cover both. Production has the cheap counters but no read-out or memory-split code; no production
build was dispatched for this change. Tests cover allocator success/failure/realloc/alignment/concurrency, split
arithmetic/precision/missing counters, weak artwork ownership and release/restore, plus Windows source wiring.
Dedicated Rust integration tests call each exported symbol and verify allocations made **before the first read**,
growth and free through the actual installed global allocator, on Linux and Windows.

No new system-decoder pool estimate is invented from dimensions alone: the existing engine/fork diagnostics do
not expose the system decoder's live pool count and allocation size. A fuller number would need a thread-safe
fork/engine diagnostic for live system-decoder/output-pool count × allocated width × allocated height × format
bytes (plus any array/pitch/alignment), with ownership distinguished from categories 16/21/32 to avoid double
counting. The fork is unchanged. Windows CI compiles the debug package; console byte values/residency still need
measurement by the parent. No production package or console test was run for this correction.

### Home rebuild default result (0.2.849, 2026-12-01)

Fresh launch, three Home returns from the second row's second card, then the same 1080p title at 10 min:
returns 354 / 355 / 346 MiB, return prepared 1672 / 1656 / 1735 ms, focus back on the same card each time;
playback 477 MiB (old behaviour after one return: 628; teardown alone: 596; fresh launch with teardown: 468).

Memory split first readings (before the correction above; not remeasured):
- At Home: `artwork ~258.9` with `other -1.9`: the artwork estimate is far too high (likely the source pixel size,
  not the decoded size, or every registered bitmap counted as decoded).
- `gpu 0` both at Home and during playback, while bale_gpu is in use: initially suspected a wiring failure.
  Inspection and allocator/ABI tests found the counter installed and the read-out correct; 0.1-MiB rounding
  hides small Rust heaps and GPU use mostly allocates through COM/D3D. Exact console byte readings remain to verify.
- During playback `video 15.8`: the ledger counts Bale/fork D3D11 allocations only, not the system decoder's
  surfaces, so most video memory lands in `other` (400 MiB) with hardware decode.

### Memory split on the console (0.2.851, 2026-12-01)

Fresh launch, then the same 1080p HEVC title at 10 min (hardware decode), then Back to Home:

| | Total | video (Bale/fork) | Rust | .NET | artwork | other |
|---|---:|---:|---:|---:|---:|---:|
| Home | 301 | 0 | <0.1 | 38 | ~46 | 217 |
| Playback, 25 s | 464 | 16 | 30 (core) | 27 | ~0 | 392 |
| Home again | 297 | 0 | 1.6 | 33 | ~46 | 217 |

The artwork estimate is now plausible and `other` is never negative. With hardware decode, the system decoder's
and Media Foundation's surfaces sit in `other` (about 175 MiB more than at Home). Returning from playback lands
within 4 MiB of the first Home reading, so the Home rebuild and playback teardown leave nothing behind.

### FFmpeg heap in the split (2026-12-01)

`Memory split` now has `FFmpeg <MiB>` from `av_bale_heap_bytes()` in avutil-61.dll (native FFmpeg 9.1 patch set p2,
pinned in 4e7efa8): the bytes FFmpeg's av_malloc family holds, out of `other`. It reads n/a on builds without the export.
Console 0.2.855 (2026-12-01), 25 s into playback: 1080p HEVC on the system decoder, FFmpeg 2.8 MiB (467 total);
4K Dolby Vision HEVC on FFmpeg D3D11 with the console tone map, FFmpeg 67.6 MiB, video 277 MiB (859 total). At Home 0.

### Virtualized Home return, console result (0.2.872, 2026-12-01)

f0f86c9, fresh launch, focus on the fourth row's fifth card, three Detail round trips:

| | Return prepared | Memory 15 s later | Same card |
|---|---:|---:|---|
| Return 1 | 281 ms (loaded 144, wait 113, prepare 23) | 276 MiB | yes |
| Return 2 | 328 ms | 280 MiB | yes |
| Return 3 | 265 ms | 245 MiB | yes |

Before: 1656–1735 ms with the full rebuild (0.2.849) and ~1000 ms with the cached tree. Home at launch 329 MiB;
after scrolling every row down and back 360 MiB (after GC); playback 25 s in 497 MiB. Screenshots 0.6 s and 4 s after
Back show the rows drawn and the focused rail at its remembered offset; moving down builds the next row at once.
