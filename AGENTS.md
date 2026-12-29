# Bale — guide for coding agents

Bale is a native Xbox client for [Silo](https://github.com/Silo-Server). The aim is a client the Silo
maintainers could adopt, so it follows Silo's conventions rather than inventing its own.

## UI: the spec in docs/ui/ is the source of truth (owner, 2026-12-02)

Bale's layout and look follow its own spec, indexed by `docs/ui/ui-spec.md`. Read it, and `docs/ui/AGENTS.md` for the
workflow, before you change anything the user sees.

- **Spec first:** a UI change starts in the spec, is rendered and approved by the owner, then built. Code reads sizes
  from the spec's tokens (`LayoutTokens` in C#), never literal layout numbers.
- **The spec is written by the main Bale thread with the owner.** Delegated agents and subagents don't edit it
  unless the brief gives the exact wording; they report proposed changes instead.
- **Ask before deviating:** if anything seems to require deviating from the spec or your brief (a size, gap,
  behaviour, an extra rule), stop and ask the parent first. Never decide it alone.
- `docs/ui` is a Git submodule (public repository getbale/bale-spec). After a clone or `git worktree add`, run
  `git submodule update --init` (the pre-push hook and the UI token tests need it). A spec change is committed and
  pushed there (branch `main`) first; Bale then commits the new submodule commit, usually with the code that follows it.
- **Use the shared building blocks, don't copy them** (owner 2026-12-08): rails, grids, menus and lists share code in
  `native/bale-ui`. If a block can't do what a page needs, extend it or ask; never fork it. When the spec
  turns a page into a grid or list, move the page onto the block in the same change.
- Before you change focus, keys or Back, read the focus router's rules in `docs/ui/behavior-spec.md`.

## Behaviour and features: match the official Silo TV apps

Find out what the official app does and copy it, unless the spec says otherwise. **The Apple TV (tvOS) app is the
reference (owner, 2026-12-01)**; use Android TV as the second source, and for D-pad/remote details tvOS doesn't have.

- Before you look something up in the official apps, read `docs/parity.md` (repos, files, the reference emulator, API
  contracts, unit mapping).
- **Before you change behaviour to match an official app, read `docs/deviations.md`.** It lists where Bale differs on
  purpose (player controller map, version choice by display, Calendar focus, track picks, captions, decoder and
  brightness settings...). Keep those; don't "fix" them back.
- **Playback planning and routing follow the Apple TV app and its engine AetherEngine** (owner, 2026-11-17; LGPL-3: read
  for behaviour, copy no code), wherever Xbox hardware allows. Gap analysis: `docs/apple-protocol-parity.md`.

## Layout of the repo

| Path | What |
|---|---|
| `src/Bale.Core` | Sign-in, sessions, browse/search models, C# wrappers of the Rust logic |
| `tests/Bale.Core.Tests` | xUnit tests for Core. `Reference/`: what Rust is compared with, such as the generated C# client (Kiota) of the Silo API |
| `src/Bale.Xbox` | The app in C# that `native/bale-xbox` replaced: no longer packaged, deleted in step 10 of `docs/rust-app-plan.md` |
| `native/bale-ui` | The UI, drawn in Rust on the system compositor |
| `native/bale-core` | Every request to the server, and logic, in Rust (`docs/rust-port.md`) |
| `native/bale-cli` | `bale-cli`: runs Bale's requests against a real server from a terminal (keeps a dev session) |
| `native/bale-native` | The one Rust library of the C# app, made of those two (`bale_native.dll` / `libbale_native.so`), and the C ABI of the pages |
| `native/bale-xbox` | The Xbox app: a program in Rust (`bale.exe`), without .NET and XAML, and the scripts of its package (its `README.md`) |
| `native/bale-gpu` | Rust GPU/media layer (`bale_gpu.dll`, C ABI, static CRT) |
| `scripts/` | Build tools, deploy, logs, screenshots, remote control, generating the tests' API client |

Keep logic where it can be tested on Linux: `native/bale-core` or `Bale.Core`. Write a new endpoint in Rust
(`native/bale-core/src`; `docs/rust-port.md`, "Page data") against silo-server's `contracts/api/v2/openapi.json`. The
client in `tests/Bale.Core.Tests/Reference/Api` is only the tests' reference: don't edit it by hand,
`scripts/generate-api.sh` writes it from the contract at a pinned silo-server commit.

## Developing (Linux only; nobody here has Windows)

```sh
export PATH=$HOME/.dotnet:$PATH          # .NET 11 SDK
(cd native/bale-native && cargo build --release --locked --features debug-probes)   # the tests load it
dotnet test tests/Bale.Core.Tests
cargo run --release --manifest-path native/bale-cli/Cargo.toml -- home   # real home rows (after `login <server>`)
```

- Warnings are errors in every project. Lint Rust with `cargo clippy --all-targets --locked -- -D warnings`; plain
  `cargo clippy` skips tests.
- `src/Bale.Xbox` doesn't build with `dotnet` on Linux. `scripts/check-cswinrt.sh` (skill `cswinrt-check`) catches CsWinRT
  errors and `scripts/check-fxc.sh` shader errors. Shaders stay SM5/FXC; a DXC pass is no evidence.
- `native/bale-xbox/package/build.sh --as-bale <version> <output folder>` makes a test package on Linux, with `--release` the one
  for users; `scripts/setup-xbox-tools.sh` installs its tools (`docs/building.md`). The main thread builds the packages for the console.
- Run `scripts/install-git-hooks.sh` once per clone. The pre-push hook is the only check on a push: push with
  `scripts/push-main.sh`. GitHub CI runs only when dispatched by hand, with `production=true` only when the owner asks.
- Before you change the hook, CI, the FXC or CsWinRT checks, or the packaging, read `docs/building.md`.

**Verify every UI or behavior change on the console** by driving it with `scripts/bale-debug.sh` and taking a screenshot
(a delegated agent leaves this to its parent unless the brief says otherwise). Don't report a change as working from a
successful build alone.

- Read `docs/debug-tools.md` before you use the console (all commands, navigation advice, how the scripts find it). It is
  shared with other projects: `xbox-lock claim <holder> "<what>" <minutes>` first, `xbox-lock release <holder>` after.
- `scripts/deploy-xbox.sh <package folder>` installs a test build and launches it. Use `home`/`open` by content id rather
  than long key sequences, and stop after two navigation failures in a row.
- The debug server (port 8790, unauthenticated and reachable from the whole LAN) is compiled only into packages
  built without `--release`. The one with `--release` ships; never install a debug-server build on someone else's
  console. Store items: `docs/store-readiness.md`.

## UWP and Native AOT

Read `docs/uwp-pitfalls.md` before you change C# or XAML in `src/Bale.Xbox`, or when the app crashes or a control
misbehaves only on the console: code that compiles fine has often crashed there. The most important ones:

- Don't read XAML resources from code (`Application.Current.Resources["..."]`): `InvalidCastException`.
- WinRT objects may come back as a base type (`ContentControl`, `FrameworkElement`): match on that, don't cast.
- An exception thrown from a handler attached with `AddHandler(..., handledEventsToo: true)` ends the app without a log
  line. Wrap those handlers in try/catch and log.
- When the app dies with nothing logged, it's native: add `Log.Info` breadcrumbs, redeploy and read `xbox-logs.sh`.

Look up UWP media and Xbox behaviour in Microsoft's docs before guessing (links in the same file).

## Console resource limits (check every design decision against them)

Owner rule (2026-11-20): every design decision (where work runs, buffer/pool sizes, threads, CPU vs GPU,
copies, bit depth) is checked against the measured limits and says which limit it is sized for. Source of
truth: `docs/gpu-tone-map.md` "Measured limits"; budget per part: `docs/resource-budget.md`.
For Bale, a normal app with hevcPlayback on the Series X (Xbox One and Series S not measured yet, so expect less
headroom there):

- 3328 MiB app memory, one pool for CPU and GPU; GPU-resident memory ≤ ~2857 MiB (DXGI budget).
- ~1.86 TFLOP/s GPU compute (about 1/6 of the console); the queue isn't preempted.
- 4 cores (8 logical CPUs) shared with the system; throughput stops growing beyond 4 threads.
- The idle state (~10 s after the last input, i.e. all real playback) slows the CPU ~21-25%, CPU RAM copies
  3.6-4x and GPU copies ~2.4x. GPU compute isn't slowed.
- So: put heavy per-frame work in GPU compute; touch whole frames on the CPU at most once; avoid extra
  full-frame copies on either side. `expandedResources`/Game mode is not an option (Store rejects it).

## Playback

**The rules in `docs/playback/` are binding. Read the relevant file before you change anything** under
`src/Bale.Core/Playback/`, the player, engine, FFmpeg, tone-map, subtitle or audio code in `src/Bale.Xbox/`
(`PlayerPage*`, `Services/*Engine*`, `*Ffmpeg*`, `*ToneMap*`, `*Subtitle*`, `*Audio*`, `*Playback*`), `native/`
playback code, `scripts/ffmpeg-native.json` or `scripts/rav1g.json`: `decoder-policy.md` (decoder routes, claims,
HDR/Dolby Vision, bit depth, FFmpeg, AV1/rav1g, subtitles, audio, start budget, seek watchdog), `skip-transport.md`
(LT/RT and J/L skips), `audio-switch.md` and `diagnostics.md` (console throttling, debug probes, memory readings).
Always in force:

- Prefer direct play, then remux without transcode, then transcode last; the console handles as much as it can.
- Dolby Vision is passed through untouched or dropped, never processed or tone-mapped by Bale (owner 2026-11-17).
- Work at source bit depth, deliver at display depth; never reduce processing depth.
- Never let Media Foundation scale 4K SDR to a smaller display (its video processor leaks on Xbox).
- No locking FFmpegInteropX calls on the UI thread during playback.
- Never select 120 Hz for media; use at most 60 Hz.
- Never print media URLs, stream grants, headers or media/session exception messages.
- Shaders stay SM5/FXC; never run D3D12 video queries in production.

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
