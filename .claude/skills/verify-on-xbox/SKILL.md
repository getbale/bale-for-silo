---
name: verify-on-xbox
description: Build Bale, install it on the Xbox, drive it with real controller input and screenshots, and check the result against Silo's official Android TV / Apple TV apps. Use after any change to the Xbox app's UI or behavior, or when the user reports something looks or behaves wrong on the console.
---

# Verify on Xbox

Verification of Bale's Xbox app happens on the real console.
Never call a UI or behavior change done from a green build alone.

Needs the console: the scripts use `XBOX_HOST`, else find it as `XBOX.lan`/`XBOX.local`/`XBOX` (ask the user for its name or IP only if none answers), `gh` signed in, and a debug-server build
(the debug server on port 8790): console test packages are one (`native/bale-xbox/package/build.sh --as-bale`; with
`--release` it is the shipping build without it). Pushes build no package (owner 2026-12-04); the main thread builds test packages.

## 1. Know what "right" is before looking

Find how the official client does it, so the check has a target:

- Behavior and values: `Silo-Server/silo-android`, `androidTvApp/src/androidMain/kotlin/org/siloserver/silo/tv/ui/...`
  (`gh api repos/Silo-Server/silo-android/contents/<path> --jq .content | base64 -d`).
- Design intent and focus model: `Silo-Server/silo-apple` `docs/skyline-design-guide.md`, `docs/tvos-focus.md`.
- What it looks like now: drive the real app with `scripts/silo-tv-reference.sh` (`start`, `key …`,
  `shot ref.png`) to the same screen and state, and compare with Bale's screenshot. Halve its
  1920x1080 pixels for Bale's layout units. The PNGs in the official repos are out of date.

Write down the expected result in one or two lines (e.g. "Down from the top bar returns to the
last-focused card, TvMainShell focusRestorer").

## 2. Build and install

```sh
export PATH=$HOME/.dotnet:$PATH
dotnet test tests/Bale.Core.Tests            # Core must pass first
scripts/push-main.sh                         # the pre-push hook runs the checks; no GitHub CI
xbox-lock claim Bale "<what>" <minutes>      # shared console; release with xbox-lock release Bale "<state>"
./scripts/deploy-xbox.sh <package folder>    # installs a test build (newer version) and launches it
```

Wait ~15 s for launch, then confirm it's alive: `./scripts/bale-debug.sh focus`.
If the debug port doesn't answer, check `./scripts/xbox-logs.sh` and that `bale.exe` is running
(`curl -sk https://$XBOX_HOST:11443/api/resourcemanager/processes`); a fresh `deploy-xbox.sh` of a
**newer** build has restored the port before.

**Never reinstall the version that is already installed** (same package, or an older one). On
2026-11-15 reinstalling 0.1.526 over itself left port 8790 silently dropped while Bale ran and logged
"listening"; relaunches, further reinstalls and even a console restart didn't clear it. Installing
a newer build did (docs/rust-port.md, slice 3). Every test install must have a newer version than the
installed one.
Older builds are refused as downgrades anyway.

Right after launch the profile picker has no focus for a moment: wait for `focus` to report the
profile before pressing Enter, or the key is lost and a following `play` gets HTTP 409.

## 3. Rules while driving (learned the hard way)

The console runs the user's real account against their real Silo server.

- **Be deliberate about writes** to the user's library (watchlist, favorite, watched, ratings,
  progress). Testing them is fine and has found real bugs, but prefer the least destructive one
  (watchlist add then remove), say what you're about to change, and undo it afterwards. Know that
  marking a series watched and then unwatched wipes its real per-episode history.
- **Don't press A in the profile menu by accident.** Check `focus` before every A: if it says
  `SwitchProfileRow`, `Sign Out` or anything in `ProfilePanel` and that isn't the test, back out with B.
- **Check focus after each step** instead of firing long press sequences blind; one surprise
  (a panel opening, the on-screen keyboard) turns the rest of the sequence into random input.
- **The on-screen keyboard captures the d-pad.** After `type`, press B once to close it, then
  check `focus` before moving on. B on the sign-in screen exits the app.
- If the app ends up somewhere unexpected (signed out, exited), stop and tell the user rather
  than trying to put it back.

## 4. Drive the exact scenario

Use `./scripts/bale-debug.sh targets` and `./scripts/bale-debug.sh goto "Unwatched#2"` to get into
position for setup only. goto only focuses; press `enter` yourself. It exits non-zero when nothing
matches or focus still lands elsewhere, so chain the following keys with `&&` (an unchecked Enter after
a miss opens whatever had focus). Then drive the behavior under test with real `key`/`press` input, never `goto`.

Reproduce what the user did, or the interaction you changed, with real input:

```sh
./scripts/bale-debug.sh press down down right up   # each press prints what took focus
./scripts/bale-debug.sh key escape                 # keyboard
./scripts/bale-debug.sh type dune
./scripts/bale-debug.sh log                        # live log while you drive (Ctrl+C)
```

Print every step; don't collapse output with `uniq`/`tail`, which has hidden the real sequence before.
Go one step past the edge the user mentions (past the last card, Up from the first row, Back
from Home): that's where the bugs have been.

## 5. Look at it

```sh
./scripts/xbox-screenshot.sh /tmp/shot.png && magick /tmp/shot.png -resize 960x540 /tmp/shot-small.png
```

Read the image and compare it with the official reference: sizes, shapes (pills not ovals),
focus ring fully visible, what moved and what didn't.

## 6. If it crashed or misbehaved

- `./scripts/xbox-logs.sh 80` for errors; the file log survives crashes, the live log doesn't.
- Nothing logged means a native failure: add `Log.Info` breadcrumbs around the suspect step,
  redeploy, and read which breadcrumb was last.
- Check `docs/uwp-pitfalls.md` first; most console-only failures so far were one of those.

## 7. Report

Say what you expected (and from which official file), what you pressed, what happened, and attach
or describe the screenshot. If anything is unverified, say so.
