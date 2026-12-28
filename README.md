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
| `src/Bale.Core` | Sign-in, session handling, and the C# side of what `native/bale-core` does | Linux, macOS, Windows |
| `tests/Bale.Core.Tests` | Unit tests for Core | Linux, macOS, Windows |
| `native/bale-core` | Every request to the Silo server and Core's logic in Rust, loaded as a library by the tests and the Xbox app ([docs/rust-port.md](docs/rust-port.md)) | Linux, Windows |
| `native/bale-cli` | `bale-cli`, a developer tool that makes the app's requests to a real server from a terminal | Linux |
| `src/Bale.Xbox` | The Xbox app: UWP on .NET 11 with Native AOT | Windows (CI does this for you) |
| `native/bale-gpu` | Rust GPU and media layer that the Xbox app loads: tone mapping, film grain, the subtitle and caption overlay, the player's engine session | Windows (CI does this for you) |

Keep logic in `Bale.Core` wherever possible so it can be developed and tested without Windows.

## Developing on Linux

You need the [.NET 11 SDK](https://dotnet.microsoft.com/download), [Rust](https://rustup.rs), `gh`, `curl` and `jq`.
The tests load the library that cargo builds in `native/bale-native`, so build it first.

```sh
(cd native/bale-native && cargo build --release --locked --features debug-probes)
dotnet test tests/Bale.Core.Tests

# Try sign-in against your own server: prints a code to approve in Silo.
cargo run --release --manifest-path native/bale-cli/Cargo.toml -- login https://silo.example.com
```

### Requests to the Silo server

The app's requests are written in Rust, in `native/bale-core/src` ("Page data" in
[docs/rust-port.md](docs/rust-port.md)). To use a new endpoint, write it there against `contracts/api/v2/openapi.json`
in [Silo-Server/silo-server](https://github.com/Silo-Server/silo-server).

The tests compare those requests, and what is read of the answers, with a C# client in
`tests/Bale.Core.Tests/Reference/Api`, which the app doesn't have. [Kiota](https://learn.microsoft.com/openapi/kiota/)
generates it from the same file, pinned to a commit in `scripts/generate-api.sh`. To compare another endpoint, add an
`--include-path` line there and run:

```sh
./scripts/generate-api.sh
```

Don't edit the generated files by hand.

## Running on an Xbox

1. Put the console in [Developer Mode](https://learn.microsoft.com/windows/uwp/xbox-apps/devkit-activation)
   and turn on Device Portal in Dev Home.
2. Build a signed test `.msix` with the debug server (`-p:BaleDebugServer=true`). Pushes run no GitHub CI (the pre-push hook
   checks locally): CI builds Windows packages only when a production build is dispatched (`production=true`).
3. Install and launch it from Linux:

   ```sh
   XBOX_HOST=<your Xbox IP> ./scripts/deploy-xbox.sh <folder with the .msix>
   ```

   Add `XBOX_USER` and `XBOX_PASS` if Device Portal asks for a login.
4. See what's on the TV without getting up: `XBOX_HOST=<your Xbox IP> ./scripts/xbox-screenshot.sh`
   If a launch fails with HTTP 400, `deploy-xbox.sh` says why: a signed-out console user (`scripts/xbox-signin.sh`), or
   an app that died at start (look for a crash dump with `scripts/bale-debug.sh alive`).
5. Read Bale's log from the console: `XBOX_HOST=<your Xbox IP> ./scripts/xbox-logs.sh`
6. Drive and inspect the running app from Linux (debug-server builds only): `./scripts/bale-debug.sh log`, `press down a`, `type dune`, `focus`, `where`. See `native/bale-app/src/debug_server/`. A local build gets the debug server only with `-p:BaleDebugServer=true`; the default build is the one to ship (see `docs/store-readiness.md`).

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
