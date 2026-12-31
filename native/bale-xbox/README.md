# Bale as a program in Rust

`bale.exe` is the Xbox app. It has the window, the keys and Back, says when Bale leaves the screen and comes back, gives the player
its place, switches the TV's mode and answers Narrator; the pages, the player's rules and the requests are the crates beside it in `native/`.

| Where | What |
| --- | --- |
| `src/view.rs`, `window.rs`, `thread.rs` | the start, the window's places from the back to the front, the window's thread |
| `src/host.rs`, `keys.rs`, `failure.rs` | what the pages ask of the window, the keys, the message when nothing can be drawn |
| `src/leaving.rs` | the background, suspending and coming back |
| `src/players.rs`, `player*.rs`, `film_*.rs`, `hdmi.rs` | the players' places, the film's picture and memory, the TV's mode |
| `src/narrator.rs` | what a screen reader finds and hears |
| `native/bale-app/src/program` | the rules behind all of this, with their tests on Linux |
| `native/bale-native/src/program.rs` | what it calls of the library |

A new rule belongs in `bale-app`, with a test; this crate has the calls of Windows.

## Build (on Linux)

    scripts/setup-xbox-tools.sh <tools folder>     # once
    . <tools folder>/env
    native/bale-xbox/package/build.sh --as-bale 0.2.1.0 <output folder>

It leaves a signed `.msix` and its `.cer`. Use a new version for every build. Everything in the package comes from this repository
and from pinned downloads, checked with their SHA-256 on every build. After the first build it needs no
network.

- `--as-bale` gives it Bale's own identity: it is installed over Bale, as an update, when its version is higher. Without it the
  package is `Bale.RustTest`, "Bale Rust", which installs beside Bale and keeps its own sign-in and settings.
- `--release` builds it without `debug-probes`, as users get it.
- With both it is a package for the Store, whose version ends in `.0`. The variables `BALE_STORE_IDENTITY_NAME`,
  `BALE_STORE_PUBLISHER` and `BALE_STORE_PUBLISHER_DISPLAY_NAME` give it the identity that Partner Center reserved
  (docs/store-readiness.md); every other package ignores them. It is then signed with a certificate of its own.

A debug package can take a test build of rav1g instead of the pinned one: `RAV1G_TEST_TAG` names a release of `getbale/rav1g`,
`RAV1G_TEST_DLL_SHA256`, `RAV1G_TEST_HEADER_SHA256` and `RAV1G_TEST_LICENSES_SHA256` are the SHA-256 of its files. All four or none;
a build with `--release` refuses them.

What has to be installed: Rust (rustup) with the target `x86_64-pc-windows-msvc`, and the few packages of the distribution that
`scripts/setup-xbox-tools.sh` names in its first lines. That script puts everything else in one folder, pinned in
`scripts/xbox-tools.json`: LLVM (`clang`, `clang-cl`, `lld-link`, `llvm-lib`, `llvm-rc`), `nasm`, `uv`, `cargo xwin` with Microsoft's
headers and libraries, `makemsix`, `osslsigncode` and `pri` (pri-rs). Its `env` sets the first two variables:

| Variable | What |
| --- | --- |
| `XWIN_DIR` | the folder `xwin/` in the cache of `cargo xwin`, with Microsoft's headers and libraries. `bale.exe` holds the C runtime from it: another copy than the script's may have another one |
| `MSIX_TOOLS_DIR` | the folder with `msix-build/`, `osslsigncode-build/` and `pri/` |
| `BALE_PARTS_CACHE` | where the downloads and the built libass are kept; without it the ignored `.cache/` of the repository |
| `CARGO_TARGET_DIR` | where cargo builds, and where the layout and the certificate are (`package/`); without it `target/` here |
| `BALE_FXC_CACHE`, `BALE_WINE_CACHE` | the shader compiler and its Wine (`scripts/fxc/setup.sh`) |

What `build.sh` does, step by step:

| Script | What |
| --- | --- |
| `package/check_notices.py` | every crate in the two binaries is named in `THIRD_PARTY_NOTICES.md`; without `debug-probes` they hold no ass-rs |
| `package/fetch_parts.py` | FFmpeg, FFmpegInteropX and rav1g with its licences, as `scripts/*.json` pin them (`package/pins.py`) |
| `scripts/build-libass-native.sh` | libass with FreeType, FriBidi and HarfBuzz, static, once for each pin and compiler |
| `cargo xwin build` | `bale_gpu.dll` (native/bale-gpu, its shaders with Microsoft's fxc under Wine) and `bale.exe`; `package/rustc.sh` and a flag take the build machine's paths out of the panic messages |
| `package/make_layout.py` | the package's files, and its manifest from `package/AppxManifest.xml` |
| `pri new` | `resources.pri`, the index by which Windows finds a picture's file for a size: `StoreLogo.png` in the manifest is `StoreLogo.scale-200.png`. `picture_index.py` then takes out its AutoMerge flag, which the certification kit refuses |
| `makemsix`, `osslsigncode` | the package, signed with a throwaway certificate that is kept for the next build; its subject is the publisher that `package/identity.py` names |
| `package/check_package.py` | the Store's rules, the classes of FFmpegInteropX, the libraries and the licences; a package that breaks one is not delivered |

`check_package.py` looks for texts of the debug code: all of them must be in a debug package, and none in a release one. When such
a text changes, it says so.

`package/gpu_exports.py` lists what `bale_gpu.dll` must export in every build, in a debug one alone, and no longer. A new export goes
into one of the lists: a test of native/bale-gpu compares them with the sources.

GitHub CI builds with this script too, but only when a production build is dispatched (`docs/building.md`).

The scripts' own tests need no network and no Windows headers:

    uv run --no-project python -m unittest discover -s native/bale-xbox/package

The package needs the C++ runtime (`Microsoft.VCLibs.140.00`), which is on every console that has had Bale.

## Install

    XBOX_HOST=<console> scripts/deploy-xbox.sh <output folder>

## Log and debug server

`LocalState/bale.log` (native/bale-core/src/app_log.rs): a line for each step of the start, for each time
that the system says something, for whatever fails with its number, and what the player and the pages write. It has no names and no
addresses.

A debug build has the debug server on port 8790 (scripts/bale-debug.sh; docs/debug-tools.md).
