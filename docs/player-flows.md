# The player's flows

Who may do what when in the player: starting, mounting, recovering, seeking, changing tracks and quality, the watchdogs, reconnecting,
renewing a lost session, the end of a film, leaving. This page says what each flow does, as events and orders. The state is
`native/bale-app/src/player_flow/`, its owner `native/bale-native/src/player/` (docs/rust-port.md, "The player's flows"). The page was written from the
C# player before the flows moved there on 2026-12-28, and the state is tested against it.
`docs/playback/` has the rules behind them (when a failure costs a claim, how a skip behaves, what the log may say).

## Words

| Word | Meaning |
|---|---|
| visit | One player in the window, from its page to its end. It can have several attempts (Retry, a renewal). |
| attempt | One play as the server knows it: one session, one plan at a time. |
| mount | One opened film, by a number that is never 0 and never used twice in the process. |
| replacement | The mount that follows another one in the same attempt. |
| pipeline | The right to stop, open or replace a mount, or to ask the server for another plan. One flow has it at a time. |
| place | Where the film is, in seconds of the film (source time). The player's own clock can start elsewhere: the plan's timeline maps the two. |
| kept estimate | What the buffering controller lowered the quality to. Every later request for a plan repeats it. |

## Who has the pipeline

| Flow | If another one has it |
|---|---|
| start, recovery, stuck seek's remount, progressive reconnect, stop | waits its turn, first come first served |
| restoring the quality; lowering it for a start that ran out of its budget | waits, and seeks made meanwhile are kept for it |
| seek | is refused (`busy`). During a track or quality change it is kept instead, and the change or the next stream takes it |
| track pick | is dropped: `player: track change busy` |
| report of an audio switch | is dropped: `player: audio report skipped; the player is busy` |
| play, pause | is refused: 409, `player is changing its playback pipeline` |
| lowering the quality | is given back to the controller: `player: buffering replan busy` |
| start budget | its end waits while a flow other than the mount's own opening has the pipeline |
| seek watchdog | its end waits while any flow has it |

A flow that waited looks again whether its attempt and mount are still there, and does nothing if not.

**The end of a visit** (Back, the window, the suspension) is told to the flow that runs: its server request and its mount are cancelled at once.
The stop itself waits for the flow to let go.

**The end of an attempt** cancels everything the attempt asked for. An answer that comes later changes nothing and says nothing in the log.

## Late answers

Every order has a number, and its answer carries it. The state keeps the numbers it still waits for; any other answer is dropped. That one rule
stands for these: news of a mount that was closed; a failure after one was already taken up for the mount (`failure queued`); a plan for an attempt that ended;
the settings, prewarm or fade of a start that was left. Only two late answers count: a film that closed (somebody may wait for it), and a start's session
that came after the visit ended (it is attached and stopped, see "Starting").

## The clock

The tick comes every 100 ms while the page is loaded and does, in this order:

1. The film's state, if the mount has opened and hasn't shown its first picture yet.
2. The controls. They say whether something of theirs outranks the quality pill.
3. The buffering quality: the pill's rank, the film's signals, the controller's timers.
4. The start budget.
5. The seek watchdog.
6. The subtitles' clock.
7. Not during a seek: once a second, the figures for the shelf if they are on the screen, then the place for the server's next report.

## Starting

Comes from: the page is loaded (unless the visit ended or the app was left meanwhile), Retry, a renewed session. A second start while one runs is ignored.

| Step | Limit | What it does |
|---|---|---|
| 1 | | The controls hear that they wait. The head start: three warm connections and the question what the server offers. The next episode brings its own, used once. |
| 2 | | Waits for the pipeline. |
| 3 | | Takes the display's and memory's lease, then the GC lease. Stops the attempt before, if there is one. |
| 4 | 3 s for the memory | Beside the rest: the page behind fades and gives back its memory. `player: room \| fade=…ms release=…ms` |
| 5 | | The error screen goes. No length, no place, no picture shown yet, `loading`. The display stays on. |
| 6 | | No viewer or no request: the error `Failed to start playback: No active playback viewer.` |
| 7 | | A new attempt. In this order: the subtitles begin a play, the controls hear the attempt's number, the buffering controller forgets the last. The subtitles' look is read beside this. |
| 8 | | The start is prepared (the viewer's journal, the brightness). `player: start \| prepare=…ms` always, also when it fails |
| 9 | | The place: the request's own, else the viewer's stored one minus the resume rewind (7 s from 30 s on; none for a renewal). The console's claims. The file. |
| 10 | | One `start` to the server. It is never sent again by itself. |
| 11 | | Not playable: the server's message as the error. Else `player: admitted \| capabilities=…ms (early=…) start=…ms`, the plan is taken, the controls hear of it. |
| 12 | | The session is attached, **before** anyone looks whether the visit ended: a session that the server made is always stopped. The watch over it starts. |
| 13 | | The buffering controller hears the plan and the estimate that the start sent. |
| 14 | | An original film is opened early, before the room is ready (`film_opening`). The resume window counts only if the place is a rewound resume. |
| 15 | 45 s | The mount. |

| What happens | At | Then |
|---|---|---|
| Back, the app is left | 1–11 | Nothing more is asked. No stop, because there is no session. The leases go back. |
| Back, the app is left | 12–15 | The start ends silently; the stop follows and has the place 0 until a picture was shown. |
| The server can't be reached, or no answer in time | 8–12 | `player: start …`, the error `Can't reach server — check your connection.` |
| Any other failure | 8–12 | The error `Failed to start playback: Please try again.` |
| The mount fails | 15 | `player: open …`, then recovery in the same turn. |

In every case the head start is called off at the end.

**The place 0.** Until the first picture of the visit, the session is attached at 0, so that a film left at its start loses nothing of its stored
place. A renewal attaches at its place.

**The watch.** It answers once: the server ended the session (→ "The server ends the session") or lost it (→ "A lost session"). If a loss isn't renewed, the watch goes on, without another loss.

## Mounting

Every flow that opens a film does it so, with a plan, the player's start and whether it opens paused.

| Step | Limit | What it does |
|---|---|---|
| 1 | | Waits for the room (start, step 4). |
| 2 | | `player: plan delivery=… reason=…` |
| 3 | 5 s | Waits for the last film's close. Past it: `player: previous mount still closing after 5000 ms; continuing (mount)` |
| 4 | | HDMI. HDR10 for a plan that needs it, unless the console maps the range. Else back to the normal mode. If the display refuses HDR10: recovery with "HDR output failed". |
| 5 | | The subtitles clear. The mount gets its number, its budget of 45 s and, if it has the same plan and start, the film that was opened early. Otherwise that one is closed. |
| 6 | | How it is to be played (route) and what is told of it. |
| 7 | | The length and delivery. The subtitle starts. `player: playable delivery=…` |
| 8 | | The reader opens, if it hasn't. HLS: the clock starts at its first segment. |
| 9 | | The closed captions open, then the picture. |
| 10 | | `opened` comes from the film: the subtitles hear the film's streams; then `player: opened`, the picks that play are saved, and the film plays or stays paused. |

What an open that fails does:

| Failure | Then |
|---|---|
| The mount or visit was cancelled | Nothing. |
| Another mount took over | Nothing. |
| The server refuses ranges, for the first time, and can reanchor | `player: progressive range refused; reanchoring`. A plan for the plan's own source start, 10 s. The film is replaced and starts at the player's 0. |
| The stream begins behind the film's end | The film ends there (see "The end"). |
| The engine refuses it | `player: engine could not open this stream`, then recovery as a failure of its own. |
| The audio or the picture inside an open engine | `player: opened …`, recovery. |
| Anything else | To the flow that mounts: `player: open …` and recovery in the same turn, or that flow's own error. |

A subtitle in the film that can't be drawn asks once for another plan (recovery with the subtitle's failure). After a recovery it is left out instead.

Closing a mount, always in this order: the version notice goes, the mount is no longer the attempt's, its waits are cancelled, its budget ends, its subtitles close, the film closes. Nothing waits for that close
but the next mount's step 3 and the visit's end.

## What the film says

| News | Then |
|---|---|
| plays, waits, pauses | The state for the controls. The first picture is there once the clock moved more than 0.05 s from where the film first played: from then on the visit "has played", and the controls hear once per visit that the film began. |
| plays again after a pause of a minute | A forward-only stream reconnects (`idle`): the server has let go of it. |
| broke | A forward-only stream whose connection broke reconnects (`transport`). Without a picture and with nothing behind the start: the end. Else recovery. |
| ended | A forward-only stream that isn't complete reconnects (`incomplete`). After a failed read: `player: media ended after a failed range read; treating it as a transport stall`, recovery. Else the end. |
| shows another film's picture | Recovery. |

A failure is taken up **once** per mount: the mount is marked, stops, and recovery waits for the pipeline.

## Recovery

Waits. If the mount it was asked for is gone by then, it does nothing. Each rung is tried in this order, and only the first that fits.

1. The visit ended: nothing. A file without a server: the error with what failed.
2. The start budget ran out and nothing else is known: that is the failure. If the buffering controller lowers the quality for it: `player: failed open left to the start budget's lowering`, nothing else.
3. `player: failed hr=0x…`. The place; after a stuck seek its target. The film pauses.
4. The media connection gave up: the same plan again, once in two minutes. `player: range stream gave up; remounting the same plan`
5. The console's downscale failed: the same plan without it, once per attempt. `player: console downscale declined; …`
6. rav1g failed on at most 1080 lines: the same plan on dav1d, once per attempt. `player: rav1g failed; remounting the same plan on dav1d`
7. The attempt has had another plan for a failure already: the error `Playback failed. Please try again.`
8. Another plan. The film closes, the subtitle's fetched file stays, HDMI goes back, `player: replan`, one request with the kept estimate, `player: replan outcome=… reason=…`.

The budget's, the watchdog's and the connection's failures say nothing about what the console can do: they skip 5 and 6 and withdraw no claim.
A remount in 4 to 6 that fails is a new recovery with the first failure, so the server still hears the real one.

After the answer to 8:

| Answer | Then |
|---|---|
| Not playable | The error `Playback failed. Please try again.` Only a start shows the server's message. |
| Another session | The old one is stopped, the new one attached. |
| Playable | The plan is taken, the controller hears it with the kept estimate, and it is mounted at the place. |
| The same thing that just failed | The error. That is: HDR10 again after the display refused it, Dolby Vision's base layer again, the console's tone mapping again. |
| The server ended the session; it lost it | As those flows say. |
| Any other failure, no answer | `player: replan …`, the error, unless the controller lowers the quality for a held budget. |

**The error screen.** Waits until the room is ready, says the text, stops the attempt, lets the display sleep, waits in steps of 50 ms while the controls still show that they wait, and is drawn. Narrator reads the text and "Retry". **Retry**: the budget of one renewal in two minutes starts
anew, the film starts playing, and if a picture was shown, at the place it stopped, without the resume rewind.

## Seeking

**The queue.** Every seek of the controls and the system's buttons goes through it. It is open while the attempt is attached and either the film has shown a picture, the queue runs, or a track or quality change is on its way.
The newest target wins; a target that comes while a seek runs follows it. Relative skips count from the target that waits, not from the picture.
Any answer but "completed" ends the queue: `player: skip not completed outcome=…`, and the skip's number goes from the screen.

**One seek**, once it has the pipeline:

| Case | Then |
|---|---|
| No attached attempt, or a mount that isn't open or has failed | `Unavailable` |
| Not a place in the film | `InvalidPosition` |
| A complete stream, an original | The player's own seek, watched by the watchdog. Waits until it landed, 10 s, else `TimedOut`. A target within a millionth of a second needs none. |
| Forward HLS whose window holds the target | The same plan is mounted at the target. |
| Everything else | A `seek_reanchor`, 10 s. The server must offer it, else `Unavailable`. The answer must be the same route; else `player: seek reanchor rejected`, `Failed`, and the film plays on. The replacement has 15 s to open. |

A seek keeps the film paused or playing, or pauses it (the scrubber's). The place is told to the server **beside** the seek, and nothing waits for it. A seek takes back the end that a skip set.

**A seek during a track or quality change.** It isn't refused but kept. The change starts from: the kept target, else a seek that hasn't landed, else the clock. The replacement takes the kept seek if its plan
starts within a second of it or can seek there. Otherwise it starts where it was asked to, and the queue goes on once the change is over.

**The place** is: the end, if a skip ended the film; else the clock, once the mount opened, has shown a picture (or never seeks at its open) and no read has failed; else the last known one.

**The seek watchdog.** One seek at a time, 15 s, held while offline, not counted out while a flow has the pipeline. The first stuck seek of an attempt mounts the same plan at its target
(`player: seek did not land; remounting …`), waiting for the pipeline; the second one is a failure (`player: seek did not land after the remount; …`) whose recovery starts at the target.

## The start budget

45 s per mount, from its number to its first picture. Held while offline and while the open film is paused.
First of all, a stream that opened with nothing in it ends the film. When it runs out: `player: start budget ran out route=… opened=… mounting=…`; an open still on its way is cancelled; then the buffering controller is asked for a lower quality
(`player: start budget: lowering instead of failure recovery`), else it is a failure. The lowering waits for the pipeline and **holds** the failure: if no lower plan is adopted and no picture came,
`player: start budget lowering not adopted; failure recovery`.

## Tracks

A pick needs the pipeline and an open film. The pick is written down first; a track that plays already is only saved.

1. **Audio of an original**: the film switches by itself. `player: audio switched locally audio=…`, the server is told afterwards. A switch into Dolby needs a new mount at the same place, from the same plan
   (`player: audio switch into Dolby reopens at position …`). If the film can't (`player: local audio switch unavailable; replanning`), 2.
2. **The server**, 15 s, with the place and the kept estimate. `player: track change outcome=… audio=… subtitle=…`. Not playable, or another session: `player: track change refused; playback continues unchanged`.
3. **A subtitle that the open film can take**: the plan is taken, the subtitle changes, nothing is mounted. `player: subtitle switched in place`
4. **Anything else**: the film pauses, its subtitles and mount close, the plan is taken, and it is mounted where the change was asked or at a seek kept meanwhile.

A pick whose plan isn't adopted is forgotten. One that plays is saved when its film opens, at once if it plays already. The save outlives the player, and the title's page hears of it first.

**The report of a local switch** starts once the pick is over: when the film has played three seconds on, or is paused for three. After 20 s without that it gives up. It then needs the pipeline, and has 5 s. If the answer changes the stream after all
(`player: audio report answer changes …`), that is mounted; else the plan is taken and nothing else happens. A refusal or no answer leaves the switch as it is.

**Closed captions** are the console's own: no request, except that a subtitle of the server's goes Off first, which isn't remembered.

## Quality

The buffering controller (`buffering.rs`) decides: lower, keep, restore. The flow sends one request, 15 s, and the same once more if no response came (`player: buffering replan got no response; resending`).

| Answer | Then |
|---|---|
| None, or an error | The controller hears that it failed. The film goes on. A held start budget becomes a failure. |
| Not playable, another session | `player: buffering replan refused; playback continues unchanged`, the same. |
| Playable | The film pauses, subtitles and mount close, the plan is taken as the controller's own, and mounted as after a track change. |
| Playable, but the mount fails | Recovery in the same turn. |

A plan that ends, ends with a summary (`player: plan summary …`), sent beside everything, 5 s, once.

## Progressive reconnect

For a stream that only goes forward. Three times; two quiet minutes give them back. Not before the first picture, and only if the server can reanchor: else recovery. Waits for the pipeline.
`player: progressive reconnect reason=… count=…`. The same as a seek to the place it is at, playing. If that fails, recovery, for the mount that is there then.

## A lost session

A progress report or a request for a plan learned it. Once in two minutes; within them `player: session lost again right after a renewal source=…; not renewing` and the ordinary failure follows. It runs in the next turn and waits while a start still runs:
`player: session lost source=…; renewing at … paused=…`. The lost session is taken from the journal, not stopped. Then a start with the same file and the tracks that play, at the place and paused as now. Without a picture yet, it is the same start as before.

## The server ends the session

`player: server ended the session reason=…; leaving`. Its notice as a toast. The visit ends as with Back. Nothing is renewed, asked or started.

## The end

- **The film ends**: the buffering controller hears it; the controls play the next episode or show its card. Without controls, or if they don't want it, the visit ends.
- **A skip to the end**: no seek. The place is the end, waiting seeks go, the film pauses, the server hears the place, paused. The controls go on from there.
- **Nothing behind the start** (an empty tail): the mount counts as failed so that nothing else takes it up, `player: HLS mount opened past the media's end …`, and the film ends in the next turn.
- **The next episode**: its title is taken from the controls first. If the app was left, nothing. Else the visit ends as with Back but without the page behind, and the next player starts with the head start that the card already asked for. If the window has another player by then, nothing. A failure goes back to the page behind.
- **Giving up** the next episode: back to the page behind.

## Leaving

**Back** is the controls' first. They close what is open. Otherwise the visit ends: what was played is told to the title's page, the visit's end, and the page behind comes back, even if something failed.

**The visit's end**, once, however it comes (Back, the window, the page is unloaded, the app is left):

1. At once: the visit no longer counts as active; the error screen and the controls go; the connection check hears that no media plays; the head start is called off; the attempt is cancelled; the film pauses; the place is read; the clock stops; the subtitles go.
2. It waits for the pipeline.
3. The attempt stops: the plan's summary, the mount closes, HDMI goes back, `player: stop`, the server's stop with the place, paused, 4 s. Whatever fails, the title's page then hears of the change, the play is forgotten, an early film closes, and freed memory is given back.
4. The subtitles close, HDMI goes back (once more), the display may sleep, the GC lease ends, the film's close (5 s), the display's and memory's lease ends, idle memory goes.

**The app is left** (suspended, or in the background): `player: suspending`, what was played is told, the same end. Windows waits for it. **On return**, once the end is done, the player closes (`player: closed after the app was left`), unless it is leaving already or the app is in the background again.

## Going on with a plan

Seven places do it, and differ. Nobody knows which differences are meant, so each is kept, and each cell is a test (`player_flow/tests/adoption.rs`).

| Place | New attempt id | Tracks of the plan | Claims, failed routes | Quality controller | Takes a kept seek | Subtitles |
|---|---|---|---|---|---|---|
| start | yes | asked for | asked for | the start's estimate | no | new |
| recovery | yes | no | yes | kept estimate, of before the request | no | closed, the fetched file stays |
| seek's reanchor | **no** | no | no | kept estimate, of after the answer | no | the drawn layer stays |
| refused range | **no** | no | no | kept estimate, of after the answer | no | as a seek; the film starts at 0 |
| tracks, new mount | yes | yes | no | kept estimate, of before the request | yes | closed |
| subtitle in place, audio report | yes | yes | no | **not told** | no | changed; untouched |
| quality | yes | quality only | no | its own plan and estimate | yes | closed |

The first three columns are the session's (`bale-core`'s `attempt.rs`, `Keeps`).

## Odd, and kept

Each has a test whose name ends in `as_it_was`, so that correcting one is a small change.

- The differences of the table above.
- The film ends or Back is pressed while the next episode is being read: the card goes, and the next episode starts all the same.
- "The film began" is told once per visit, so after Retry or a renewal the start screen doesn't come back.
- A seek counts as landed almost at once, so the watchdog hardly ever has something to watch.
- The refused range asks for the plan's own source start, not for the place.
- A plan taken in place is no new plan for the quality controller.
- After HDR10 was refused inside a track change, the change goes on as if its mount had succeeded.

## What changed since the inventory

- A seek, play or pause no longer holds the pipeline while the server takes the place (inventory 4.12a). The report is sent beside it, and of several that wait only the newest is sent.
- The end of a film while the next episode is still being read (4.12b) is decided by the controls now (`player_face`).
- The names in 4.12e are gone with Windows' MediaPlayer.

## Where the .NET tests went

They pinned the C# text, because the page ran on the console only. In Rust the same is a test that runs, and the .NET tests are gone or keep
only what the C# page still does (`PlayerHostTests`, the debug commands, the claims' samples). What they asked of the rules is recorded in
`native/bale-core/tests/fixtures/film-rule-questions.txt`. "Flow" is `native/bale-app/src/player_flow/tests/`, "owner" is `native/bale-native/src/player/`.

| Test | Case | Goes to |
|---|---|---|
| PlaybackReplanSeek | TheReplacementStartsAtASeekItCanReach | bale-core `playback_seek` (rule) |
| | the other seven behaviours, TheQualityAndTrackChangesKeepSeeksAroundTheirReplan | flow `seeking`, `tracks`, `quality` |
| PlaybackHlsStartOver | all six | flow `seeking`; the request bodies are bale-core `player_session` already |
| PlaybackProgressive | SkipsReanchorAndMountAtEachNewOriginReportingSourceTime, EverySeekReanchors…, PlayingAgainAfterAMinutePausedReopens | flow `seeking`, `reconnecting` |
| | the claim and request cases | stay where the claims are |
| PlaybackSeek | RapidPresses…, NativeAndSoftwareVideo…, GrowingHls…, PublishedSeekBounds…, SeekReanchorRetains…, RealInputAndDebugInput… | flow `seeking` |
| PlaybackSkipToEnd | both | flow `ending` |
| DebugPlaybackControl | the seven behaviours, EndpointIsDebugOnly… | flow `playback_control`; the endpoint stays with the debug server |
| DebugPlaybackSeek | MapsSourceSeconds…, RejectsOutOfTimeline…, DebugSeekDelegates… | flow `seeking` |
| PlayerStartBudgetWiring | EveryMountGetsABudgetAndTheTickSpendsIt, TheControllerIsAskedFirst…, TheLoweringWaits… | flow `start_budget` |
| | EveryTransportOpenCanBeAbandoned…, AnOpenTheEngineRefuses… | flow `mounting`; the film's side is bale-core `film_order` |
| | the debug switches | stay, or move with the switch |
| PlayerSeekWatchdogWiring | OnlyALocalSeek…, TheCheckReadsOnly…, TheRemountKeeps… | flow `seek_watchdog` |
| PlayerEmptyTailWiring | the one | flow `ending` |
| PlaybackTransportStall | MediaEndedAfterAFailedRangeRead…, TheRecoveryRemountsOnce…, ThePositionStays…, OneSameRouteRemount… | flow `recovering` |
| PlayerTakenPlans | all eight | flow `adoption` |
| PlayerAwayWiring | AReturnToTheApp…, WhatWasPlayedIsNoted…, NoNextEpisode… | flow `leaving`, `ending` |
| PlayerFaceWiring | ATickGoesToTheFaceFirst | flow `tick` |
| | AnAttemptIsTold…, EveryPlanIsTold | flow `starting`, `adoption` |
| | EverySeek…, ASkipToTheEnd… | flow `seeking`, `ending` |
| | TheFilmsEnd…, TheNextEpisode…, BackAlwaysLeaves…, ThePicksOfTheShelf… | flow `ending`, `leaving`, `tracks` |
| | ALayerThatDoesntOpen…, TheFaceIsDrawnOver…, AKeyOfTheElement… | the host's side of C#: stays pinned there |
| PlayerClosedCaptionsWiring | EveryMountOpensItsCaptions…, ChannelsAreLookedFor…, PickingCc… | flow `mounting`, `tick`, `tracks` |
| | TheDebugReadoutAndPickAreWired | owner |
| PlayerSubtitlesWiring | all five | flow `mounting`, `tracks`, `seeking`, `leaving` |
| PlayerTrackPreferenceWiring | APickWaits…, APlanThatOpensSaves… | flow `tracks` |
| | WhatOnePlayerAfterAnotherSavedAddsUp | stays until the window has it |
| PlaybackHeadStart | ThePlayerAsksBeforeItsFade…, AFilmLeftBeforeItsFirstPicture…, BackReachesAPlayerThatStillFadesIn | flow `starting`, `leaving` |
| PlaybackStartWindow | AMountOpensAtItsStartAndNobodySeeksThereAgain | flow `mounting` |
| PlaybackMemoryRelease, PlaybackGcLatency | the wiring case of each | flow `starting`, `leaving` (the order of the leases) |
| HlsThroughFfmpeg | ThePlayerOpensTheReader… | flow `mounting`, `seeking` |
| FfmpegUiThread | TheNextOpenAndTheIdleTrimWait… | flow `mounting`, `leaving` |
| | UiThreadPlayerCode… | falls away: the owner can only reach the film through its worker |
| HostedPageWiring | ThePlayersEndCountsAfterItsLastReport, TheNextEpisodeStaysInItsLibrary | flow `leaving`, `ending` |
| PlaybackEntryWiring | WhatThePlayerPlayedIsTold | flow `leaving` |
| DisplayHdrOutput | PlayerAppliesBeforeOpening…, ThePlayerAndDisplayMatching… | flow `mounting`, `recovering`; the claims stay |
| Rav1gPlayer, Rav1gRelease | the remount and route cases | flow `recovering`; the claims stay |
| SoftwareFallback, SdrBrightness, LogRedaction, SubtitleTextStyleWiring | the one that reads the player | flow or owner, with what it reads |
| DebugAv1ClaimSwitch, DebugDisplayMatch, DebugFfmpegColorInfo, -Decoder, -InputTuning, -LogFilter, -Playback, -ToneMap, DebugFrameLog, DebugHdrPlayback, DebugNavigation, DebugPacketSourceSwitch, DebugPlayUrl, DebugPlaybackDelivery, DebugSoftwareFallback, DebugStatsRowFilter, Dav1dGpuGrain, EngineOutput, NativeFrameDelivery | the case that reads the player | owner: each reads which switch an attempt takes, and when |
