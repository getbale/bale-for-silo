# Audio track switch on a direct play: decisions and dead ends

Record of how a mid-play audio pick on a direct play of the original (`original_http`, FFmpeg wrapper + Media
Foundation engine) became seamless (2026-12-08), so the failed routes aren't tried again. The current behaviour is
summarised in `docs/player-plan.md` ("Local audio switch, in place"); the wrapper side lives in the fork's
`bale/design-seamless-audio-switch.md`.

## What ships (wrapper 2.1.0-bale.100, Bale 73dd03e7)

- The open sets `bale_audio_ordinal` (the planned track, so no switch is needed right after open) and
  `bale_audio_switch_in_place=1`.
- The wrapper keeps about 15 s of every unused audio track demuxed (shadow buffers; a few MB each, sized against the
  3328 MiB app memory limit).
- A pick calls `bale_audio_switch_feed(source, containerAudioOrdinal)`:
  - `0`: the new track has the playing track's decoded format (subtype, sample rate, channels, bits). The wrapper
    feeds it into the stream MF already plays. MF sees no switch: seamless.
  - `1`: the formats differ. Bale does a normal MF switch on the plain upstream path (about 1 s).
  - `-1`: error; Bale falls back the same way.
- Debug A/B: `ffmpeg-tune switchinplace=off` gives the plain upstream switch.
- After either kind of local switch, Bale sends the server a `track_change` replan for the new track
  (`ReportLocalAudioAsync`, as silo-apple's `selectAudio` does), so the session shows the track and codec that play.
  It is sent once playback has moved three seconds past the switch (up to 20 s), outside the pick's lifecycle gate.
  The answer is adopted only when it keeps the same stream and subtitle (`audio_report_change` in `player_session/adoption.rs`). Anything
  else (refusal, error, 5 s timeout, other stream) is logged, and the local switch stays as it is. Playback is never
  paused or remounted for it.

Verified on the console with E-AC-3, AC-3, DTS 5.1, DTS 7.1, TrueHD and FLAC tracks, both feed and fallback.

### Release defaults since 2026-12-09 (owner, after a listening check)

On direct plays of the original the open also sets `bale_dolby_uniform_type=2` (3 since 2026-12-21, below; every Dolby track
declared as E-AC-3 at the file's largest Dolby channel count) and `bale_pcm_uniform_type=1` (decoded audio as float 48 kHz 7.1), so
Dolby <-> Dolby and decoded <-> decoded picks are feed switches; only Dolby <-> decoded still does the MF switch. Every
FFmpeg open sets `bale_truehd_decoder=1` (TrueHD decoded by bale_gpu's bale_truehd, wrapper bale.108) and, since 2026-12-29,
`bale_swr=1` (decoded audio converted to the output's format by bale_gpu instead of FFmpeg's swresample, wrapper bale.111; what it can't take
falls back to swresample). Set by `film_opening/sound.rs`; debug A/B: `ffmpeg-tune dolbytype=off|1`, `pcmtype=off`, `truehd=off`, `swr=off`.

Owner's console audio output at the listening check: HDMI audio "Stereo uncompressed", headset "Dolby Atmos for
Headphones", passthrough allowed. That matches the measured 2 ch float mix format: the console downmixes everything.
Listening check: TrueHD lip sync fine, Dolby switches seamless, TrueHD <-> FLAC fine with one short pause (the
TrueHD shadow buffer was empty, `buffered packets=0`). Wrapper bale.109 (Bale f5bde7da) reads on until the new track
has a packet past the old track's last sample (log `reads=`; FLAC -> TrueHD logged `reads=205`/`512`, 13-14 ms):
the owner then heard no pause; the new track starts about 1 s after the pick, which is the old track's audio already
queued in Media Foundation playing out (expected, accepted).

### Files without an E-AC-3 track keep AC-3 (2026-12-21)

Media Foundation reports canplay about 1,077 ms after the open for any track declared E-AC-3 and 65 ms for AC-3,
AAC or decoded audio: for E-AC-3 its audio renderer first tries a spatial-object format, even when the console has no
spatial format active. The open therefore sets `bale_dolby_uniform_type=3` (wrapper bale.141): the largest Dolby
channel count as with 2, but AC-3 for every Dolby track when the file has no E-AC-3 one. Files with an E-AC-3 track
still waited with the system decoder.

Tried and dropped: an optional pass-through audio effect that refuses the spatial-object type (InsertAudioEffect). It
cut the wait to 65 ms for E-AC-3 too, but any inserted effect, the debug tap included, made network films stall
0.1-1.2 s in the first seconds (main: 0-27 ms). A larger prefetch, a MediaStreamSource BufferTime and splitting the
decoder's 192 ms blocks did not help.

### Dolby is decoded by FFmpeg unless the output does more (2026-12-22)

Media Foundation's E-AC-3 renderer tries a spatial-object output type first, adding about a second to the open.
`bale_gpu_dolby_output` asks the default render endpoint what it can do with Dolby, and
`film_opening/sound.rs` sets `bale_system_decoder_dolby` from the answer:

| Output | Value | Who decodes Dolby |
|---|---|---|
| Plain mix (no spatial format, no bitstream) | 0 | FFmpeg, Atmos (E-AC-3 JOC) included |
| A spatial format is active or the default (Atmos, DTS:X, Windows Sonic) | 2 | Windows in files with an Atmos track, FFmpeg in other files |
| Accepts AC-3 or E-AC-3 as an IEC 61937 bitstream | 1 | Windows |
| Unknown (no answer yet, or a failed question) | 1 | Windows |

On a plain mix the objects would only be mixed down, and an Atmos track's own channels already carry that whole
mix. With value 2 the decision applies to the whole file, so switches between Atmos and plain Dolby tracks
still feed the playing stream. The question is asked in the background at launch, when the default output changes,
when the app returns to the foreground and at each open. An open uses the last answer.

`bale_dolby_level_match=1` matches the Windows decoder's loudness when FFmpeg decodes Dolby.
For frames with a `compr` word, `target_level=-20` and `heavy_compr=1` matched Windows within 0.2 dB
across three films. For frames without it, `target_level=-31` matched within 0.1 dB at dialnorm values of
-31, -27, -20 and -12. Windows decides at each frame, in both directions (a stream spliced from both kinds), so the
wrapper sets the options per packet (bale.144): a film whose first second had no `compr` word played 11 dB too
quiet with one choice per stream. Without matching, films would play 7–11 dB quieter.

### Picks into Dolby reopen at the position (2026-12-10)

An unfed pick into AC-3/E-AC-3 on the system Dolby decoder reopens instead of switching streams in
Media Foundation. The wrapper's `AudioStreamInfo.DecoderEngine` says whether the picked track goes to that decoder;
a Dolby track FFmpeg decodes switches like any decoded track. The reopen
avoids a loop: the system Dolby decoder's output-format change made Media Foundation pause and restart the source at the
same position endlessly (stuck buffering; 40 restarts in 12 s on the console; with `ffmpeg-tune dolbysys=off` the same
switch was clean). The player instead remounts the same plan locally (no server replan) at the current position, opening
on the picked track, paused or playing as before, which keeps Dolby passthrough (Atmos). The pick is saved and reported
to the server as for a local switch. Dolby -> Dolby picks the feed refuses reopen too (untested which is safe); switches
out of Dolby keep the MF switch. Decision: `select_sound` (`native/bale-native/src/film/sound.rs`); logs `player: audio switch into Dolby
reopens at position from=N to=N` and `player: audio reopen opened ms=N`; `bale-debug.sh audio-track` answers
`reopened`. A Rust E-AC-3 decoder in bale_gpu would make these picks feed switches later.

## Routes that failed

| Try | What it did | What happened | Why |
|---|---|---|---|
| Switch right after open | Open on FFmpeg's best stream, switch to the planned track at once | Endless MF `Starting` at ~11 ms, start budget ran out, remux fallback | Engine path has no MediaPlaybackSession, so the wrapper's seek guards never apply; each Starting is a full demux seek and flush. Fixed by choosing the track at open (`bale_audio_ordinal`). |
| bale.95 `bale_seek_actual_start` (`ffmpeg-tune seekstart=on`) | A normal seek reports the streams' real start to SetActualStartPosition | Same Starting loop | Changing the reported start didn't stop MF re-seeking. Removed (f3ee2831). |
| bale.96 deferred seek | Wrapper guessed from the position that a Starting belonged to a switch and deferred it | The seek ran anyway, the shadow buffer emptied, endless deferred Startings | Guessing MF's intent from positions is unreliable. |
| bale.97 `bale_audio_switch_next` | Bale announced the switch, wrapper answered MF's Startings from its buffers | Starting loop; long freeze that eventually recovered | Any in-place answer to MF's restart re-triggers it. Kept only as fork experiment value 2; not used. |
| bale.98 diagnostics | Logged per-sample delivery, app seeks and engine events | The source delivered new samples within ms; no app seek, no engine SEEKING | The 1.3–2 s pause is MF's own pipeline restart on ApplyStreamSelections. No source-side change can remove it: the only fix is to not make MF switch. |
| bale.99 feed (first version) | Feed into the playing stream | Seamless for the same format; a declined feed went through the bale.97 path and froze | A declined feed must use the plain upstream switch (bale.100). |

## Rules learned

- **Don't make MF switch streams if you want no pause.** The pause is inside MF, not in the wrapper or the network.
- **Pass the container audio ordinal**, not Bale's list index: the wrapper lists the opened stream first in
  `AudioStreams`, so the ordinal is the rank of the track's `StreamIndex` among the audio streams. (A list index made
  the first console test pick the wrong track while the UI showed the new one.)
- **Never call a locking wrapper function on the UI thread.** The feed takes the source mutex; Bale runs it via
  `Task.Run` and re-checks that the mount, the source and the attempt are still current before applying the result.
- **A declined feed uses the upstream path**, never an experimental one.
- **Choose the track at open**, so no switch runs while MF starts.
- A pick while a feed is in flight is refused, not queued (accepted trade-off).

## Known issue: rare restart loop on a declined switch (2026-12-08)

Once in about ten declined switches (wrapper bale.101, the first switch after open, E-AC-3 5.1 → 7.1), MF asked for a
restart at the same position every ~100 ms for over a minute; the wrapper answered each with the same normal seek.
Repeating the exact case on bale.101 and bale.102 did not reproduce it. The fork's reading: upstream reports the
requested position as the actual start while the first video sample is earlier (621.579 s for 621.630 s), and
upstream's guard against repeated identical seeks needs a MediaPlaybackSession, which the engine path doesn't have.
**Reproduces often since 2026-12-08 (evening):** an MKV with AC-3 5.1 and E-AC-3 5.1 tracks, switching AC-3 → E-AC-3
(declined, formats differ) looped in 4 of 7 tries across builds, with and without the audio report (the opposite direction
never looped). A seek does not end it; only leaving the player does. Logs kept outside the repo; ask the Bale thread.
**Wrapper bale.106 start repeat guard (`ffmpeg-tune repeatguard=on`) does not end it (2026-12-08):** in 7 AC-3 → E-AC-3
rounds, 3 kept restarting until the next switch (about 12 s) despite about 200 strict starts each, and 2 recovered on their
own after 3-4 s. After a strict start, MF's next Starting comes about 27 ms later, so the guard's repeat count returns to 2;
the count also carries over to the next switch. Sent to the fork.
**Diagnostics with wrapper bale.107 (2026-12-08):** looped on the first AC-3 → E-AC-3 try. The Media Engine raised no
event at all during the loop (the close report's "Recent events" list goes from the switch's formatchange straight to the
pause on exit), so the restarts come from inside the MF pipeline, not from an engine seek. Each restart (~every 67 ms, 214
in 20 s, always the same position) followed about 48 video samples (to ~0.9 s past it) and 63 audio samples (~1 s past it).
Planned fix if it recurs: after a few identical Startings in a row, answer without seeking again. Send the fork the
log (from the `after_switch=1` seek line).

## Decoded formats (decide feed vs fallback)

The feed compares the decoded format, so tracks of different codecs can feed each other when they decode alike, and
tracks of one codec can decline:

| Source track | Decoded as |
|---|---|
| DTS 5.1 | Float 32 |
| DTS 7.1 | PCM 16 |
| TrueHD | PCM 32 |
| FLAC stereo | PCM 32 |
| AC-3, E-AC-3 | compressed, decoded by the system |

Seen on the console: DTS 5.1 ↔ DTS 5.1 feeds; DTS 7.1 ↔ TrueHD declines; E-AC-3 ↔ AC-3 declines (different subtype).

## Background research (summary, 2026-12-08)

The MF/MSS contract, read for the fork:

- `SwitchStreamsRequested` is informational; no flush, seek or deferral is required.
- MF turns the selection change into a restart (a `Starting` with a position is a seek), which flushes downstream video
  whatever the source does. That matches the bale.98 measurement.
- `SetActualStartPosition` must be ≤ every selected stream's first sample timestamp. The fork reported the requested
  position on normal seeks and skipped the call on the first Starting at 0, which fits the open-time loop.

How other players switch audio:

- mpv: refresh seek about 1 s back; drops already-played packets; video not flushed.
- VLC: starts a decoder for the new stream and uses the next demuxed packet; no seek, no video flush.
- ExoPlayer: demuxes all tracks into queues; the new track seeks inside its own queue; only the changed renderer
  resets.
- Kodi: reopens the stream and seeks everything (video flushed).

Bale's feed is closest to ExoPlayer's: the unused tracks stay demuxed, and only the audio decoder changes.

## bale_gpu TrueHD decoder on the console (2026-12-09, 0.2.9016.0, wrapper bale.108)

Debug switch `ffmpeg-tune truehd=on` (since 2026-12-09 the release default; `truehd=off` = FFmpeg's decoder) sets the wrapper key `bale_truehd_decoder=1`; the wrapper logs
`Bale audio: TrueHD stream N decoded by bale_gpu (max 8 ch)`. Tested with `pcmtype=on` on two 1080p MKVs
with a TrueHD Atmos 7.1 track (one also has DTS 7.1 and FLAC stereo):

- Start, seeks forward and back, AC-3 -> TrueHD and TrueHD -> AC-3 (Media Foundation switches): no stalls,
  first audio sample after each switch at the video position.
- With pcmtype=on, TrueHD <-> DTS and TrueHD -> FLAC are feed switches (no Media Foundation switch), no stalls.
- Whole-process CPU while playing the TrueHD track (one 10 s `threads` reading each): bale_gpu 0.145 cores,
  FFmpeg's decoder 0.189 cores.
- Not checked: lip sync by ear (needs the owner), TrueHD variants other than Atmos 7.1 48 kHz.
