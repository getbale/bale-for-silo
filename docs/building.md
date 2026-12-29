<!-- Moved verbatim from AGENTS.md on 2026-12-19. -->

# Build checks, CI and test packages

Warnings are errors in every project (Directory.Build.props). Run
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
Nothing builds the C# app (`src/Bale.Xbox`) as a package any more. While its code is here, `scripts/check-cswinrt.sh` (skill
`cswinrt-check`) compiles it for CsWinRT analyzer errors such as CsWinRT1028; the pre-push hook runs it when C# inputs changed. FXC-only shader
errors (e.g. X3571 under `/WX`) show up in the package's build, and sooner with `scripts/check-fxc.sh` (`--self-test`
proves it fails) runs Microsoft's real fxc.exe, pinned with its SHA256 in `scripts/fxc-tool.json` and cached in
`~/.cache/bale-fxc`, under a pinned portable host Wine (same file; cached in `~/.cache/bale-wine`, no container, run
offline via `unshare -rcn`) through `build.rs` with `FXC=scripts/fxc-wine.sh`
(~30 s warm). The pre-push hook runs it when `native/bale-gpu/shaders/`, `build.rs` or the check's files changed, stops
on fxc errors and only warns when a download or the Wine setup fails. Shaders stay SM5/FXC; a DXC pass is no evidence. GitHub CI (`.github/workflows/ci.yml`) has no push or pull-request trigger (owner 2026-12-04). It builds the
packages only when dispatched with `production=true`, which happens only when the owner asks for a production build: the debug-server
and the production package on Linux, with the script below, then the Windows App Certification Kit on the production one. Console
test packages are built with the same script. The console is shared with other projects: take it with the machine-wide
`xbox-lock claim <holder> "<what>" <minutes>` first and `xbox-lock release <holder>` after; the console scripts refuse
(exit 3) while another holder has it (`scripts/xbox-host.sh`, `xbox_lock_check`; holder from `XBOX_LOCK_HOLDER`, default Bale). Then (the scripts find the console by `XBOX_HOST`, else `XBOX.lan`, `XBOX.local`, `XBOX`; see `docs/debug-tools.md`), `./scripts/deploy-xbox.sh <package folder>` installs a test build and launches it,
and `scripts/bale-debug.sh` drives and inspects the app (keys, focus, `where`, `targets`, `open`/`play` by content id,
screenshots, logs, debug switches). Full command reference and navigation advice: `docs/debug-tools.md`. Use
`home`/`open` by content id rather than long key sequences, and stop after two navigation failures in a row.

## The package

`native/bale-xbox/package/build.sh` makes Bale's package (`bale.exe`, without .NET and XAML) on Linux, from this repository and pinned
downloads alone. CI runs the same script. What it does and all its switches are in `native/bale-xbox/README.md`.

```sh
rustup target add x86_64-pc-windows-msvc
scripts/setup-xbox-tools.sh <tools folder>     # once: LLVM, cargo xwin, the Windows headers, the packaging tools, all pinned
. <tools folder>/env
native/bale-xbox/package/build.sh --as-bale 0.2.<n>.<m> <output folder>             # to test: with the debug server
native/bale-xbox/package/build.sh --release --as-bale 0.2.<n>.0 <output folder>     # as users get it
scripts/deploy-xbox.sh <output folder>
```

`--as-bale` installs over Bale, as an update: the version must be higher than the installed one. Without it the package has an
identity of its own (`Bale.RustTest`) and installs beside Bale, with its own sign-in.

`build.sh` checks each package before it hands it out (`check_package.py`; docs/store-readiness.md has the rules). After a change to
a script in `native/bale-xbox/package`, run its tests and `shellcheck`: the pre-push hook doesn't.

```sh
uv run --no-project python -m unittest discover -s native/bale-xbox/package
```

The pre-push hook lints the crate as it does the others, for Linux and for Windows, with and without `debug-probes`; its rules
have their tests in `native/bale-app/src/program`.
