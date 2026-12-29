<h1 align="center"><img src="assets/logo/bale-lockup.svg" alt="Bale" width="320"></h1>

A native Xbox client for [Silo](https://siloserver.org), the self-hosted media server.

Bale is an independent, community project. It is not affiliated with or endorsed by the Silo
project. *Silo* and the Silo logo are trademarks of Silo Media L.L.C.

> **Status:** working toward a beta and a Store release. Bale signs in to a Silo server with a sign-in code and
> browses Home, libraries, search, people and title pages. Playback covers direct play, server remux and server
> transcode: hardware decode where the console takes the stream, FFmpegInteropX for MKV, AV1, VP9 and HLS, AV1 on
> the rav1g GPU decoder with dav1d as the fallback, and HDR tone-mapped to SDR on SDR TVs. Subtitles and
> CEA-608 captions are drawn by Bale's own renderer on libass. Items the console hasn't confirmed yet are marked
> "console check pending" in [docs/parity-backlog.md](docs/parity-backlog.md). Not yet: shuffle, audiobooks, Dolby
> Vision output and CEA-708 captions. The package is prepared for Store certification; see
> [docs/store-readiness.md](docs/store-readiness.md).

## How it's built

| Part | What it is | Builds on |
|---|---|---|
| `native/bale-xbox` | The Xbox app: a Windows program in Rust, and the scripts that make its package | Linux |
| `native/bale-native` | What the program is made of: the window of the pages, the player and the debug server | Linux |
| `native/bale-app` | The logic of the pages, the player and the debug server, without a call of Windows | Linux, Windows |
| `native/bale-ui` | The UI, drawn on the system compositor | Linux |
| `native/bale-core` | Every request to the Silo server, sign-in, and the rules of playback ([docs/rust-port.md](docs/rust-port.md)) | Linux, Windows |
| `native/bale-gpu` | GPU and media layer that the Xbox app loads: tone mapping, film grain, the subtitle and caption overlay, the player's engine session | Linux |
| `native/bale-cli` | `bale-cli`, a developer tool that makes the app's requests to a real server from a terminal | Linux |

Keep logic in `native/bale-core` or `native/bale-app` wherever possible, so it can be developed and tested without Windows.

## Developing on Linux

You need [Rust](https://rustup.rs), `gh`, `curl` and `jq`. The UI specification is a submodule, which some tests read.

```sh
git submodule update --init
(cd native/bale-core && cargo test --release --locked)
(cd native/bale-app && cargo test --release --locked)

# Try sign-in against your own server: prints a code to approve in Silo.
cargo run --release --manifest-path native/bale-cli/Cargo.toml -- login https://silo.example.com
```

### Requests to the Silo server

The app's requests are written in Rust, in `native/bale-core/src` ("Page data" in
[docs/rust-port.md](docs/rust-port.md)). To use a new endpoint, write it there against `contracts/api/v2/openapi.json`
in [Silo-Server/silo-server](https://github.com/Silo-Server/silo-server).

## Running on an Xbox

1. Put the console in [Developer Mode](https://learn.microsoft.com/windows/uwp/xbox-apps/devkit-activation)
   and turn on Device Portal in Dev Home.
2. Build a signed package with the debug server, on x64 Linux. The first line installs the tools, once; the script starts
   with the names of the few packages of your distribution that it needs:

   ```sh
   rustup target add x86_64-pc-windows-msvc && scripts/setup-xbox-tools.sh ~/bale-tools
   . ~/bale-tools/env
   native/bale-xbox/package/build.sh --as-bale 0.2.1.0 <output folder>
   ```

   Use a higher version for every build. More in [native/bale-xbox/README.md](native/bale-xbox/README.md). GitHub CI builds
   packages only when a production build is dispatched (`production=true`).
3. Install and launch it:

   ```sh
   XBOX_HOST=<your Xbox IP> ./scripts/deploy-xbox.sh <output folder>
   ```

   Add `XBOX_USER` and `XBOX_PASS` if Device Portal asks for a login.
4. See what's on the TV without getting up: `XBOX_HOST=<your Xbox IP> ./scripts/xbox-screenshot.sh`
   If a launch fails with HTTP 400, `deploy-xbox.sh` says why: a signed-out console user (`scripts/xbox-signin.sh`), or
   an app that died at start (look for a crash dump with `scripts/bale-debug.sh alive`).
5. Read Bale's log from the console: `XBOX_HOST=<your Xbox IP> ./scripts/xbox-logs.sh`
6. Drive and inspect the running app from Linux (debug-server builds only): `./scripts/bale-debug.sh log`, `press down a`, `type dune`, `focus`, `where`. See `native/bale-app/src/debug_server/`. `build.sh --release` leaves the debug server out: that is the package to ship (see `docs/store-readiness.md`).

## Contributing with an AI agent

See [AGENTS.md](AGENTS.md) (and `CLAUDE.md` for Claude Code, with a `verify-on-xbox` skill in `.claude/skills`).

## Related projects

- [ass-rs](https://github.com/wiedymi/ass-rs) is a pure-Rust ASS/SSA parser, editor and renderer. Bale's subtitle
  renderer is built on libass. ass-rs is the pure-Rust option we are watching, and we may use it as a future
  renderer as it moves toward parity with libass.

## License

[GNU AGPL v3.0 or later](LICENSE), the same license as Silo.

The Bale name and logo are not covered by the AGPL: the logo files are all rights reserved, and a fork you
distribute needs its own name and logo. See [TRADEMARK.md](TRADEMARK.md).

## Privacy

Bale has no analytics or telemetry. What it sends, and to whom, is in [PRIVACY.md](PRIVACY.md).
