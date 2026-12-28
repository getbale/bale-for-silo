# Microsoft Store readiness (Xbox)

Status (2026-11-26): the package and the build are prepared for certification; the submission itself is the
owner's (checklist below). This page lists what CI checks automatically, what Partner Center asks for, the Store
policies that apply to a client for a self-hosted server, the Xbox UX guidance, licences, and the decisions still open.

Policy numbers are from the Microsoft Store Policies, version 7.20
([store-policies](https://learn.microsoft.com/en-us/windows/apps/publish/store-policies)). The Xbox design guidance
is Microsoft's archived "Designing for Xbox and TV"; it is guidance, not a certification policy.

## Automated checks

| What | Where | Runs |
|---|---|---|
| Manifest: Windows.Xbox only (MinVersion 10.0.19041.0, at least the 10.0.14393.0 Xbox needs), exactly internetClient, privateNetworkClientServer and hevcPlayback in the source, inputInjectionBrokered only when the transform gets `debugServer=true`, BaleDebugServer off by default, production revision 0, client channel `release` / `sideload` | `StoreManifestTests` | every push (Linux) |
| Every `src/**/*Debug*.cs` is wholly `#if DEBUG_SERVER` (no `#else`; allow-list empty) | `DebugSourceGuardTests` | every push |
| bale_gpu's and bale_core's debug-only exports are exactly the ones the `debug-probes` / `stage-timing` features gate, and CI's lists agree | `BaleGpuDebugExportTests` | every push |
| Log redaction (credentials always; URLs, queries, addresses, problem detail in production) | the tests of `app_log.rs` and `log_redaction.rs` in native/bale-core, `LogRedactionTests` | every push |
| The production package scan's own fixtures, and the WACK report summary | `scripts/test-production-package-checks.ps1` | every push (Windows job) |
| Packaged bale_gpu.dll exports: common list in both builds, debug-only list only in debug-server builds | ci.yml, "Check FFmpeg native activation and package contents" | each package |
| Packaged bale_native.dll: frame exports only in debug-server builds (ci.yml), and the debug JSON call `language.names` answers only in debug-server builds | `scripts/check-bale-core-calls.ps1` | each package |
| The MSIX against the Store rules (below) | `scripts/check-production-package.ps1` | each package |
| Windows App Certification Kit | `scripts/run-wack.ps1` | production packages, non-blocking |

`check-production-package.ps1` fails a production package that declares any capability besides internetClient,
privateNetworkClientServer and hevcPlayback (it names inputInjectionBrokered), targets anything but Windows.Xbox alone,
has a non-zero revision, carries a `Microsoft.UI.Xaml*.dll` or a Microsoft.UI.Xaml dependency (WinUI 2 is the debug
server's WebView2 test), a `.pdb`, or any of thirteen debug markers (the debug server routes `/audio-out-test`
and `/playtest-ffmpeg` as UTF-16 literals in `Bale.exe`, `/ffmpeg-tune` as UTF-8 in `bale_native.dll`; two bale_gpu debug-probe report strings as
UTF-8 in `bale_gpu.dll`; the frame observer and engine probe/open export names in `bale_gpu.dll`, and the three
frame-meter create export names in `bale_native.dll`, as NUL-terminated UTF-8), or lacks `rav1g.dll` or one of its
licence files. On a debug-server package it requires the capability and every marker instead, so each push proves the scan still sees them. It prints a note while a production
package has the development identity.

### Run a production build with WACK

Production packages are built only on request (owner: no routine production builds):

```sh
gh workflow run ci.yml --ref main -f production=true
gh run list --workflow ci.yml --limit 3            # the new run's id
gh run watch <run-id> --exit-status                # or wait however you prefer
gh run download <run-id> -n bale-xbox-x64-production -D /tmp/bale-production
gh run download <run-id> -n wack-report -D /tmp/bale-wack
```

- The `Xbox package (Windows, debug=false)` job's log has "Check the package against the Store rules" (PASS or the
  failing rule) and "Windows App Certification Kit (production)": the overall result and every test that did not
  pass, with its messages, or one line saying why WACK did not run.
- The `wack-report` artifact holds `wack-report.xml` and appcert's own logs. The kit writes XML; its HTML view comes
  from the interactive kit. Microsoft's docs both say the command line "must be run within the context of an active
  user session" and that it "can now be integrated into an automated testing where no interactive user session is
  available"; on a hosted runner the step stops appcert after 10 minutes and says so, and never fails the job.
- WACK on a desktop runner cannot install an Xbox-only package, so expect the static tests only; Microsoft's docs note
  that apps not targeting desktop may see "Not all tests were run during validation". Partner Center runs its own
  certification on submission.
- Expected WACK failures (first production run, 2026-11-26; owner reviewed 2026-11-27, no code change):
  - **Restricted namespace**: the `hevcPlayback` restricted capability. Justify it in the submission.
  - **Supported APIs**: 21 imports outside the old UWP allowlist, all from toolchains rather than Bale's own code.
    - Bale.exe imports `VirtualAllocExNuma`, `GetProcessGroupAffinity`, `CreateMemoryResourceNotification`,
      `SetXStateFeaturesMask`, `IsProcessInJob`, `QueryInformationJobObject`, `CancelSynchronousIo`,
      `ConvertInterfaceLuidToIndex` and `ConvertInterfaceNameToLuidW`. These come from the .NET NativeAOT runtime and
      its libraries.
    - bale_core, bale_gpu and rav1g import `NtWriteFile`, `RtlNtStatusToDosError` and `ProcessPrng` from Rust std,
      and `CoCreateFreeThreadedMarshaler`, `RoGetAgileReference` and `CoIncrementMTAUsage` from the `windows`
      crate's COM support.
    - Microsoft's "Modernize your UWP app with .NET and Native AOT" (Learn, ms.date 2026-01-26) says: "You can ignore
      Windows App Certification Kit (WACK) failures related to "unsupported Win32 APIs." Partner Center no longer
      performs strict Win32 API validation for UWP apps. AppContainer security handles runtime permissions instead."
      The .NET 9 UWP announcement (#ifdef Windows, 2024-09-11) says the same.
    - All four binaries load and run on the console, so every import resolves there.
    - Neither page names Xbox or native DLLs. The first Partner Center submission is the real confirmation. If it does
      reject them: the .NET imports cannot be removed (every NativeAOT UWP app has them), while the Rust ones would
      need a patched std and the COM helpers replaced.
- Versions: production is `0.2.<run>.0` (the Store reserves the fourth part). Each submission must be higher than the
  last, so a Store upload comes from a new run, never "Re-run jobs" (same run number). Debug-server builds stay
  `0.2.<run>.<attempt - 1>` for sideload updates.
- Release versioning (owner, 2026-11-30; set up when the first release is prepared): users see MAJOR.MINOR only, and every
  Store release bumps the minor (fixes included); major for big changes; 0.9 for a test flight, 1.0 for the first public
  release. The package stays MAJOR.MINOR.<run>.0, Settings shows "1.2 (build 851)", the version lives in one repo file,
  and a release is tagged `v1.2`. Debug builds keep the current numbers; 0.2.<run> stays as is until then.
- Identity: the Store needs the identity Partner Center reserves. Set the repository variables
  `BALE_STORE_IDENTITY_NAME`, `BALE_STORE_PUBLISHER` (the `CN=...` value) and `BALE_STORE_PUBLISHER_DISPLAY_NAME` from
  Partner Center › Product management › Product identity. Production builds then stamp them, and CI's throwaway
  certificate takes that Publisher as its subject; debug-server builds keep `Bale.ClientForSilo` / `CN=Bale
  Development`, so both install side by side. These values are public, not secrets.

## Partner Center: capability justifications

The rest of the Partner Center text (listing, age rating, certification notes) is in
[store-listing.md](store-listing.md).


- **hevcPlayback** (restricted): required on Xbox for HEVC and 4K/HDR10 video through the system decoders (Microsoft's
  "Xbox HEVC/4K" guidance). Bale is a video player for the user's own Silo media server; without it HEVC and 4K HDR
  playback is unavailable. It also opts the app into the media memory budget.
- **privateNetworkClientServer**: reaching Silo servers on the user's home network (LAN addresses), and Silo's LAN
  server discovery on the sign-in screen.
- **internetClient**: reaching Silo servers over the internet, their artwork and metadata, and media streams.

The debug server's `rescap:inputInjectionBrokered` is not in production packages (CI refuses it).

## Store policies that apply

- **10.2.4, dependency on another service.** Bale is useless without a Silo server. Disclose that at the start of the
  Store description, for example "Bale is a client for Silo, a self-hosted media server; you need a Silo server to use
  it." (Silo's trademark policy: never name the app "Silo ...".)
- **10.3, testable product.** 10.3.1 asks for a working demo account and 10.3.2 a functional server. Use the public
  Silo demo server (address and login in the owner's submission notes, "Notes for certification"). Never write the
  address or the login in this repository. Say what to try: sign in, pick a profile, play a title.
- **10.4.2, starts promptly and stays responsive.** Every playback mount has a 45 s start budget (`start_budget.rs`)
  and the seek watchdog; launch navigates straight to the first page and loads from the network asynchronously. Check
  it in the reviewer run below.
- **10.5.1, privacy policy.** [PRIVACY.md](../PRIVACY.md); its GitHub URL is the Partner Center privacy policy URL.
  Bale sends credentials, viewing progress and device identity (device name, model, a random device id, client name,
  version and channel) to the Silo server the user chooses. It also loads images straight from DiceBear (preset
  avatars), TMDB (Requests posters) and YouTube (trailer thumbnails), and opens trailers on YouTube. Keep the policy's
  table in step with any new outside address. Settings › Server › About › Privacy Policy shows the link and a QR code
  (`LinkQrDialog`, `PRIVACY_POLICY` in `native/bale-app/src/settings_page/actions.rs`; Android's TvPrivacyPolicyDialog). Diagnostics are not built; if they are, opt-in uploads to
  the user's own server only, with the policy updated first.
- **10.5.4, secure transport.** Server setup tries HTTPS first (Auto order: HTTPS, then HTTP, then HTTP on 8090, as
  silo-android's ServerSetupAddress.kt). Plain HTTP needs the user's explicit consent per exact origin, after a warning
  ("Your password and what you watch will be sent unencrypted to {host}. Only do this on a network you trust."),
  stored as a digest (`http_origin_digest` in `native/bale-core/src/server_address.rs`). The consent is not limited to private addresses today; see
  the decisions below.
- **10.13.4, Xbox.** Bale never asks for or stores Microsoft account credentials (Silo accounts only, in the app's
  PasswordVault), sells nothing, and has no general file, storage or media browsing: only the server's catalog.
- **11.1 and 11.11, age rating.** Complete the IARC questionnaire in Partner Center. The app ships no media; all
  content comes from the user's own server after sign-in with a pre-existing account, the opt-in 11.11.3 names, and
  the server's profiles (with PINs) and its own controls apply.
- **10.2.5.** The production package installs and updates only through the Store (no self-update, no downloaded code).

## Xbox UX checklist

From the archived "Designing for Xbox and TV" and "Gamepad and remote control interactions". Bale's UI follows
silo-android's TV app (AGENTS.md); where that differs from Microsoft's guidance, the owner decides.

- **Controller-only, mouse mode off.** `App.xaml.cs` sets `RequiresPointerMode = WhenRequested` and no page requests the
  pointer, so the gamepad cursor never appears. Check: every screen works with the controller alone.
- **XY focus, no traps.** The root frame enables `XYFocusKeyboardNavigation`; what Rust draws has one element
  and moves its own focus (`native/bale-app/src/window`). Back always leaves a screen
  (`native/bale-app/src/navigation`). Check on the console: from any screen, Back reaches Home, and no direction gets stuck.
- **Title-safe area.** Bale draws edge to edge (`SetDesiredBoundsMode(UseCoreWindow)`), so text and interactive
  elements must stay 48 epx from the left and right and 27 epx from the top and bottom. Nothing checks this
  automatically: screenshot each screen on the console (`xbox-screenshot.sh`) and look at the edges, the player's
  controls and the Options panel included.
- **SystemMediaTransportControls.** The engine player registers with SMTC (`native/bale-native/src/film/controls.rs`): play, pause, next /
  fast-forward and previous / rewind from media remotes and the system overlay, with the playback status kept current.
- **Text and control sizes.** Microsoft suggests at least 15 epx for main text, 12 epx for non-critical text and 32 epx
  high interactive elements (archived guidance, not a certification requirement). Per owner decision D10 (2026-12-01),
  Bale matches tvOS's halved point sizes everywhere — including captions (12/10), episodes (10/8.5), trailers (10.5/8.5),
  Settings group headers (9.5) and rail descriptions (8), picker detail/subtitle/hint (10/9.5/8.5), dialog body (11),
  action popover rows (11), eyebrows (11/8.5/7), and empty states (14/11); tabs are 30 epx high, buttons 32. A Store
  requirement only in the general 10.4 sense; see the decisions below.
- **Prompt start, suspend and resume.** Launch shows the first page without waiting on the network. Entering the
  background or suspending ends playback and frees what the last film left within the deadline
  (`native/bale-app/src/coming_back.rs`), restores the HDMI mode, and a closed player goes back to its page. Check: launch a game
  during playback, come back, and play again.
- **Memory.** The 1 GB app limit in Microsoft's 2017 guidance is out of date for this app type: Bale measured
  3328 MiB of app memory (one pool for CPU and GPU, ≤ 2857 MiB GPU-resident) on a Series X with hevcPlayback
  (docs/resource-budget.md, docs/gpu-tone-map.md "Measured limits"). Xbox One and Series S were not measured
  and may give less; the full measurements are in `Zorro92/xbox-console-profiler`, `docs/results.md`.

## Licences

- `THIRD_PARTY_NOTICES.md` lists every bundled component; on 2026-11-26 it gained the HTTPS stack bale_native.dll (then bale_core.dll) links
  in every build (ureq, rustls, ring, rustls-webpki, untrusted, subtle, webpki-roots and their helper crates) with the
  ISC, BSD-3-Clause and CDLA-Permissive-2.0 texts.
- FFmpeg is the LGPL-2.1-or-later build (no GPL, no version3, no encoders) shipped as separate DLLs, with corresponding
  source and provenance in its native release and `Licenses/FFmpeg/`.
- rav1g's licences (BSD-2-Clause, the AOM patent licence, rav1d's and the Rust crates') ship as `Licenses/rav1g/`, and
  the production check requires them.
- The FFmpegInteropX fork's Apache-2.0 NOTICE ships as `Licenses/FFmpegInteropX/NOTICE.txt`, taken from the wrapper
  package's `NOTICE` since 2.1.0-bale.91 (`$(PkgFFmpegInteropX_UWP_Lib)\NOTICE`); the hand copy is gone.
- Bale is AGPL-3.0-or-later. Partner Center lets a publisher supply its own licence terms instead of the Store's
  standard application licence; with copyleft components (Bale's AGPL, FFmpeg's LGPL) the owner should decide whether to
  do so, and say where the corresponding source is.
- In the app: Settings › Server › About › Licenses names the AGPL and links the source, the licences and the notices
  (text and QR code, `SOURCE` in `native/bale-app/src/settings_page/actions.rs`), next to App Version. The package carries Bale's `LICENSE` and
  `THIRD_PARTY_NOTICES.md` in `Licenses/` beside the components' texts.

## Owner checklist for submission

1. Reserve the app name in Partner Center (not "Silo ..."), set the three `BALE_STORE_*` repository variables from
   Product identity, and fill in the age rating (IARC), privacy policy URL, description (Silo dependency first),
   screenshots and the "Notes for certification" with the demo server and login. Store art is in `assets/store`
   (`scripts/export-store-art.sh`): 2:3 poster and 1:1 box art (title in the top two-thirds), the 300x300 app tile
   icon, 16:9 super hero art and the 1:1 featured promotional square (no title), and Xbox titled hero art. Branded key
   art (584x800) is retired for Xbox.
2. Justify the capabilities with the texts above (hevcPlayback is restricted and needs it).
3. Dispatch a production build (`gh workflow run ci.yml --ref main -f production=true`); confirm the Store rules check
   passed and read the WACK summary.
4. Reviewer-style run on a retail-like console: install the production package with
   `XBOX_HOST=... scripts/deploy-xbox.sh /tmp/bale-production` (with the Store identity it installs beside the debug
   build; with the development identity, uninstall the debug build first, since both can be version 0.2.<run>.0), then
   with the controller only: add the demo server, sign in, pick a profile, browse, play something (one HEVC/4K title
   and one AV1 title if the demo has them), seek, open Options, press Back to Home, suspend by launching a game,
   resume, play again. Check the title-safe edges on screenshots.
5. Check `bale.log` from that run (`scripts/xbox-logs.sh`): no addresses, tokens or server problem text.
6. Upload the production `.msix` from the same run.

## Decisions for the owner

- **Stats tab.** Resolved 2026-11-27 (owner): production Options › Stats shows only Apple's tvOS rows, in Apple's Playback,
  Stream and Engine sections (bale-core's `playback_stats/rows.rs`); the debug overlay stays debug-only.
- **The EXPERIMENTAL Settings group**: resolved 2026-11-27 (owner). Removed: dav1d always uses GPU grain, with no setting.
- **The debug server** is unauthenticated and listens on the whole LAN (port 8790) with input injection. Debug-server
  builds must never be installed on someone else's console; production has none of it (CI checks).
- **Plain HTTP to non-local servers.** Allowed today after the per-origin warning, as in the official clients. Restrict
  consent to private-network addresses in Store builds (10.5.4), or keep parity?
- **Text below Microsoft's minimums** (above): resolved 2026-12-01 (owner, D10). Match tvOS's halved point sizes
  everywhere, below Microsoft's 15 / 12 epx archived Xbox design guidance (a recommendation, not a certification
  requirement; `docs/ui-structure-audit.md` §6). Debug `layout text=floor` keeps the old floor for A/B comparison.
- **Debug-only native code**: resolved 2026-11-30. Caller audit of Bale's C# imports and the FFmpegInteropX fork's
  named loaders: `debug-probes` now gates bale_gpu's `bale_frame_observer_*` and `bale_gpu_engine_present`
  (`bale_gpu_engine_session_open` and `bale_gpu_engine_session_volume` went with their debug player on 2026-12-27), and bale_core's `bale_core_frames_*`.
  Their managed wrappers/imports compile only under `DEBUG_SERVER`; the observer and debug engine callers already did.
  Deleted the uncalled `bale_gpu_engine_session_set_target`, `bale_sub_overlay_load_ass` and
  `bale_sub_overlay_load_text`. The production engine retains its per-mount
  `bale_gpu_engine_session_open_target`, playback controls, events and stream selection; text subtitles (including the
  debug load tool) retain `bale_sub_overlay_load_text_styled`. The fork's tone-map, grain, bitmap, caption and memory
  ledger loaders keep their production exports. CI checks debug-only exports present in debug-server DLLs and absent
  in production DLLs, deleted exports absent everywhere, and scans representative export names in the package.
  None of the listed candidates remains unguarded.

- **Accessibility declaration** (deferred by the owner 2026-11-30): Partner Center's "tested to meet accessibility
  guidelines" box stays unticked. To earn it later: accessible names on icon-only buttons, posters and player controls;
  high-contrast support (`AccessibilitySettings.HighContrast`; Skyline colours are fixed today); contrast of text over
  artwork; the small-text decision above; then a Narrator pass on the console.

## After the first release

- **Older consoles (owner, 2026-12-01: after the first release).** Memory is only measured on a Series X. Ideas:
  read `AppMemoryUsageLimit` and the console model at launch and claim only what fits (e.g. 4K and AV1 at 4K only
  with enough room, else 1080p), testable on the Series X with a lowered pretend limit; and testers with an Xbox One
  or Series S in the Store test flight, with a hidden Settings › About line (memory limit and peak) or the opt-in
  diagnostics to report back. See docs/ui-memory.md for the current figures.

## Not verifiable on Linux

The Windows build (XAML, Native AOT, packaging), the exports of the real Windows DLLs, the marker scan on a real MSIX,
WACK itself, and everything on the console. The first production run (and the next push, for the debug direction of the
package scan) is where those checks first meet a real package.
