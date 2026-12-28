<!-- Moved verbatim from AGENTS.md on 2026-12-19. -->

# Build checks, CI and test packages

Warnings are errors in every project (Directory.Build.props), the Windows Xbox build included, so a
new CsWinRT/nullability warning turns CI red instead of piling up in the log. Run
`scripts/install-git-hooks.sh` once per clone. GitHub CI runs only when dispatched by hand (owner 2026-12-04:
production builds or a one-off check), so the pre-push hook is the check on every push: it lints every Rust crate
(`cargo fmt --check` and `cargo clippy --all-targets --locked -- -D warnings`, so test code is linted too, plus
bale-gpu for `x86_64-pc-windows-msvc` when that target is installed), rebuilds the Rust library and runs the
.NET tests, the Rust unit tests of each crate whose inputs changed (bale-core
with and without `debug-probes`, bale-gpu with `stage-timing,debug-probes`, bale-ui, bale-app, bale-native and bale-cli), and stops the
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
and `scripts/bale-debug.sh` drives and inspects the app (keys, focus, `where`, `targets`, `open`/`play` by content id,
screenshots, logs, debug switches). Full command reference and navigation advice: `docs/debug-tools.md`. Use
`home`/`open` by content id rather than long key sequences, and stop after two navigation failures in a row.

## The program in Rust

`native/bale-xbox/package/build.sh` makes the package of `bale.exe`, Bale without .NET and XAML, on Linux: with an identity of
its own (`Bale.RustTest`), so that it installs beside Bale. It needs this repository and the pinned downloads alone, and nothing of
the C# app's build. How to call it, and what each of its scripts does, is in `native/bale-xbox/README.md`. The pre-push hook lints the crate as it does the others, for
Linux and for Windows, with and without `debug-probes`; its rules have their tests in `native/bale-app/src/program`. GitHub CI
doesn't build it.
