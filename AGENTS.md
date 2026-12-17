# Bale — guide for coding agents

Bale is a native Xbox client for [Silo](https://github.com/Silo-Server). The aim is a client the Silo
maintainers could adopt, so it follows Silo's conventions rather than inventing its own.

## UI source of truth: docs/ui/ (owner, 2026-12-02)

Bale's layout and look follow its own spec, indexed by `docs/ui/ui-spec.md` (Part A: platform inputs, tokens and
formulas in `ui-tokens.md`; Part B: the TV surface in `ui-pages.md`, `ui-components.md`, `ui-architecture.md`). Behaviour and features still follow the official Silo apps (below) unless the spec says
otherwise. The spec workflow is in `docs/ui/AGENTS.md`; its rules apply to every agent in this repo.

`docs/ui` is a Git submodule: the public repository getbale/bale-spec (split out 2026-12-09 with its history), so other
clients and upstream can use it. After a clone or `git worktree add`, run `git submodule update --init` (the pre-push
hook and the UI token tests need it). A spec change is committed and pushed in `docs/ui` (branch `main` of bale-spec)
first; Bale then commits the new submodule commit, usually together with the code that follows it. The package
build (`git archive`) leaves the spec out; nothing in the app build needs it.

Its rules:

- **Spec first:** a UI change starts in the spec, is rendered and approved by the owner, then built. Code reads sizes
  from `LayoutTokens`, never literal layout numbers.
- **The spec is written by the main Bale thread with the owner.** Delegated agents and subagents don't edit it
  unless the brief gives the exact wording; they report proposed changes instead.
- **Ask before deviating:** if anything seems to require deviating from the spec or your brief (a size, gap,
  behaviour, an extra rule), stop and ask the parent first. Never decide it alone.

## Behaviour and features: match the official Silo TV apps

Silo's Android TV and Apple TV apps share one TV design, **Skyline**. Bale must match them in
**look and behavior**: layout, sizes, type, colors, focus, navigation, Back, scrolling, empty and
error states. When in doubt, find out what the official app does and copy it. Suggestions from the
project owner are welcome, but the default answer is always "what do the official clients do?"

**The Apple TV (tvOS) app is the UI reference (owner, 2026-12-01).** Silo's maintainer recommends it
as the most up-to-date client, where UI work lands first. Where the two official apps differ, follow
tvOS; use Android TV for D-pad/remote input details tvOS doesn't have (the Siri Remote differs) and as
the second source. Bale's existing values were copied from Android TV, so check them against tvOS
when touching a screen; docs/design-review.md tracks the differences.

Where to look in the official apps (repos, files, the reference emulator, API contracts) and how their units map to
Bale's: `docs/parity.md`.

**Playback follows the Apple TV app (owner, 2026-11-17).** For playback planning and routing (protocol
features, capability claims, routes, display criteria, HDR/Dolby Vision), the reference is
`silo-apple` and its engine **AetherEngine** (`Silo-Server/AetherEngine`, LGPL-3: read for behaviour,
copy no code), not Android: Xbox is the closer platform (fixed box, system HDR/DV pipeline, FFmpeg
demux feeding a system player). Follow it wherever Xbox hardware allows; where it can't (Xbox does
not map Dolby Vision for non-DV TVs), the owner's rules below apply. The Skyline UI rule above is
unchanged. Gap analysis and phases: docs/apple-playback-parity.md.

**Deliberate deviations.** These differ from the official apps on purpose. Keep them; don't
"fix" them back.

- **Hardware Decoding (owner, 2026-11-30; renamed 2026-12-01):** Settings › Playback › Video has a device-local On / 4K Only picker (stored value remains `above_1080p`).
  On keeps the existing decoder policy. 4K Only prefers FFmpeg software for supported H.264/HEVC/VP9 streams at
  1080p and below, including HDR and Dolby Vision base layers, inside the software envelopes; larger, unknown or
  unsupported streams keep the existing hardware/fallback route. AV1 and software-only codecs are unchanged. The
  official Android TV and tvOS Settings have no decoder preference (checked 2026-11-30); this avoids the shared Xbox
  hardware-decoder corruption described in docs/hardware-decoder-corruption.md. Details: docs/software-decode.md.
- **Home tree rebuilding (owner trial, 2026-12-01):** in every build, Home drops its rails/cards after its
  shell unloads and rebuilds them from held row data on return, retaining the exact card, per-row focus and
  rail/page offsets. This deliberate Bale memory measure avoids XAML's retained Home-return cost in the
  shared Xbox memory pool, including later playback; the official apps do not need it. Debug
  `reentry home-tree=on` restores the old cached tree for A/B; `off` is the launch/reset/production default.
  Playback teardown is unchanged. The return builds only the rows it shows (the others keep their measured height, so
  scroll extents stay exact), the next rows at low priority after it and the rest as scrolling reaches them. See
  docs/ui-memory.md, "Virtualized Home return".
- **GPU film grain (owner, 2026-11-27):** AV1 on the dav1d path always applies grain on the GPU (D3D11, bale_gpu), with no
  setting: the Settings › Playback › EXPERIMENTAL toggle (2026-11-19) is gone. It needs no zero-copy or D3D12; CPU grain is only
  the fork's fallback when its open-time probe fails.
- **SDR Brightness:** Settings › Playback › HDR on SDR TVs offers a device-wide, persisted SDR white for the console
  tone map of HDR video on an SDR TV: Default (100 nits) or 80/120/150/200/250/300 nits, sent as the fork's
  `bale_tonemap_white_nits` to Bale's stage and rav1g's display pass (owner, 2026-11-24; `SdrBrightness`,
  docs/gpu-tone-map.md). The official apps never tone-map on the device, so they have no such row.
- **Calendar focus** follows the selection: the selected pill/day, then the first card, with
  per-row memory.
- **Player controller map** (owner's design, 2026-11-16; media remote keys stay official):
  - D-pad on clean playback brings up the controls; further presses move between buttons.
  - A with the controls hidden (playing or paused) brings up the controls with Play/Pause focused and
    changes nothing else; with the controls up, A presses the focused button, so pausing takes a second A
    (owner 2026-12-08; before, A paused at once and resumed a paused player without the controls).
  - Triggers: a tap skips 10 s back / 30 s forward (on release); held past ~250 ms they rewind /
    fast-forward steadily from the current position with no skip first (owner 2026-11-17; no speed ladder).
  - Bumpers jump to the previous / next chapter.
  - The controls hide after a while without input.
- **Display resolution matching.** Auto version choice picks the file that best matches the
  connected display, not always the highest resolution (bandwidth and resources on 1080p TVs). It
  ranks only inside the current edition (the official Edition rule: Edition is the cut, history
  picks only the edition); an explicit pick still wins; unreadable display modes give the official
  server order. On by default; the toggle comes with the 0.2.x Settings menu. Decode claims stay
  decoder-based: the display only affects version choice. See `docs/player-plan.md`, "Display
  resolution matching".
- **Episode codes** are `S01E01` everywhere (`E01` without a season), as under the official season
  row; the official apps also use `S1:E2`, `S1·E2`, `S1 · E2` and `S1E2` elsewhere (owner, 2026-11-17;
  `EpisodeCode.Format`; reported upstream).
- **Xbox title-safe sides (owner, 2026-12-01):** use a single 48 epx side margin at 960×540 so resting UI
  aligns with the Xbox title-safe edge across screens. Apple TV screenshots show different margins per screen
  (Home rows 40, Detail 50, player controls 80, Library Browse grid 8 epx). Keep intentional right-edge rail
  bleed, such as series episodes. See docs/design-review.md, items 1–2.
- **Calendar and landing rail slot sizing (owner, 2026-12-01).** The symmetric slot grid
  (`Bale.Core.Browse.RailSlotLayout`) uses the Xbox 48 epx safe inset, 10 epx of breathing room on each side
  and 20 epx gaps. Calendar fits six 124×186 epx posters (tvOS 130×195). Home and library landing rows fit
  eight 88×132 epx posters or four 196×109 epx thumbnails (tvOS 180×100, with the same 18:10 aspect before
  half-epx rounding). Full rows span 58..902 epx at rest, with room for 1.05 focus lift and its outline.
  Scrolling advances by one whole pitch beyond the visible slots. Headers remain on the 48 epx line.
  See docs/ui-structure-audit.md ("Rail sizing rule").
- **MediaGrid slots (owner, 2026-12-01):** use the same 58–902 epx resting frame as the rails. Library Browse,
  Library Collections and Person use six 124×186 epx posters (tvOS 130×195). Search uses six 124×186 epx
  posters (tvOS 110×165). Pushed catalogs and saved lists use eight 88×132 epx Home posters. Library Browse's
  collapsed A–Z dots fit in the right gutter. The grid keeps six columns as the rail expands and yields space.
- **Landing layout (owner, 2026-12-01):** keep `SkylineLandingOffset` at 0 epx. The shared Home/library layout
  keeps the title of the row after next visible. tvOS applies a 28 epx foreground offset in its layout and
  Android applies 28 dp on Home. The owner first chose 0 for Home on 2026-11-17.
- **Small text below Microsoft's Xbox guidance (owner, 2026-12-01; D10):** follow tvOS text sizes (points halved)
  everywhere, including captions (12/10), episodes (10/8.5), trailers (10.5/8.5), Calendar (14/11), Settings group
  headers (9.5) and rail descriptions (8), picker detail/subtitle/hint (10/9.5/8.5), dialog body (11), action popover
  rows (11), Collections/Request/dropdown eyebrows (11/8.5/7), and empty states (14/11), below Microsoft's archived
  15/12 epx guidance (a recommendation, not a Store certification requirement; `docs/store-readiness.md`). Debug
  `layout text=floor` restores the old 15/12 epx floor for A/B comparison; `default` (and `tvos`) uses tvOS sizes.
- **Detail hero row memory** follows Apple TV (owner, 2026-11-18; Apple `067e6cee`, `TVDetailActions.swift`):
  entering the action row lands on the action last focused there, else Play; Play stands in for one that can't
  take focus, Watchlist for Play; reset per page (`DetailHeroFocus`). Android TV now does the same (`cb588a39f`,
  2026-11-30), so this is parity, except that a briefly hidden Edition falls back to Version on Android and to
  Play in Bale and Apple TV.
- **Series years on cards** follow Apple TV, not Android's single year (owner, 2026-11-18; Apple `9718f17b`,
  `CardYears.swift`): "2019 – 2023" once ended or cancelled, "2021 – Present" while returning, else one year
  (`CardYears`). Detail and the marquee keep one year, as on Apple TV.
- **Track picks across a Version or Edition change** follow Apple TV, not Android's onVersionSelected, which
  clears both (owner, 2026-11-18; Apple `417508d9`, `TVItemDetailView.swift`, `DetailPlaybackFormatting.swift`):
  a subtitle pick moves to the new file's track with the same language, forced and SDH flags (same full tag
  first, then the same title), else Auto; Auto and Off carry. A Version pick keeps an audio ordinal the new
  file has; an Edition pick that changes the file drops it.
- **Closed caption channels:** the subtitle menus offer every CEA-608 channel the stream carries, a row each (CC1 to
  CC4; a stream with CC1 alone keeps one "CC" row), where Android TV and AetherEngine show one CC1 track (owner,
  2026-11-26; `PlaybackClosedCaptions`, docs/closed-captions.md).
- **Closed caption flash:** 608 flashing characters blink, half a second shown and half a second gone with their row's
  background steady (47 CFR 15.119 (h)(2)), where Android TV (Media3) and AetherEngine draw flash steady (owner,
  2026-11-26: captions as authored; `subs::cc::ass`, docs/closed-captions.md).

## Layout of the repo

| Path | What | Builds on |
|---|---|---|
| `src/Bale.Core` | Silo API client (Kiota, generated), sign-in, sessions, browse/search models | Linux, macOS, Windows |
| `tests/Bale.Core.Tests` | xUnit tests for Core | anywhere |
| `tools/Bale.Cli` | `bale-cli`: runs Core against a real server (keeps a dev session) | anywhere |
| `src/Bale.Xbox` | The Xbox app: UWP on .NET 11, Native AOT, XAML | Windows only (CI) |
| `native/bale-gpu` | Rust GPU/media layer (`bale_gpu.dll`, C ABI, `windows` crate, static CRT); CI builds it before the MSIX | Windows (CI); `cargo check --target x86_64-pc-windows-msvc` anywhere |
| `native/bale-core` | Rust port of Bale.Core logic (`bale_core.dll` / `libbale_core.so`, JSON over a C ABI, docs/rust-port.md); build it (`cargo build --release --locked --features debug-probes`: the tests run debug-server code; bale-cli works with either) before `dotnet test` or bale-cli | Linux and Windows |
| `src/Bale.Xbox/Themes/Skyline.xaml` | **Every** color, size and control style | — |
| `scripts/` | API generation, deploy, logs, screenshots, remote control | Linux |

Keep logic in `Bale.Core` wherever possible so it's testable on Linux. Don't edit
`src/Bale.Core/Api` by hand; add an `--include-path` to `scripts/generate-api.sh` and regenerate.
The API contract is pinned to a silo-server commit in that script.

## Developing (Linux only; nobody here has Windows)

```sh
export PATH=$HOME/.dotnet:$PATH          # .NET 11 SDK
dotnet test tests/Bale.Core.Tests         # Core, ~1 s
dotnet run --project tools/Bale.Cli -- home   # real home rows (after `bale-cli login <server>`)
```

The Xbox app only compiles on Windows: push to `main` and GitHub Actions builds a signed sideload
MSIX (~2 min).
Warnings are errors in every project (Directory.Build.props), the Windows Xbox build included, so a
new CsWinRT/nullability warning turns CI red instead of piling up in the log. Run
`scripts/install-git-hooks.sh` once per clone. GitHub CI runs only when dispatched by hand (owner 2026-12-04:
production builds or a one-off check), so the pre-push hook is the check on every push: it lints every Rust crate
(`cargo fmt --check` and `cargo clippy --all-targets --locked -- -D warnings`, so test code is linted too, plus
bale-gpu for `x86_64-pc-windows-msvc` when that target is installed), rebuilds the Rust core and runs the
.NET tests, runs `scripts/check-rail-layout.py`, the Rust unit tests of each crate whose inputs changed (bale-core
with and without `debug-probes`, bale-gpu with `stage-timing,debug-probes`) and builds `tools/Bale.Cli`, and stops the
push on any failure or warning that Linux can see (`--no-verify` skips it). A push that changes only Markdown, `docs/`
or `.claude/` skips all of it. Agents push with `scripts/push-main.sh` (stops at the first failure with its reason,
then prints the pushed commit). Lint by
hand with the same `--all-targets` flags; plain `cargo clippy` skips tests.
XAML/CsWinRT warnings only show in the Windows build, but `scripts/check-cswinrt.sh` (skill `cswinrt-check`) catches
CsWinRT analyzer errors such as CsWinRT1028 on Linux in seconds; the pre-push hook runs it when C# inputs changed. FXC-only shader
errors (e.g. X3571 under `/WX`) likewise show up only in the Windows build: `scripts/check-fxc.sh` (`--self-test`
proves it fails) runs Microsoft's real fxc.exe, pinned with its SHA256 in `scripts/fxc-tool.json` and cached in
`~/.cache/bale-fxc`, under a pinned portable host Wine (same file; cached in `~/.cache/bale-wine`, no container, run
offline via `unshare -rcn`) through `build.rs` with `FXC=scripts/fxc-wine.sh`
(~30 s warm). The pre-push hook runs it when `native/bale-gpu/shaders/`, `build.rs` or the check's files changed, stops
on fxc errors and only warns when a download or the Wine setup fails. Shaders stay SM5/FXC; a DXC pass is no evidence. CI prints every error and warning from a normal-verbosity
file log after each MSIX build (the minimal console once hid a CsWinRT error entirely), and a failed build whose
log names no error is rebuilt single-process at normal verbosity.
GitHub CI (`.github/workflows/ci.yml`) has no push or pull-request trigger (owner 2026-12-04). It builds the Windows
packages only when dispatched with `production=true`, which happens only when the owner asks for a production build. Console test packages are
built by the main thread outside this repo. The console is shared with other projects: take it with the machine-wide
`xbox-lock claim <holder> "<what>" <minutes>` first and `xbox-lock release <holder>` after; the console scripts refuse
(exit 3) while another holder has it (`scripts/xbox-host.sh`, `xbox_lock_check`; holder from `XBOX_LOCK_HOLDER`, default Bale). Then (the scripts find the console by `XBOX_HOST`, else `XBOX.lan`, `XBOX.local`, `XBOX`; see `docs/debug-tools.md`), `./scripts/deploy-xbox.sh <package folder>` installs a test build and launches it,
and `scripts/bale-debug.sh` drives and inspects the app (keys, focus, `where`, `tree`, `open`/`play` by content id,
screenshots, logs, debug switches). Full command reference and navigation advice: `docs/debug-tools.md`. Use
`home`/`open` by content id rather than long key sequences, and stop after two navigation failures in a row.

**Verify every UI or behavior change on the console** by driving it with `bale-debug.sh` and taking a
screenshot. Don't report a change as working from a successful build alone. The debug server
(`Services/DebugServer.cs`, port 8790, unauthenticated and reachable from the whole LAN) is compiled only into
builds that opt in with `-p:BaleDebugServer=true`: the console test packages
and `scripts/check-cswinrt.sh`. The default build is the shipping one (no debug server, no `inputInjectionBrokered`,
channel `release`); never install a debug-server build on someone else's console. Store items: docs/store-readiness.md.

## Focus building blocks (use them on every page)

Most focus bugs so far were the same few, re-solved page by page. Don't hand-roll them: rows are `Services/Rail`,
grids are `MediaGrid`, and focus restore, pinning and Back follow the shared building blocks described in
`docs/ui/focus-building-blocks.md` (read it before changing any page's focus or keys). The focus router's rules are in
`docs/ui/behavior-spec.md`.

- "Use" means attached, not copied (owner 2026-12-08): a grid page runs on `MediaGrid.Attach` (ideally as a
  `CatalogGridPage` source), a vertical list on `SettingsScroll` + `VerticalListFadeHost`, a row on `Rail`. Borrowing
  their constants while keeping your own scrolling, focus, skeleton or fade code is a copy. Collections did that
  (its 11-01 grouped grid) and missed every grid fix until 0.2.1002.
- When the spec changes a page into a grid page or list, move the page onto the building block in the same change.
  If the building block can't do what the page needs, extend it or ask; never fork it.

## Platform docs (check before guessing)

Look up UWP media and Xbox app behavior in Microsoft's docs before guessing:

- [UWP audio, video and camera](https://learn.microsoft.com/en-us/windows/uwp/audio-video-camera/)
  (most useful): MediaPlayer, MediaSource/AdaptiveMediaSource, codecs, HDR, audio, timed text,
  custom media sources.
- [Xbox HEVC/4K guidance](https://learn.microsoft.com/en-us/windows/uwp/audio-video-camera/hevc-xbox):
  `hevcPlayback`, ProtectionCapabilities checks, extended memory, display modes (60 Hz with
  3:2 pulldown; no 120 Hz media modes), `MF_MT_DECODER_USE_MAX_RESOLUTION` and DPB count.
- [UWP on Xbox](https://learn.microsoft.com/en-us/windows/uwp/xbox-apps/) and the general
  [UWP docs](https://learn.microsoft.com/en-us/windows/uwp/): app model, suspend/resume,
  capabilities, system resources (Series apps get D3D11/D3D12 at FL 11.0; see docs/player-plan.md
  for what was measured).

## Console resource limits (check every design decision against them)

Budget per part: docs/resource-budget.md (0.2.x goal; rav1g envelope now).
Owner rule (2026-11-20): every design decision (where work runs, buffer/pool sizes, threads, CPU vs GPU,
copies, bit depth) is checked against the measured limits and says which limit it is sized for. Source of
truth: docs/gpu-tone-map.md "Measured limits" (also the bale-projects skill, "Measured console limits").
For Bale, a normal app with hevcPlayback on the Series X (full measurements: `Zorro92/xbox-console-profiler`,
`docs/results.md`; Xbox One and Series S not measured yet, so expect less headroom there):
- 3328 MiB app memory, one pool for CPU and GPU; GPU-resident memory ≤ ~2857 MiB (DXGI budget).
- ~1.86 TFLOP/s GPU compute (about 1/6 of the console); the queue isn't preempted.
- 4 cores (8 logical CPUs) shared with the system; throughput stops growing beyond 4 threads.
- The idle state (~10 s after the last input, i.e. all real playback) slows the CPU ~21-25%, CPU RAM copies
  3.6-4x and GPU copies ~2.4x. GPU compute isn't slowed.
- So: put heavy per-frame work in GPU compute; touch whole frames on the CPU at most once; avoid extra
  full-frame copies on either side. `expandedResources`/Game mode is not an option (Store rejects it).

## Playback (read before touching playback code)

The playback rules live in `docs/playback/` (the seed of the future playback-engine repo):
`decoder-policy.md` (decoder routes, claims, HDR/Dolby Vision, bit depth, FFmpeg, AV1/rav1g, subtitles, audio,
start budget, seek watchdog), `skip-transport.md` (LT/RT and J/L skips) and `diagnostics.md` (console throttling,
debug probes, memory readings). **They are binding: read the relevant file before changing anything under
`src/Bale.Core/Playback/`, the player, engine, FFmpeg, tone-map, subtitle or audio code in `src/Bale.Xbox/`
(`PlayerPage*`, `Services/*Engine*`, `*Ffmpeg*`, `*ToneMap*`, `*Subtitle*`, `*Audio*`, `*Playback*`), `native/`,
`scripts/ffmpeg-native.json` or `scripts/rav1g.json`.** The headline rules, always in force:

- Prefer direct play, then remux without transcode, then transcode last; the console handles as much as it can.
- Dolby Vision is passed through untouched or dropped, never processed or tone-mapped by Bale (owner 2026-11-17).
- Work at source bit depth, deliver at display depth; never reduce processing depth.
- Never let Media Foundation scale 4K SDR to a smaller display (its video processor leaks on Xbox).
- No locking FFmpegInteropX calls on the UI thread during playback.
- Never select 120 Hz for media; use at most 60 Hz.
- Never print media URLs, stream grants, headers or media/session exception messages.
- Shaders stay SM5/FXC; never run D3D12 video queries in production.

## Native AOT + UWP pitfalls (all hit for real)

Each of these crashed or silently broke the app on the console while compiling fine:

- **Don't read XAML resources from code** (`Application.Current.Resources["..."]`): `InvalidCastException`.
  Style in XAML; switch looks with visual states (`VisualStateManager.GoToState`), `ToggleButton`
  `Checked`, or templates. Colors needed in code are literals.
- **Focus events report list containers as `ContentControl`**, never `ListViewItem`/`GridViewItem`.
  Match `e.OriginalSource is ContentControl { Content: CardView v }`. Same caution for `sender`:
  match on `Control`/`FrameworkElement`.
- **`ContentPresenter` doesn't project**: from `GetTemplateChild`, the visual tree or focus events it
  comes back as a plain `FrameworkElement`, so `(ContentPresenter)x` throws and `is ContentPresenter`
  is false. Use a `Border` (set `Child`) for slots you fill from code (`PageFrame`).
- **`ListView.ContainerFromIndex` returns null** for the rails. Find containers in
  `ItemsPanelRoot.Children` by `Content`.
- **Classes handed to XAML lists must be `partial`**, and the project needs `AllowUnsafeBlocks`
  plus `CsWinRTAotOptimizerEnabled=Auto` (already set), or `ItemsSource` throws `E_INVALIDARG`.
- **No implicit transitions (`BrushTransition`, `ScalarTransition`) inside `ControlTemplate`s**: the
  first layout crashed natively. They're fine on plain elements.
- **Never put `ScaleTransition`/`Scale` on a list item's template root.** Gamepad A's press tilt
  sets a `Projection` on that root, and UWP throws `UnauthorizedAccessException` ("Calling
  Projection API is not allowed ... ScaleTransition") and the app ends. Keyboard Enter doesn't
  tilt, so test focus lifts with `press a` too. Scale an inner element (`Art`, `TrailerLift`).
- **A template that presents `Content` twice must get a string**, never an element (one element
  can't have two parents). `SkylineTabStyle` does this.
- **No XAML `OpacityTransition` on an element you also use with `ElementCompositionPreview`**;
  animate in Composition instead. **Composition mask brushes can't be nested**; combine masks into
  one image (`Assets/ArtMask.png`).
- **`StackPanel.Spacing` still counts collapsed children**: a gap is added after every child, hidden
  or not, so an icon whose label shows only on focus sat 8 px (one hidden label) to 16 px (label and
  value) left of its round button's centre (Detail actions, player buttons, fixed 2026-11-16). For
  content with children you collapse, zero the spacing while they are hidden
  (`ActionButton.SetLabelSpacing`) or use a margin on the child instead of `Spacing`, since a
  collapsed child's margin takes no room.
- **UWP doesn't clamp `CornerRadius`**: a radius bigger than half the height draws an oval. Pills
  get a fixed height and radius = height / 2 (`SkylineTabHeight`/`SkylineTabPill` etc.).
- **An exception thrown from a handler attached with `AddHandler(..., handledEventsToo: true)`
  ends the app without reaching `UnhandledException`** and without a log line. Wrap those
  handlers in try/catch and log.
- **Icons are inline `Path Data="M…"` strings** inside a `Viewbox` (Path 24×24 for Material data).
  UWP can't build a `PathGeometry` resource from a `Figures="M…"` string (WMC0055), and a
  `PathIcon` doesn't scale its geometry, so 24-unit data in a smaller box draws as a clipped blob.
  To switch icons by state, stack one `Path` per icon and toggle `Visibility`.
- `DebugSettings.XamlResourceReferenceFailed` is WinUI 3 only. `GettingFocus` args are
  `GettingFocusEventArgs`. Injected gamepad buttons are `Windows.Gaming.Input.GamepadButtons`.
- Windows can only partly draw SVG; Silo's DiceBear preset avatars load as PNG
  (`ProfileAvatars.ImageUrl`).

When the app dies with nothing logged, it's native: add `Log.Info` breadcrumbs, redeploy, and read
`xbox-logs.sh` to see the last step reached.

## Conventions

- Push straight to `main` through the pre-push hook; a production dispatch of CI must stay green.
- Commit messages: imperative subject, a body that says *why*, and end with the agent's
  `Co-Authored-By` line. Don't put backticks in `git commit -m` inside double quotes (the shell runs them).
- Comments explain why, and cite the official client file a behavior or value came from.
- **Rust code that replaces FFmpeg (demuxers, decoders, anything else): no reading other implementations** (owner,
  2026-12-10; delegates too). Don't open the source of FFmpeg or any other implementation of the format, not even to
  check behaviour. Work from specifications, public API headers, and other programs run as black boxes (compare their
  output). Code already written stays. Ask the owner before deviating.
- The name is **Bale**, "a client for Silo". Silo's trademark policy forbids naming it "Silo …".
  AGPL-3.0, like Silo. Third-party assets are listed in `THIRD_PARTY_NOTICES.md`.
- Never commit server addresses, a real console IP, tokens or API keys; scripts read `XBOX_HOST` from the
  environment or find the console by generic local names (`XBOX.lan`, `XBOX.local`), which are fine in the repo.
