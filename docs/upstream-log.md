# Upstream log

Bale copies the official Silo TV apps and talks to silo-server, so upstream changes can change
what Bale has to do. This log records each review of the official repositories: what changed and
whether Bale needs to act. Bale's deliberate deviations (AGENTS.md) are noted, not acted on.

Files ending in `.cs` or `.xaml` in entries before 2026-12-28 were the C# app's; `docs/rust-port.md` says which module does their work now.

A review runs every morning with `scripts/upstream-check.sh` (`status`, then `log <repo>` and
`advance <repo>` once its entry is written). Commits that only touch other platforms' build
setup, CI, translations or store metadata get no line unless they change behaviour.

Impact tags: **act** (Bale should change; also listed under Open items), **later** (affects a
part Bale hasn't built yet; check when building it), **deviation** (Bale differs on purpose),
**none** is left out.

## Last reviewed

| Repo | Commit | Reviewed |
|---|---|---|
| silo-android | `ab23e75404b2` | 2027-01-02 |
| silo-apple | `44089dd782ab` | 2027-01-02 |
| silo-server | `406e16327f9d` | 2027-01-02 |
| silo-roku | `c3f5f008bfda` | 2027-01-01 |

The first review (2026-11-10) started from the commit each local clone was made at.

## Open items

Deferred for now: playback comes first (2026-11-10). Grouped by area, newest review first. Strike an item when it ships or is decided against.

- ~~**API contract:** bump `SILO_REF`~~ Done 2026-11-16: pinned to server `92ee051878c2`, additive only;
  also generates `GET /api/v2/capabilities/ratings` and `DELETE /api/v2/requests/{id}`.
- ~~**API contract:** bump to server `217ff25abc5b`~~ Done 2026-11-18, additive: `Section.collections`
  (`SectionCollectionCard` with backdrop), `HomeCapabilities.collection_rows`. The notification
  reason fields the server dropped (`03489137`) were never generated (their paths aren't included).
- ~~**Edition / Version Auto:**~~ Done 2026-11-16 (Rust `formatting::select_version`): one edition
  per key, history names only the edition (`last_edition_key`, then `last_file_id`), an Edition
  pick keeps Version on Auto, server order (resolution, HDR, size), display matching inside the
  edition. Not yet on the console. Version icon (Material VideoLibrary) not checked.
- ~~**Edition / Version Auto, opening edition (server `94a3690f1`, Android `ecd342310`):**~~ Done 2026-12-21:
  the server's order decides the edition and the file; display matching stays inside the edition.
- **Series page:** ~~Specials first as season zero~~ (done 2026-11-16: season tabs and the
  continuous episode row; a series still opens on a numbered season). ~~The last special continues
  into S1E1~~ (with Up Next, 2026-11-16) (Android `69e39ad45`, Apple `c466777f`, Roku
  `a41d106`). ~~The Show tab gives way to More › Show Series Info~~ (done 2026-11-16, verified on
  0.1.566 with Specials first and Left from S1E1 into Specials; the rail keeps its scroll instead of
  recentring on the suggested episode; Android `3632eda4e`, `064b8d0b7`, `c1371178b`).
- **Card overlays:** ~~watch status top-right with episodes left~~ (emerald check / episodes-left pill
  on posters, emerald check on episode stills), ~~keyline progress capsule~~ (Android `f65fe6917`),
  done 2026-11-16, not yet on the console. Still open: the web badge layout (edge rails, three
  corners, seven presets, style layer, uploaded images; Android `2d3620d50`) and one overlay scale
  (`cc4fd6662`).
- ~~**Card focus style:**~~ done 2026-11-16: 2 dp white outline at 70% and a dark drop shadow, no
  glow, the same outline on the current episode (Android `51d4f9013`).
- ~~**Library sort options:**~~ done 2026-11-17, not yet on the console: the web's list (up to 17,
  by library type), Rotten Tomatoes gated by the ratings capability, scrolling Sort panel (Android
  `a60dac2d0`, Apple `55da563c`). `CatalogSort.cs` ports the shared `CatalogSort.kt`;
  `RatingSourcesFeed` probes `GET /api/v2/capabilities/ratings` per profile; a remembered known
  sort stays in use and listed, only an unknown one falls back to Date Added. Not copied: Android
  re-keying rows when the RT answer lands while the panel is open (Bale rebuilds rows on open) and
  Apple's mixed-library Type-filter narrowing (Bale browses mixed libraries per tab side, as Android).
- **Profiles:** ~~hide Add at `max_profiles` (server `451cba6c`); names wrap to two lines on Who's
  watching (Android `34cef244f`, Apple `d0e87752`)~~ done 2026-11-16, not yet on the console. Still
  open: the primary profile can't have a library limit any more (server `df9f5501`; no TV client
  change yet, so Bale waits); `requests_allowed` toggle once the official TV editor has one
  (server `91611b42`).
- ~~**Profile menu:**~~ Done 2026-11-16, verified on 0.1.566 (Add Profile row not seen: three profiles): Watchlist and Favorites dropped
  (they live under For You); History, Requests, divider, Settings, profile row, Switch Server, red
  Sign Out; header server first, no header divider. The profile row is Switch Profile / Add
  Profile / none by profile count and `max_profiles`. Bale's Add Profile opens the picker's
  new-profile form (primary PIN first) through the picker, so cancelling leaves the viewer on the
  picker rather than back on the screen the menu was on. Switch Server stays until Change Account
  (several accounts) is built. Watch Party: Bale has none. (Android `136de70ad`, `8b9b3f017`,
  `84ea05a6b`; Apple `ddebb9fa`, `3abeaf4f`.)
- ~~**Remember-profile offer:**~~ done 2026-11-16: the explanation, then Ask Every Time and
  Remember with focus on Remember; Back answers Ask Every Time (Android `6b832ca73`).
- ~~**More Like This chain:**~~ done 2026-11-16, verified on 0.1.566 (two picks, one Back to the start): the first pick pushes,
  later picks replace, picking the start title goes back, a repeat pick of the title on screen
  opens nothing (Android `238134a1b`, Apple `fd40ce61`).
- ~~**Temporary password:**~~ done 2026-11-16: Who's watching (and any screen using
  `ProfileRepository.ErrorMessage`) says where to change it on 403 `password_change_required`
  (Android `65664d7ce`, Apple `04807485`). Not checked: focus on Sign out.
- **Several accounts per server / Change Account:** large; plan as its own task (Android
  `623bb3513`, Apple `54cf0f34`). Includes Change Account at launch when two or more accounts
  are saved (Android `ce24a6b5c`, Apple `8d9b2395`, Roku `4a22785`).
- **Back from Switch Profile** returns to the previous profile and page without its PIN (Apple
  `7bb8fe3d`); hold until Android `6091fb9e6` merges, then untick the parity-backlog line.
- ~~**Remove failed requests:**~~ done 2026-11-18, not yet on the console (Android `4600d910c`:
  `TvRequestsPage.kt`, `RequestsViewModels.kt`, `RequestsRepository.kt`, `RequestModels.kt`,
  `RequestMutations.kt`; Apple `df891d2e` agrees). Long-press / Menu on a failed request that
  delivered nothing offers Close + Remove request when the server reports
  `remove_failed_supported`; then "Remove this request?" with Keep request focused first. One
  `DELETE /api/v2/requests/{id}`, never retried: 204 "Request removed", 404 leaves silently,
  409 conflict keeps the row and says why, an uncertain answer re-reads and says either. Focus
  moves to the card that took the removed one's place. The request detail page has no Remove (as
  on both TV apps).
- **Not doing: box sets.** The Silo developer said box sets reached the server by mistake and
  reversed the decision (2026-11-10), so Bale doesn't build them even though the clients shipped
  them (Android `67e6e224a`, Apple `08c28c8e`). Ignore later box-set commits unless that changes.
- ~~**Rows of collections:**~~ done 2026-11-18, verified on the console (0.1.687; owner, backdrop and tint follow focus). Follows Android TV's own
  version, merged since (`db87f835f`: `TvCollectionRow.kt`, `TvCollectionCard.kt`,
  `TvSkylineSectionFeed.kt`, `TvHomeSections.kt`, `TvMainShell.kt`, `SectionModels.kt`): Home and
  library `collection_posters` sections as dense 88×132 poster rails of every card (no 20-card cap,
  no Explore all, a featured flag ignored); the focused card's title and backdrop (else poster) in
  the marquee, no detail fetch, no card menu; caption "3 items", or "by Name" for another
  profile's personal collection; no counts on a Movies/Series-scoped library page; Home keeps a
  server collection only when its library is a TV-visible one (none while the library list is
  unknown). A server collection opens the collection grid; on a library page both kinds open as
  the Collections tab opens them. Gap: Home's personal collection opens Bale's collection grid
  (with Sort/Filter), not Android's separate `TvCollectionDetailScreen` (title, Shuffle, grid).
  Bale reads the profile list for "by Name" only when a row holds another profile's collection
  (Android uses its cached list). Apple `6eea7cf7`, Roku `8183af8`/`d240f47`, server
  `4a0ab33b`/`217ff25a`.
- **Smaller** (worked through 2026-11-18, none yet on the console): ~~device name in sign-in~~
  (`bd6ade492`; console name, model kept for playback diagnostics), ~~hero logo grace 700 ms~~
  (`e57fbf3f6`), ~~Calendar DIGITAL/PHYSICAL badges~~ (`64ae5f08c`, Apple `a82ff603`), ~~Search
  clear button~~ (`548e3cb77`), ~~remote Stop key~~ (`969c0a812`; already handled since the 11-16
  transport keys), ~~unplayable subtitle rows~~ (`461240c6d`), ~~return-from-player episode~~
  (`e727c9af5`), ~~declined device-code lead~~ (`0548b9255`/`538e2e9a`; the code actions wrap),
  ~~port error outline~~ (`d1837b92`), ~~no Explore all on a playback row that shows its whole
  list~~ (`d1c36e7be`, Apple `8655b06b`), ~~requests re-probe on foreground~~ (`98d077170`, probe
  only), ~~grouped title counts~~ (`b2b0fb565`, Apple `710169c9`). Still open: detail drawn from the
  opened card (`62dc95035`): large (a seed model from every card origin, partial hero, actions
  gated until the fetch, 27 files upstream).
- **To check** (2026-11-18): ~~Continue Watching focus by series id~~ (`45a869871`; fixed: progress rows
  key episodes by series), ~~episode rail centring~~ (`d9dc3f3de`; checked, already matches: instant
  centre once per season load, retried until realized; the carousel-join parts don't apply to Bale's
  one-season rail), ~~Change Server forgetting a never-signed-in server~~ (`0a387afa0`; fixed: a server
  with no saved account), ~~season list re-read after playback~~ (`b7cc29ec8`; fixed: season watched
  state; Bale already awaits the stop), ~~stacked simultaneous text cues~~ (`3afd7006f`, Apple
  `3d4d7d1f`; checked in code: every cue is a Layer 0 Default event without position, so libass
  collision handling stacks them, earliest at the bottom; console look not yet confirmed), ~~cancellable
  connect~~ (Apple `2d7a4011`; fixed: Back reads Cancel), ~~top-bar menu timing~~ (Apple `933381d6`;
  checked, already matches: Down always opens a tab's menu; the rest is tvOS focus-engine specific),
  ~~focus after removing a card~~ (Apple `dce56e3c`; checked, already matches: BrowseFocus clamps to the
  removed index), ~~sidecar subtitle labels without file names~~ (server `4ac66bd6`; checked, already
  matches: Bale never reads file names; numbered labels pass through), ~~version order after the server
  sort~~ (server `85d1c166`; checked, already matches `select_version`), ~~Home rows for a
  quality-capped profile~~ (server `0b579aa6`; server-side only), ~~hero action memory on Up~~ (Apple
  `067e6cee`; done 2026-11-18, the owner's choice over Android's selectorFocus: entering the hero row
  lands on the last focused action, else Play, Watchlist while Play can't take focus; reset per page),
  ~~series year ranges~~ (Apple `9718f17b`; done, the owner's choice over Android's one year: card
  captions in Home and library rows, grids, search and history read show_status/last_air_date),
  ~~subtitle carried across a Version change~~ (Apple `417508d9`; done, the owner's choice over
  Android's onVersionSelected: a subtitle pick moves to the new file's matching track, Auto and Off
  carry; a Version pick keeps an audio ordinal the new file has, an Edition file change drops it),
  ~~deleted active profile on Home~~ (Apple `b5c73e3a`; fixed: the profile list names no profile but
  keeps the PIN proof; Home's 404 not_found re-reads it and, only when the active profile is gone,
  returns to Who's watching, as the shell's list read does; Bale's picker never opens a lone profile by
  itself; no Android counterpart). Still open: Home rows after the server update (console check). ~~source-open start budget~~
  (Apple `b9446d5d`; done 2026-11-18: a 45 s budget per mount on every route, docs/player-plan.md
  "Start budget").

- **Home watch state across devices (2026-11-20):** Apple (`0414ff74`) and Roku (`c1841ae`) now
  subscribe to the `silo.events.v2` socket's `user_state` channel while Home is on screen (ticket per
  profile, backoff to 30 s, Roku also polls every 120 s) and re-read Home on `user_state.changed` for
  the active profile and on each (re)subscribe; the server now publishes it after every stop that
  writes progress (`165ab2b`, `playback_stopped: true`) and closes sockets with codes 4001–4004
  (`f31842a`). Android TV already listens and now also re-reads when Home returns, retrying a
  transient section failure up to three times (1/2/4 s; `1b4732d90`). Bale has no events socket
  (`HomeFeedState.cs`: one refresh on return only), so another device's playback or a watched toggle
  stays stale until Bale's own return refresh.
- **Top-bar menu timing (2026-11-20):** menus open 120 ms after focus reaches a tab (was 180) and swap
  at once between neighbouring menu tabs (was 80); Down right after Back closed a menu opens it again
  (Android `5d90cf32f`, `TvTopMenuBar.kt`, `TvShellFocusState.kt`). Bale's
  `TopMenuPreviewTiming.Delay` still returns 180/80 ms; check the Down-after-Back case on the console.

- **Later, from the 2026-11-18 review** (tracked so they aren't lost; none needs work today):
  Not interested on cards and title pages (Apple `29c0dd43`; hold until Android TV has it), the
  per-corner Home wash with a 0.7 s colour crossfade (Apple `c5453eae`, `648091a7`; hold until
  Android TV follows, Bale ports its single-colour `AmbientBackdropTint`), personal ratings on a
  1–10 scale for any future rating UI and a `SILO_REF` bump with no functional diff expected
  (server `e17bfa1`), the Rust HLS reader on resume and `seek_reanchor` if
  `copy_keyframe_playlist` is turned on (server `92763e4`), ws-ticket 410 (stop) and 503 with
  `Retry-After` (wait, back off to 30 s) for the future control socket (server `4564351`,
  `a1c17ef`), Search's short and empty result states after the tighter keyword cut-off (server
  `651e55a`, console check).

- **Later, from the 2026-11-20 review:** subtitle search shown only when
  `GET /api/v2/subtitles/providers/status` says a provider exists, re-read per panel open, 5 s bound,
  failure keeps the last answer (Android `2ee32f414`; Bale has no subtitle search yet); the planner's
  E-AC-3/AC-3 5.1 conversion when the sink can't bitstream the source (server `d203b9f`; only with
  passthrough claims, which Bale doesn't make); `parallel_range_origin_v1` /
  `stream.parallel_range_url` (server `4eb4d4a`; withheld under `header_authenticated_media_v1`);
  catalog-event `library_id` as a string (server `9c2ec94`); the item's collections route
  (server `faa406d`; web only so far); Next Up timed from the file end by
  `playback.next_up_prompt_seconds` (server `7019d69`; Android TV still uses credits start, as Bale);
  a seek kept across a replan (server `d22e55f`, with `4a73f48`); HLS kept playing through a server
  outage (server `40c093c`, compare the Rust HLS reader).

- **Later, from the 2026-11-21 review:** the profile section baseline route and
  `home_layout_baseline` flag, and the section settings read listing a page's default rows (server
  `f18678f`; for a future Home row editor, Bale's layout is local today); request create dropping
  `poster_path` / `backdrop_path` values that aren't plain TMDB image paths, and the admin-only
  `MediaRequest.poster_url` (server `6633874`; Bale forwards the detail read's paths); a zero
  download estimate omitted from `download.estimated_completion_at` (server `28dd148`); hero
  backdrop banding on dark art (Android `c6dfd52a6`; console check of Bale's masked art).

- ~~**Buffering quality, slow-link evidence (2026-11-22):**~~ Done 2026-11-25 (`8f873e4`), console check
  pending. An Auto lowering sends `bandwidth_estimate_source: observed_rebuffer` and
  `observed_throughput_kbps` only when the plan's measured throughput is below its delivered bitrate,
  also after the attempt has played, the Lower prompt pick included, and drops both when the reading is
  gone at send time (network change); otherwise the estimate goes alone (Android `878c972c4`, Apple
  `3709c5fb`, server `f503d7e`). Decided: the Rust HLS reader times segment bodies as evidence (inside
  their reads, first read and full-buffer pauses left out, under 1 s ignored), never as a
  `throughput_kbps` sample.
- ~~**Up Next timing (2026-11-22):**~~ Done (Show Next Up in Settings › Playback, `60e6083e`; Rust slice 16): the card opens on crossing `playback.next_up_prompt_seconds` before
  the end of the file (default 30; 0 = only at the stream's end), not at the credits marker; credits
  drive only Skip Credits; a hand-opened card gets no countdown at the prompt point; the series-page
  return still records the closing-credits crossing (Android `e580e1811`, shared `NextUpPrompt.kt`,
  server `7019d69`). Bale's `PlayerPage.UpNext.cs` raises it at `Credits.Start` and reads no setting.
- **Collections on the title page (2026-11-22):** with `item_collections` in the search capabilities,
  movies and series read `listCatalogItemCollections`: one collection shows up to six of its other
  titles plus Explore all, several show an "Also in" row of collection posters; no books, no
  collections of libraries TV hides; Back returns to the card that opened it (Android `cb2c32d8a`,
  `TvCollectionRow.kt`; server `faa406d`). Needs the route in `native/bale-core/src`.

- **Later, from the 2026-11-22 review:** a sidecar pick the server answers with burn-in, adopted and
  standing for the picked row (Android `c89bdf34b`; Bale remounts on burn-in already, console check of the
  menu and saved choice); episodes after same-titled movies and series in search (server `3e11909`); Date
  Viewed dating a series by its episodes (server `b1d07ad`); burned-in PGS fitted to cropped frames
  (server `2972dc6`); edition read from filename tags and the item's own folder (server `b3d25aa`).
- ~~**Paused-session timeout (2026-11-24):**~~ Done (`e09f25d1`, PlayerPage.ServerEnd.cs): the server ends a native session paused longer than
  `playback.paused_session_timeout_minutes` (default 15) and answers progress and replans with 410
  (server `dde5ed2`). Send `paused_timeout_v1` in `client_features` on every start and keep it on each
  replan of the attempt; on 410 `playback_session_paused_timeout` or `playback_session_ended` from progress,
  a failure/quality/track replan or a seek reanchor, leave the player without a new attempt or a stop (the
  server already ended it), with "Playback stopped because it was paused for too long." for the former and
  the admin wording for the latter (Android `56e23561a` `PlaybackSessionLifecycle.playbackServerEnd`, Apple
  `80ae9437`, Roku `6389fcc`). Today `PlaybackProgressReporter.RunAsync` only stores the error.

- ~~**Track picks made in the player (2026-11-25):**~~ Done (`PlayerTrackPreferences`, PlayerPage.Tracks.cs): an audio or subtitle pick made in the player is saved
  to the series/movie track preference once a plan plays it, as a Detail pick is, so the next episode or
  start keeps it; an automatic subtitle pick is never written back as the viewer's; the Detail page
  re-reads its Audio/Subtitles choices after the player (Roku `3ae62aa`, matching Android TV's
  `TvPlayerViewModel` persistence port `recordTrackSelection` and tvOS). Bale's player track change
  (`PlayerPage.Tracks.cs`) only replans with `track_change`; nothing writes the preference.

- **Sports episodes by air date (2026-11-26):** the server side has landed (server `08af5257d`): a series
  with `episode_labels=air_date` (sports leagues numbered like S2026E296) carries it on cards, item detail
  and watch detail, and episode cards carry `air_date`; clients show the air date where the code goes
  (Android `b7c0412af`, Apple `5495cdfc`). Bale always prints `EpisodeCode.Format` (Browse rows, Calendar,
  Detail episodes, player title, Up Next). Needs the contract bump below; the S01E01 deviation covers
  only how numbers are spelled, so it doesn't conflict. Unblocks the parity-backlog line.
- ~~**API contract (2026-11-26, target moved 2026-11-27):**~~ Done 2026-12-09 (`47ed66a8`): pinned to server
  `a11f53a2`, past every target below; the features that read the new fields are separate items. Was: bump `SILO_REF` (pinned `faa406d92`) to server
  `0a631fb9c` and regenerate; check the catalog card/detail schemas (`episode_labels`, `air_date`, server
  `08af5257d`) and the markers schema (`video_frames`, `10d3734c6`). Nothing on generated paths changed
  between `0ad67a01e` and `0a631fb9c`; the rest of the diff is admin Insights and metrics. For
  `Section.library_id` (server `9756c9cdd`, 2026-12-03) the target is at least `e3047ba46`. For the multi-episode
  rows (server `ff0effd07`, 2026-12-06) it is at least `ff0effd07`: `episode_number_end` and `spanned_episodes`
  (`SpannedEpisode`) on the season and item episode lists.
- ~~**Skip pills timed (2026-11-27):**~~ Done 2026-12-26 (`skip_markers.rs`): Skip Recap and Skip Credits become timed one-press pills on the intro
  pill's `ask` rules, whatever the intro mode: focus on appear, A on the pill or at the root skips, Back
  dismisses only the timed pill, a run-out timer hides it undecided; they wait behind the intro pill and Up
  Next and start a full timer when first shown. Every skip pill (Skip Intro, Watch Intro, recap, credits)
  shows 10 s instead of 5. An `ask` pill whose timer ran out comes back untimed while the controls are up
  (no fill, no focus, root A and Back leave it alone, hidden in a scrub). An automatic skip or Skip Credits
  opening Up Next resolves the range (Apple `69925d9f`, Roku `9b1bccc`, Android TV `bf1c795d7`).
- ~~**Buffering prompt 10 s (2026-11-27):**~~ Done 2026-12-26, with Apple's copy of the test vectors: `PROMPT_SECONDS` goes from 15 to 10 for the "Playback keeps
  buffering" prompt and the "Restore quality" undo pill (Apple `058a8eb7`). The
  server's own vectors (`eeb9283b`) are still on a branch, and Android TV, Roku and the web still use 15.
- **Later, from the 2026-11-27 review:** Up Next's "Play Next Up" / "Exit Playback" labels once Android TV's
  catalog sync brings them (Apple `4d661fe1`, Roku `c4f2ddb`); the player Sleep Timer and its expiry rules
  (Apple `8b41df2e`); the centred tvOS error card and smaller buffering card (Apple `3839762f`, `058a8eb7`;
  hold until Android TV follows); demo sign-in (server `dfe6da931`, `5196d0af4`; Roku "Try the demo",
  neither TV app Bale copies has it; add both calls to `native/bale-core/src` when building it).
- ~~**Session renewal on 404 (server `60ee5122`, Android `64b73d366`):**~~ Done: shipped 2026-12-09
  (`PlaybackSessionLoss`, `PlayerPage.SessionRenewal.cs`): the heartbeat, seeks, track and quality changes and
  the failure replan all renew.

- **Titles opened in their library (2026-12-03):** a detail read opened from a library page, a library row's Explore
  all (the section's own library) or a Home row whose section carries `library_id` sends that `library_id`, so the
  server's `catalog.scope_versions_to_library` lists only that library's versions; Play, card menus and rows over
  several libraries or none are unchanged. The Edition/Version menus then list the catalog read's files with
  `/watch`'s fields (all of `/watch`'s when the read lists none), and a saved position on an unlisted cut doesn't
  carry (server `9756c9cdd`, Android `801955b20`, Apple `5afe0e71`/`7bb5181b`, Roku `1c47941`/`bc1f5b9`). Bale's
  `DetailFeed.LoadAsync` never sends `library_id`. Needs the contract bump (`Section.library_id`).

- **Multi-episode files as one episode (2026-12-06):** the server folds a file such as S12E15-E16 into its first
  episode's row in `listSeasonEpisodes` / `listCatalogItemEpisodes`, adding `episode_number_end` and
  `spanned_episodes` (content id, number, title, overview, `machine_translated_fields`); marking the row watched or
  unwatched marks the folded episodes too, and the folded episodes no longer have rows of their own (server
  `ff0effd07`). All three TV apps show the range code (S12E15–E16), the first episode's own title (not a joined
  one) and an "N episodes" tag on episode cards; the hero gets a tab per episode under the description when the
  descriptions differ (focus selects a tab on TV; spoiler rules apply to later tabs); Play and Resume name the whole
  range; opening a folded episode (search, Continue Watching, Up Next) lands on and rings the row that plays it, and
  Up Next after E16 of E15–E16 advances to E17 (Android `ad1e17c33`, Apple `45978a13`, Roku `4a3b767`). Bale reads
  neither field (`EpisodeCode.Format` prints one number), so on an updated server the folded episode simply vanishes
  from Bale's rail and a route to it finds no row. Needs the contract bump.

- **Subtitle brightness by dynamic range (2026-12-09):** settings contract revision 32 adds
  `playback.subtitle_brightness`, a sparse `{sdr, hdr, dolbyVision}` object of 10-100% (default 100 each), a device
  setting with a profile layer whose device row replaces the profile's whole object (no per-range merge); library and
  series scopes don't apply. Android TV and tvOS add a Brightness section to subtitle Settings (SDR, HDR and Dolby Vision
  rows, 10% steps, "Only on This Device" independent of appearance, Reset, a footer naming where the value is stored
  and a preview that dims for the focused row's range) and a brightness entry in the player's subtitle HUD for the
  range on screen (text, image and ASS tracks; hidden for server burn-in). The range on screen is the decoder's output
  range checked against the display (forced SDR, or a display without HLG/Dolby Vision, reads SDR); edits go to the
  row the effective value came from, and an edit made before the server is known to be at revision 32 is dropped
  (Android `974ac543b`, Apple `66a39467`, server `165d89ec9`). Bale has no such setting
  (`SubtitleAppearanceOptions.cs`, `SettingsPage.RowsV2.cs`) and draws its libass and bitmap overlay undimmed. Xbox
  note: an HDR title tone-mapped by Bale for an SDR TV should read as SDR.

- **User-Agent (2026-12-11):** Android and Android TV now name the app on every request (`Silo-Android-TV/<version>
  (build; channel; OS; model)`), because the server records the User-Agent in the activity log, API usage and
  playback sessions, and media, artwork and probe requests carry no `X-Silo-Client-*` headers. Only the user's server
  gets the full value; a LAN probe, another origin or a redirect off the server gets the product name alone (Android
  `ca4f096fa`, `SiloUserAgent.kt`). Bale sets none: API and Rust media requests carry Kiota's default
  (`SiloClient.CaptureHeadersAsync` copies it), and the probes (`ServerSetupProbe.cs`, `ServerDiscoveryProbe.cs`) and
  artwork (`Artwork.cs`) their own client's. The product name must be Bale's, not "Silo-…" (trademark policy).

- **Connection recovery (2026-12-12):** the server adds `connection_recovery_v1` (server `c219110a7`): a first-strike
  learned limit now expires on an escalating TTL, `GET /api/v2/playback/connection` carries `retest_after` (no
  automatic probe before it; sent at most once per first-strike limit), and a plan's `plan_summary` may carry
  `clean_played_ms` and `headroom_kbps`, which let the server lift the limit so the next start plays at full quality.
  All three TV apps claim it (Android `83e28c8e4`, Apple `37650bd7`, Roku `d28d7e2`): the clean window restarts at plan
  adoption, a counted stall, a pause and the start of an outage (not at the natural end); a segment counts toward
  headroom only after 10 ms, with at least 100 ms of receiving time across the counted segments (Apple: 8 segments,
  floor(0.4 x bytes x 8 / ms)); every playback start and connection read waits up to 1000 ms for in-flight
  `plan_summary` posts; a summary with headroom replaces an outgrown settled probe locally with a lower bound at the
  headroom. Bale claims none of it: `ConnectionSpeed.AutomaticTestDue` ignores `retest_after`, `buffering.rs` sends no
  headroom keys, and `PlayerPage.BufferingQuality.cs` posts summaries without the next start waiting. Needs the
  contract bump for `PlaybackConnection.retest_after`.

- **Farm avatars (2026-12-12):** the server replaces generated avatars with 40 farm presets (`preset:farm-<id>`,
  256 px PNGs at `/profile-avatars/farm-<id>.png`, in five groups: animals, farmers, harvest, buildings, machines);
  stored DiceBear and `avatar-N` references now read back as a farm animal chosen by profile id, and
  `ProfileCollection.farm_avatars_supported` says the server has them (server `118226ed7`). Android TV, tvOS and Roku
  offer the farm set in New Profile and drop DiceBear; an unknown `preset:` falls back to initials (Android
  `86ea00922`, `FarmAvatars.kt`; Apple `509b94f3`; Roku `517d9ed`). Bale's editor still saves
  `preset:dicebear:<style>:<seed>` (`ProfileAvatarPresets.cs`), which an updated server silently replaces. Needs the
  contract bump for the flag; keep DiceBear only without it. Since 2026-12-15 the choices come from the server:
  `GET /api/v2/profiles/avatar-catalog?locale=<BCP 47>` lists categories and presets (`id`, localized `label`,
  server-relative `url`, 72 presets) in display order; send `preset:<id>`; on a farm server that answers 404, use the
  bundled 40; a saved preset outside the list stays (server `b05789f7a`; Android `f5223876a`, Apple `ad286a23`, Roku
  `737770b`).

- ~~**Library "#" jump (2026-12-12):**~~ Done 2026-12-23: Bale sends `#`, as Android TV does. `name_prefix=#` now selects the titles the letter index files under # (digits,
  symbols, non-Latin initials; server `c988df0e0`). Bale sends `0-9` (`LibraryBrowseFilter.SelectPrefix`,
  `LibraryBrowseModels.cs`), which the server matches only as a literal prefix, so the jump lists nothing. tvOS now
  leaves # out of its letter rail and clears a # prefix (Apple `3799c3d5`, `TVLibraryGridViewModel.swift`).

- ~~**HLS stream token in the path (2026-12-12):**~~ Done 2026-12-23 (`3d57fe86`): transcode plans for clients without `hls_variable_substitution_v1`
  now carry the signed token as a path segment, `/playback/transcode/{sid}/st/{token}/master.m3u8`, so media
  playlists stay small (server `ac5997c57`). Parsing already accepts it (`PlaybackMediaUrl.cs`, `hls.rs`), but
  `PlaybackReplan.TransportChange` compared URL paths with only the query stripped, so every subtitle-only change on
  a transcode read as `stream.url` and remounted; and `LogRedaction` masked only `st=` query values.

- ~~**Audio language "Original language" (server `ed881c659`, Apple `b61cacc6`, Android `badb4c466`):**~~ Done
  2026-12-24: second in the Audio language list on a server that has it. The choice is stored on the server for this
  Xbox, and the server picks the track.

- **Profiles, Allow requests (2026-12-16):** with `requests_allowed_supported`, Android's phone and TV profile create
  and edit forms offer an Allow requests switch (Child Profile turns it off; Edit sends `requests_allowed` only when it
  changed, so a stale form can't lift a block). A request or discovery call refused with 403 `permission_denied` or
  `capability_disabled` / `capability_not_configured` / `capability_unsupported` re-reads the requests status, so a
  profile blocked mid-session loses its Requests entry points (Android `d04479a89`, server `91611b42`). Bale's
  `ProfileForm` has no such switch, and `RequestsFeed` only words those refusals.

- ~~**Season rail, upcoming and missing episodes (2026-12-17; Android `759a22c04`, Apple `600d45a3`, Roku `d30fd8d`,
  server `4511242a6`):**~~ Done 2026-12-25, with the date in the middle of a darkened picture (behavior-spec
  PM-Series-11). Requesting a missing season from its card is left out; it has its own line in the backlog.

- **Library Recommended card actions (2026-12-18):** a library's Recommended rows offer Home's card menu: Play/Resume
  on Continue Watching, Remove from Continue Watching / Next Up on progress rows (a video episode dismissal removes
  the show from every progress row), watched, favourite, watchlist; the rows are read again after a watched change,
  a confirmed dismissal and each return to the tab from playback or Detail (Android `8310b9425`). Bale's
  `CardMenu.ForCard` offers Play and Remove only on Home (`RustLandingPage.Menu.cs`).

- ~~**Detail Resume per edition (Android `5ce69b33a`):**~~ Done 2026-12-21: `PlayLabel.StartOverrideFor` decides
  for the label, the tint, Start Over and the start position.

- ~~**Server setup, Jellyfin compatibility address (server `e95214f83`, Android `765358ac2`):**~~ Done
  2026-12-21: `ServerContractOutcome.JellyfinCompatEndpoint`.

- ~~**Next episode Off (Android `e18c119fa`, Apple `aa238dcf`, Roku `5e7f86c`):**~~ Done 2026-12-24: Next episode with
  Auto-play / Ask / Off, Off only on a server that has it.

- **Advisory age on Detail (2026-12-18):** with `catalog.show_advisory_age` on (profile, default off), the Detail hero
  shows the advisory-age chip beside the rating (tvOS `TVDetailHero`, now Android TV `e18c119fa`), with the toggle in
  Appearance settings. Bale shows `advisory_age` only as a card badge and has no toggle.

- **Show Audiobooks on by default (2026-12-18):** settings revision 37 makes `nav.show_audiobooks` default true
  (server `dc70f2a05`, Android `e18c119fa`); navigation still hides it with no audiobook library. Bale's
  `ShowAudiobooksSetting.Default` is false; Bale has no audiobook player yet, so decide whether to follow now.

- **Profile editor limits (2026-12-19):** tvOS (and iOS) now edits and deletes household profiles from Who's Watching,
  which Bale already does, but its editor also sets limits Bale's lacks: an advisory-age limit with "require an age"
  (`max_advisory_age`, `require_advisory_age`, each only when the profile list says the server supports it), a maximum
  playback quality (`max_playback_quality`), and an Allowed titles page for a profile with a maturity limit (search and
  allow, remove, allowed collections; `/api/v2/profiles/{id}/allowed-titles` and its collection siblings, behind
  `GET /api/v2/capabilities/title-allowances`). Switching Child Profile off and on keeps each mode's edits. A PIN change
  or deletion whose answer was lost forgets the remembered profile and reads the list again (Apple `8276868b`). Bale's
  `ProfileForm` / `ProfileAccessLimits` cover rating, libraries and PIN, `WithChild(false)` discards the limits, and
  `ProfileEditorPage` only shows the error after a lost answer. Android TV now has the same rows (Android `5bcbec96b`, `46a8f1b36`,
  `b9e211592`, `3f38275f9`, review 2026-12-25). Removing an allowed title or pressing Retry moves focus to the next
  row and keeps the pages already shown (Apple `ab153413`, review 2026-12-26).

- **Dolby Vision Profile 10 base layer (2026-12-27; Android `649fe4ae3`, server `9eb4c5d0a`):** Android TV now claims
  `client_dv10_base_layer_fallback_v1` when it has a 10-bit hardware AV1 decoder and an output for the base range, and
  checks that the plan's track and decoder match (a Profile 10 base-layer plan with contradicting AV1 metadata is
  refused). That meets the held line's first condition. Bale claims only the Profile 8 one (`PlaybackStartBuilder.cs`);
  first check Bale's AV1 route plays such a file's HDR10 base layer on the console.

- **Star rating (2026-12-25; Android `ea19b7441`, Apple `c4cbdeb4`):** both TV apps now rate movies and series on the
  title page (half stars on the 1–10 scale, `PUT`/`DELETE /api/v2/ratings/{item_id}`). Bale has no rating action; the
  held line's condition (Android TV has it) is met. Spec first.

- ~~**Regional languages (2026-12-25; Android `2d86ddd4d`):**~~ Done 2026-12-26: the audio and subtitle language lists offer regional and
  script variants (pt-BR, zh-Hans), and automatic subtitles and a series' remembered subtitle prefer the exact variant
  within the same track class (Chinese regions count as their script), also when a pick moves to another version
  (`language.rs`, `formatting/auto_subtitle.rs`).

- **Play key on cards (2026-12-25; Android `ee90a3e0c`):** Play or Play/Pause on a focused movie, episode or audiobook
  card starts it where it was left off; series, box sets and collections ignore it; grids leave the position to the
  player and key repeats don't count. Bale's shell maps no Play key (`ShellPage.RustKeys.cs`); first check how the
  Xbox media remote's Play arrives outside the player. tvOS then drops Play and Resume from the Continue Watching
  card menu (Apple `0b9a7c07`, 2027-01-01); Bale keeps them until the key works.

- ~~**Player end notice by reason (2026-12-26; Apple `3e502b4c`, server `67ad8a0a5`):**~~ Done 2026-12-26: Bale, as tvOS, reads the optional
  `reason` of a 410 `playback_session_ended`: `admin` keeps the administrator notice, `no_progress` says the play made no
  progress, and no reason or an unknown one says only that the session ended ("This playback session ended. Start
  playing again."). `SILO_REF` is server `189807ced` since then.

- **Silo Direct for video (2026-12-22):** Android, Android TV, iOS, tvOS and macOS now carry video over Silo Direct
  and choose it automatically (Android `a7e821b7a`, `d3962e4fc`; Apple `0a957d4c`, `f3337d0d`; server `73a6b7d9a`):
  the device enrolls per server and account, starts negotiate `authorized_media_origins_v1` beside
  `header_authenticated_media_v1` and send the bearer only to the plan's own proxy `/stream/v3/{session}` paths, and a
  start takes Regular only where Direct measured below 100 Mbps and Regular at least twice as fast (comparison per account
  and network, 24 h / 7 days). The Connection path setting is gone. Bale has no direct path and never negotiates proxy
  origins (`PlaybackMediaUrl.cs`). The apps use the silo-direct Go library (no release yet); Bale needs a client for its
  protocol that runs in the UWP sandbox within the console's limits. Large: decide and plan as its own task.

- ~~**Title-page Details by whole job (Android `b3257889c`):**~~ Done 2026-12-23: Director, Writer and Written by match
  the whole job, and Aired is written out in full (`catalog/title/credits.rs`).

- ~~**Audio track titles (Android `58b45d7a0`):**~~ Done 2026-12-23: a title keeps its own words and loses codec, channel,
  rate and language words (`formatting/audio_title.rs`).

- ~~**Commentary subtitles rank last in Auto (Android `478a6b98a`, Apple `5856f438`):**~~ Done 2026-12-21:
  commentary ranks last in `best`, and the remembered role ranks first.

- ~~**Up Next labels (Android `f91885807`):**~~ Done 2026-12-21: the button reads "Play Next Up".

- ~~**Sign-in name (Android `177065b35`):**~~ Done 2026-12-31: the name is sent trimmed, and the field reads "Username
  or email".

- **Auto start estimate only from a current speed test (2026-12-31; Roku `bbb038a`, Android `97a52f2bf`):** an
  initial Auto start sends no bandwidth estimate without a current probe; a playback sample alone is left out, and a
  current sample may only raise a current probe. Apple still sends the sample. Bale sends the sample alone when no probe
  is current (`connection_speed/reading.rs`).
- **Avatar initials (2026-12-31; Android `3368adb87`):** take the first whole character (flag, emoji, letter with
  combining marks). Bale's `profile_faces.rs` and `shell/show.rs` take the first `char`.
- **Calendar time zone (2026-12-31; Android `1f911cf8c`):** read the zone at each Calendar load and keep cached days
  only for the zone they were grouped in. Bale reads it once per process (`console/region.rs`).
- **History count (2026-12-31; Apple `6d21cd6f`):** send `skip_total` on History pages after the first; Bale shows only
  the loaded count but never sends it (`grid_calls/source.rs`).
- **Empty Watchlist text (2026-12-31; Apple `0ba3a646`):** no touch wording; Bale's says "Tap the bookmark icon"
  (`grid_page/source.rs`). Wording is the owner's.
- **Subtitle fallback language (2027-01-01; Android `eb3a50c33`, Apple `9cf66a72`, Roku `c3f5f008`, server
  `98c7625a6`):** settings revision 40 adds `playback.subtitle_fallback_language` (same scopes as the preferred
  language; watch and item detail return `effective_subtitle_fallback_language`). It starts when the preferred language
  has no playable track, or only forced ones (a full fallback track beats forced-only preferred ones); an exact saved
  track still wins. Settings gets a Fallback Language row (spec first). Bale's `auto_subtitle.rs` and Subtitles pane
  have none.
- **Subtitles nobody chose (2027-01-01; Android `17083911c`, Apple `26dbb2bf`, Roku `80ce9af3`):** Always on without a
  preferred language starts no track, not even a default one; with no track in the preferred language only a forced
  track in the audio's language starts. Bale's `auto_subtitle_ordinal` picks the best of any track in the first case and
  any forced track (`best_forced(tracks, None)`) in the second.
- **Always on asks for a language (2027-01-01; Android `34987cebc`, Apple `0903a964`, Roku `e796449c`, web
  `bb0bd1628`):** choosing Always on with no subtitle language opens the language list, Always is saved only with a
  saved language, and the Language row notes when none is set. Bale's Subtitles pane saves the mode alone (spec first).

## Reviews

### 2027-01-02

No act items. Android TV lets viewers limit surround passthrough (Bale claims none yet, so it is held with the passthrough
line); tvOS steps Settings choices with Left and Right, which Bale's spec rejected (inline cycling, PM-Settings-6). The
server fits fixed quality rungs into their 16:9 frame, lets a seek replan fall back to another version, refuses Home
rows whose rules don't parse, times the recap and credits pills like Skip Intro and adds a person's titles missing from
the library; the contract grows additively.

#### silo-android (`35857448e8b3..ab23e75404b2`, 1 commit, 1 later)

- `ab23e7540` later (held): Surround Passthrough in the advanced playback settings (Automatic, DTS Core Only, Dolby
  Only, Off), limiting both what the app claims and what the player sends; stated reason: some sound systems claim a
  format they can't play, so DTS-HD films play silent while plain DTS works. Bale claims no encoded passthrough
  (`evidence.rs`); extends the held Direct HD Audio Passthrough line.

#### silo-apple (`0b9a7c079d69..44089dd782ab`, 2 commits, 1 deviation, 1 none)

- `b4e4855e` deviation: Left and Right taps, holds and swipes adjust Settings choice rows in place (sliders for
  percentages, live preview of subtitle looks while held); Select still opens the full list. Bale's spec opens a panel
  for every multi-value row and rejected inline cycling (`docs/ui/behavior-spec.md` PM-Settings-6, owner 12-07).
- None for Bale: the Play button no longer cut off on box set pages (`44089dd7`; Bale builds no box sets).

#### silo-server (`d875cae7d631..406e16327f9d`, 47 commits, 7 later, 40 none)

- `ae8446d3f` later (check): fixed quality rungs fit the source into the rung's 16:9 box with the same bitrates (a
  3840x1600 film at 1080p was 2592x1080, H.264 level 5.0, the stated reason). Bale sends rung labels on Lower quality
  and buffering step-downs (`buffering.rs`); check a 1080p step on a cinema-scope film.
- `89974f99b` later (check): H.264 encodes stay within the client's declared decode entries whatever their hardware flag
  says (stated reason: a Chromecast or Apple TV HD could be sent 2560x1080 level 5.0); a seek replan on a 4K file with a
  lower version plans another mounted file instead of ending. Bale claims `platform_attested` (`evidence.rs`); check a
  seek on a multi-version 4K film.
- `4f7da6ccd` later (check): a Home layout save refuses with 400 `invalid_config` a profile-built row whose rules don't
  parse, unless resent unchanged (stated reason: such a row saved, then failed to load on Home). Bale's curated rows send
  no config (`settings_calls/home_rows.rs`); extends the Customize Home line.
- `3887146bb` later: the web player times the Skip Recap and Skip Credits pills like Skip Intro; an automatic recap skip
  shows no undo pill, a refused one stays unresolved and keeps Skip Recap offered. Extends the Auto-skip recaps line.
- `dd383fecd` later (contract, held): `GET /api/v2/catalog/people/{id}/missing-titles` behind
  `GET /api/v2/capabilities/person-missing-titles` (409 `capability_disabled`, 403 `permission_denied` when requests are
  off). No TV app calls it yet. Regenerate and check.
- `099e97d3b` later (contract): optional `X-Silo-Last-Segment` on both transcode segment reads, sent on an empty
  past-end segment after a clean end (stated reason: web hls.js hung at a transcode's end). Bale's `segment_media.rs`
  already ends on the empty segment. Regenerate and check.
- `592fda18e` later (contract, admin): `GET`/`PUT /api/v2/admin/tv/collection-order` for the guide's channel collection
  order. Bale calls no admin route; Live TV is held. Regenerate and check.
- None for Bale: web settings, Home headings, source menu and a test (`b059e6c21`, `0eeaeb3bf`, `dbf1692d4`,
  `406e16327`), settings that can never take effect refused (`6384af823`, admin), Jellyfin compatibility (`19acd8cdd`,
  `74394523b`, `c5ae247cc`), Audiobookshelf sign-out (`995cc8ce6`), watch time and stop attribution on detached or admin
  stops (`2abe826a2`, `347361da6`), HLS subtitle renditions after a skip (`95e53e6fa`; Bale reads no subtitle groups),
  transcode folder cleanup (`37f128da3`), downloads, history import and diagnostics bounds (`cccf2b09c`, `c0efb24d3`,
  `8560ece47`), and scanner, metadata, intro marker, chapter thumbnail, cache, routing-metric, task and Watchlist query
  fixes and speed-ups.

### 2027-01-01

Three act items, all one subtitle change that every official client and the web made together: a fallback subtitle
language (settings revision 40), no subtitles in a language nobody chose (Always on without a language starts none;
only a forced track in the audio's language stands in for a missing preferred one), and Settings asking for a language
when Always on is chosen. tvOS drops Play and Resume from the Continue Watching card menu because the remote's Play key
does it; Bale has no Play key on cards yet, so it keeps the entry. Android TV's new player controls and Calendar focus
fix are covered by Bale's deviations. The server's other changes are speed-ups, a Dolby Vision 8.1 SDR conversion fix
and people search.

#### silo-android (`2990e41cb5b5..35857448e8b3`, 22 commits, 3 act, 6 later, 2 deviation, 2 consider, 9 none)

- `eb3a50c33` act: a fallback subtitle language, used when the preferred language has no subtitles, including the
  track shown before Play, the next episode and downloads; a full fallback track beats forced-only preferred ones; a
  preferred language set to None for a library or series leaves the fallback out. Bale has no fallback
  (`formatting/auto_subtitle.rs`, Settings › Subtitles).
- `17083911c` act: with no track in the preferred language, only a forced track in the audio's language starts (was any
  forced track); Always on without a preferred language starts nothing, not even a default track (as the web does). Bale
  picks any forced track (`best_forced(tracks, None)`) and, for Always without a language, the best of all tracks
  (`auto_subtitle_ordinal`).
- `34987cebc` act: choosing Always on asks for a subtitle language when none is set, the pair is saved in order, and
  the Language row notes when none is set. Bale's Subtitles pane saves the mode alone; spec first.
- `15130dc44` later (check): a season finale finished in the player shows as watched on return, also after focus moves
  to another season. Check Bale's title page after finishing a finale (console).
- `5f8323509` later (check): a person page opens at its top (the grid no longer names a poster to return to on entry).
  Extends the person page focus check line.
- `4f80037ea`, `7990dd577` (channels) later (held): Full Guide replaces the Now menu and starts over at the first
  channel and now; over a channel, a hold on Up or Down opens the channel list and a double Play/Pause goes to the last
  channel. Extends the held Live TV line.
- `0d4f314b4`, `057607c52`, `9cb3cebcd` later (check): library, list, history, reader, player and settings errors
  show translated network and timeout text instead of the exception, which names the server's address, port and
  request URL. Check that Bale's error pages and player errors never show the server's address (console, with the
  server stopped).
- `7990dd577` deviation: films and episodes open the controls on Pause with Up, Down or OK; Left and Right skip without
  them. Bale's player controller map is the owner's (`docs/deviations.md`).
- `896cf1682` deviation: Down from the Calendar filters lands on the selected day and each row returns to its last
  card; Bale's Calendar focus is its own (`docs/deviations.md`).
- `31ffcb556`, `b7639fe57` consider: the title's only edition named in the facts line under the title; detail text that
  grows with the system font size.
- None for Bale: favorites and watchlist membership reads without 404s (`1b01aaad7`; Bale reads flags from
  `user_state` and only writes to `/api/v2/favorites`), uploaded subtitles labelled as uploads (`649852600`; Bale's
  subtitle rows show no source), initials capitalised in the app's language (`35857448e`; Bale has no app language),
  Require PIN on the phone (`aae381835`), the mobile tab bar, downloads, Chromecast, the reader and TalkBack
  (`ea89e726a`, `c0ceca67e`, `d0b59956a`, `1e251ee71`, `a22032fe7`).

#### silo-apple (`c4ade203ab8a..0b9a7c079d69`, 4 commits, 3 act, 1 later)

- `9cf66a72`, `26dbb2bf`, `0903a964` act: the same three subtitle changes as Android. tvOS adds that `und` counts as
  no language (Bale's `subtitle_language_key` already does), an untitled saved track is matched by its format and
  source rather than a made-up title, and the title page previews the Auto track that playback starts with.
- `0b9a7c07` later: Play and Resume leave the Continue Watching card menu (stated reason: the remote's Play/Pause starts
  or resumes the card). Bale's `card_menu.rs` `play_entry` keeps them, and must until its shell maps the Play key;
  extends the Play key line.

#### silo-server (`e97518e28569..d875cae7d631`, 30 commits, 1 act, 1 later, 28 none)

- `98c7625a6` act (contract): `playback.subtitle_fallback_language` (settings revision 40, nullable tag, the preferred
  language's scopes) and `effective_subtitle_fallback_language` on the watch and item detail responses (absent when none
  is stored, empty for None); the shared subtitle selection cases gain the fallback rules. A settings read naming an
  unknown key is refused as a whole, so read the fallback in its own request on older servers (stated in the commit).
  Regenerate and check.
- `d875cae7d` later (contract, admin): same-named people with different ids stay apart; a person edit whose TMDB id is
  taken answers 409. Bale calls no admin person route. Regenerate and check.
- None for Bale: Dolby Vision 8.1 converted to SDR now applies its RPU (`d46b5289d`; a server conversion, Bale never
  processes Dolby Vision itself), Silo FFmpeg 8.1.3-silo9 (`30e0770f8`), web Always on and admin device page
  (`bb0bd1628`, `6df18e8a3`), accent- and typo-tolerant people search (`dc76146b1`; served as is), software transcodes
  within a container's CPU limit (`f31fc570b`), and omnibus, memory, scanner, catalog, artwork, database, sync poll and
  stream buffer speed-ups.

#### silo-roku (`30f1934ec844..c3f5f008bfda`, 3 commits, 3 act)

- `c3f5f008`, `80ce9af3`, `e796449c` act: the same three subtitle changes, so all four clients agree.

### 2026-12-31

Five act items. Android TV now sends a start estimate only with a current speed test, which meets the held Roku
condition; Android takes a whole character for avatar initials and follows a time-zone change in the Calendar; tvOS
skips the count on later History pages and drops touch wording from its empty Watchlist. Android TV now has Live TV
(the held line said it didn't), and Roku adds the same; the hold on the Rust port remains. Two Roku checks: Opus in MP4,
and a start that waits for the previous play's stop on a one-stream account. The server's changes are admin and Live TV
contract additions, a web-only Home marker, and catalog speed-ups on reads Bale makes.

#### silo-android (`52fe3b9fa306..2990e41cb5b5`, 29 commits, 3 act, 8 later, 8 consider, 10 none)

- `97a52f2bf` act: an initial Auto start sends a bandwidth estimate only with a current probe; a playback sample alone
  is left out, and a current sample may only raise a current probe. This meets the held Roku `bbb038a` condition
  (Apple still sends the sample). Bale's `estimate` sends the sample alone when no probe is current
  (`connection_speed/reading.rs`).
- `3368adb87` act: avatar initials take the first whole character (a flag or emoji, a letter with combining marks)
  instead of one UTF-16 unit (stated reason: half of an emoji or flag showed). Bale takes the first `char` in
  `profile_faces.rs` (`initial`: profile, PIN and editor pages) and `shell/show.rs`; the person page and account rows
  already take a grapheme.
- `1f911cf8c` act: the Calendar reads the time zone on each fetch, keeps cached days only for the zone they were grouped
  in, and shows loading after a change (the zone "can change while the page is open"). Bale reads the zone once per
  process (`console/region.rs`, a `OnceLock`), so a console time-zone change shows only after a restart.
- `52ebb39e4`, `04815ca35`, `4e1b8c969` later (held): Live TV on Android TV: a Live tab with On Now and Full Guide, a
  channel player (leaving it ends the channel, as on Apple TV), On Now rows on Home, `origin=tv` starts, settings
  revision 39 `tv.live_buffer_seconds`; live HEVC without conversion on a server with `live_hevc` (restarts converted
  when no first picture comes); first-part starts with the server's quick start. Extends the held Live TV line, whose
  "Android TV doesn't yet" no longer holds; the owner's hold (port to Rust) remains. `52ebb39e4` also mends a crash when
  one film with styled subtitles follows another (check below).
- `75a9b7473` later (held): the Watch Party lobby reads Connecting until the room first connects. Extends the held Watch
  Party line.
- `953ccd09e` later (held): the control socket stops reconnecting on a 410 `playback_session_ended` ticket answer
  (stated reason: it asked for a ticket every 30 s). Extends the held control socket line.
- `81f9d2f28` later (check): a card whose watched write fails goes back to the server's last confirmed state, and a late
  answer to an older change is ignored. Bale's Home rows refuse a second change while one is pending
  (`landing_page.rs`); check two quick toggles on a Watchlist or Favorites grid (`grid_page.rs` `restore_flags`).
- `062bf1a23` later (check): a person page opens at its top; focusing a filmography chip no longer scrolls the portrait
  and name off screen. Check Bale's person page (`person_page/show.rs`).
- `ae0580d9d` later (check): Start Over on a multi-part title after a track pick starts the first part. Bale's Start
  Over sends no file id (`title_page/opens.rs`); check on a two-part film. Extends the split-movies check line.
- `21dc43dcf` consider: a gap card (upcoming or missing episode) keeps the series backdrop in the hero; Bale's spec shows
  the gap's own art (`decisions.md` row 61).
- `68bfe9671`, `85579ecac`, `95ceb054d`, `b25e3c800`, `948dc324e`, `8584d93f3`, `e87152999` consider: watched calendar
  cards dim only art and caption; the More list uses the available height; Search starts below the top bar; the dialog
  scrim covers the screen; profile tiles don't move rows on focus; badge text by contrast; the offline pill below the
  top bar.
- None for Bale: the All search skipping its total (`2b4c2379c`; Bale pages search on `total_pages`,
  `request_calls/search.rs`), batched season favourite reads (`68c0de08d`; Bale reads a card's flags when its menu
  opens), phone profile and account fixes (`d398a77c3`, `8dcdec329`, `2990e41cb`; Bale's account rows show the server
  name), history pages with no new title (`e4e590e6a`; `grid_calls.rs` reads on), SmartTube trailers (`0c6701a7b`),
  TalkBack (`cabd37378`), phone lists retrying when the server is back (`5f277352f`; Bale re-reads on `ServerBack`), and
  an audio output change (`980e0afc1`).

#### silo-apple (`f95b28e73f3f..c4ade203ab8a`, 15 commits, 2 act, 5 later, 1 deviation, 3 consider, 4 none)

- `6d21cd6f` act: History pages after the first send `skip_total`. Bale shows only the loaded count for History
  (`grid_calls.rs`) but never sends `skip_total` (`grid_calls/source.rs`), so the server counts every page. The
  parameter is already in Bale's pinned contract.
- `0ba3a646` act (copy): the empty Favorites and Watchlist text no longer tells viewers to tap. Bale's empty Watchlist
  says "Tap the bookmark icon on any item to add it here" (`grid_page/source.rs`); wording is the owner's.
- `06b72305` later (held): a lost Direct path plays on from the buffer and moves to the regular path with 15 s left.
  Extends the Silo Direct line.
- `6b4882af`, `c4ade203` later (held): the Live guide and On Now filter by program type (New, Premiere, Live); the guide
  starts over at now, long-press menus gain favourites, Play/Pause tunes the focused channel, On Now drops Watch Channel
  on Apple TV. Extends the held Live TV line.
- `60492491` later (check): library grids page exact results by position (`seek` with `skip_total`, cursor fallback on
  400, 422, 501). Bale pages by cursor only (`grid_calls/source.rs`); check a far scroll on a large library first. The
  alphabet placement and hold ramp are tvOS-only.
- `c59106ce` later (check): a positioned subtitle line is laid out in the room left on its anchor side, and two tracks
  keep their own slots. Bale places positioned WebVTT cues with `\pos` (`subs/convert/vtt.rs`) with no wrap rule; check a
  long cue near a side. Extends the subtitles check line.
- `5bfe427c` deviation: the Apple TV remote map for films, episodes and channels (Up/Down open the controls on Pause,
  a hold opens the channel list, double Play/Pause tunes the last channel); Bale keeps its own map (`deviations.md`,
  "Player controller map"). Later (held): the Next Episodes row and Return to the previous episode for 30 s after a
  wrong pick. A run of skips landing once is already Bale's (`player_flow/skips.rs`).
- `b96a9315`, `7796f3d0`, `346843cb` consider: the iPad Remote button corner; the Settings option sheet sized to its
  options; readable focused field text and full-width Edit Profile rows with the value on the right.
- None for Bale: batched episode Favorites and Watchlist reads (`c9686ef4`, speed only; Bale reads a card's flags when
  its menu opens); a lower quality waiting on a connection change (`7a36b71a`; Bale has no per-connection limit); the Mac
  claiming `client_selected_audio_track_v1` (`802f6052`; Bale already does, `start_body.rs`); the account card's server
  name (`c7685e8d`; Bale's Server row shows it).

#### silo-roku (`4ced8ec309c5..30f1934ec844`, 104 commits, 0 act, 76 later, 5 consider, 23 none)

- `7653e9d` later (check): Roku's platform plays an MP4's Opus silently, so Roku claims Opus only where no file it may
  play is an MP4 with Opus. Bale claims Opus in MP4 (`start_body.rs` `MP4_AUDIO_CODECS`) and decodes it in FFmpeg; check
  a stereo Opus MP4 on the direct route and the progressive remux.
- `d6edae2`, `ba7aee7`, `7e54cf2` later (check): a new attempt waits for the previous session's stop (15 s at most) so an
  account limited to one stream is not refused, and a stop still held after a 404 is sent. Bale's start doesn't wait
  (`player_session/plays.rs`) and a lost session sends no stop (`reporter.rs` `abandon`); Android retries a pending stop
  before the next film. Check on a one-stream account.
- Live TV, 71 commits (`1599abe`, `92bbd79`, `6064b60`, `2ebb80c`, `4dfae39`, `a89cd3b`, `7e7b252`, `05c8951`, `efec070`,
  `6d3ed17`, `1e56533`, `4507f37`, `7e322ce`, `61db916` and others) later (held): the Live tab, guide, channel player and
  On Now rows, matched to Apple TV, with on-screen logos, HEVC declared without conversion and an H.264 fallback when
  HEVC only buffers, scheduled channels on a playable version, leaving the player ends the channel. Extends the held
  Live TV line.
- `8086c5b`, `57db664` later (held): a phone's Stop ends a live channel, and a hand-off waits for that channel's stop
  (2 s at most). Extends the held Silo Control receiver line.
- `bab2814`, `4284f98`, `bee0933` consider: Home first read only the visible rows and prefetched two, then went back to
  four rows at once (an empty section left rows waiting for a second read); a row coming on screen jumps the queue.
  Bale reads Home in one call.
- `2adc122` consider: a poster standing in for a backdrop is decoded at poster size, not at the hero texture (Bale's
  collection hero falls back to the poster, `catalog/collections.rs`; check its decode size if GPU memory gets tight).
- `84c155a` consider: a Settings list shows a scroll hint only where it goes on (the font lacked an arrow glyph).
- None for Bale: any 410 from progress or a replan ends a Roku play, typed or not (`30f1934`; tvOS, Android and Bale end
  only on typed 410s, `player_session/ended.rs`); tests, fixtures and translations; library-scoped versions Bale already
  follows (`3f599ac`); a start whose player has left (`f24dae0`, `c5e1428`); a profile change dropping a stop
  (`e51a788`); profile-scoped settings; the early watch read (`bee0933`, `fa6d073`, dropped again); Home focus and
  redraw work; Roku's seek-to-end node state (`26bfd5a`).

#### silo-server (`878cd81c9c73..e97518e28569`, 21 commits, 0 act, 6 later, 1 consider, 14 none)

- `7ea1f1dc2` later (held, contract): the Home marker (`X-Silo-User-State-Marker` on `GET /api/v2/home/layout`,
  `user_state_marker` on the subscribed frame) goes to the web family only. Bale declares `tv` and reads
  `/api/v2/home/sections`, so it keeps its re-read on each subscription (`home_events.rs` ignores the new key). The
  broader `user_state.changed` (profile-wide `change: progress` for webhooks, syncs, imports, restores) is re-read as
  Bale already does. Regenerate and check.
- `df1ec5d0a` later (held, contract): an admin on-air read and `replace_program_id` on a schedule rule end the playback
  of everyone watching the program on air (`on_air_kept` when nothing ended); channels can be saved after their library
  is deleted. Bale's administrator end is already handled (`player_session/ended.rs`). Extends the held Live TV line.
- `1038783ee` later (contract, admin): scoped admin keys with `admin:monitor:read` get the live TV reads and
  `admin:sessions:control` can stop a live stream; `live_tv` on the admin insights and sessions capabilities (stated
  reason: sources, guides and TV settings carry addresses, so scoped keys stay out of them). Bale calls none of these.
  Regenerate and check.
- `754395d78`, `db61dcccc`, `62d1d5976` later (bale-cli check): speed-ups on reads Bale makes, stated to keep results:
  Home rows (For You's main-only view, Next Up and Returning Shows), History (a bounded read of the newest 4,096 plays,
  widened once for a short page) and search (no episode scoring once titles fill page one; an episode in two libraries
  kept once). Check with `bale-cli` on a large-history profile.
- `a2177ec71` consider: web settings search that answers plain questions.
- None for Bale: a paused session ended two minutes after its device starts another (`e97518e28`; only for declared iOS,
  tvOS, Android, Android TV and Roku apps, so not Bale's `xbox`), macOS VideoToolbox transcode fixes (`9c9ccc56e`,
  `64de3579a`; a server on a Mac only), a Jellyfin-compat HEAD redirect (`beddc0642`), trickplay speed (`c45632962`; its
  contract change is a worker-protocol field), and catalog, progress, box set, single-library, On Deck, web library
  picker, autoscan, scanner and test work.

### 2026-12-30

One act item: both TV apps trim the sign-in name and label it "Username or email"; Bale sends the name as typed.
The server starts quick-start (low-latency HLS) live sessions for players that ask, and reports a release version in
`server_version`; both are contract changes Bale doesn't use yet. The rest is Android TV frame-time work, tvOS grid
paging, iPhone and iPad Live TV fixes, and server scanner, metadata and release work.

#### silo-android (`10ae3b214a85..52fe3b9fa306`, 17 commits, 1 act, 0 later, 2 consider, 14 none)

- `177065b35` act: the sign-in field reads "Username or email" (the server takes either) and the name is trimmed
  before the login and the empty check (stated reason: a pasted email with a space around it was refused). tvOS
  already trims (`LoginViewModel.swift`). Bale checks for an empty name after trimming but sends it as typed
  (`account_calls/sign_in.rs`) and its hint says "Username" (`sign_in_page/show.rs`).
- `63b9ee4f7` consider: a back arrow on the device sign-in page opened from Settings (a phone page with no visible
  way back; Bale's Back button already leaves it).
- `d7f1fa1ae` consider: the For You load error is centred like the other tabs (phone).
- None for Bale: TV frame-time work (one description per card, labels and badges drawn without separate elements,
  rows moved without rebuilding cards, hero prepared before focus moves, hero backdrops at drawn size, closed menus not
  drawn, ahead-of-time compiled libraries, a benchmark script, no stutter when artwork loads after a pause; `e0212e660`,
  `a176a3b68`, `b05c319af`, `dcc4b2048`, `26a2c314b`, `db8cb3e2c`, `f54412255`, `7db484783`, `855514af7`); the
  keyboard's Next moving to the password (`52fe3b9fa`; Bale's username Submit already moves there,
  `sign_in_page.rs`); the request step track naming the current step (`df9c1e7f5`; Bale's request detail has no step
  track and already says "Queued for download", `request_presentation.rs`); the sleep timer preset check, the
  transcription count after a failed job and the diagnostics capture row (`d356915a6`, `d4256f028`, `c52798d93`;
  Bale has none of them).

#### silo-apple (`3f6c57a62ed8..f95b28e73f3f`, 6 commits, 0 act, 0 later, 0 deviation, 6 none)

- None for Bale: a move between Wi-Fi and mobile data keeps the playing original when it fits the new connection's
  limits and starts a new throughput window (`f95b28e7`; Bale has no quality limit per connection type, the transport
  only labels speed results, `connection_settings.rs`); tvOS catalog grid paging pauses (`87be8a02`); Live TV on
  iPhone, iPad and Mac (profile button, subtitles button taps, guide filter by program type; `f27683a5`, `4401aa45`,
  `4ed07963`); the Picture in Picture icon flash (`23c1b203`).

#### silo-server (`99a7e168d6c2..878cd81c9c73`, 33 commits, 0 act, 2 later, 0 consider, 31 none)

- `b15782584` later (held, contract): quick-start live sessions: `live_quick_start` on the TV capabilities,
  `client_capabilities.quick_start` and the session's `quick_start`, `wait_seconds` on `getTVLiveSession`, and
  `_HLS_msn`/`_HLS_part` blocking playlist reloads (LL-HLS parts for H.264 and converted channels; a server without
  the capability refuses the fields with 422). Copied H.264 channels replace pictures with lost packets until the next
  keyframe so the sound goes on. Extends the held Live TV line.
- `962f0f1ba` later (contract): versioned server releases; `server_version` now carries the release version
  (`0.24.0`, `1.0.0-beta.1`, `1.0.0-rc.1`) for a release build, else the short revision (description only). Bale
  reads it for the log only and accepts those forms (`server_probe.rs`). Regenerate and check.
- None for Bale: playlist channels that redirect from https to http (`74f0d5376`, server side), unmarked HE-AAC tracks
  no longer stored as AAC-LC at half rate, with a migration that probes such files again (`9e304b1e2`; Bale reads the
  corrected track details), release notes, and scanner, metadata, artwork, notification, collection, people and
  database performance.

### 2026-12-29

No act items. Live TV on tvOS and the server now plays channels directly from the source's stream (`live_direct`),
and tvOS drops its small Live player; both extend the held Live TV line. The server turns Watch Companion on from admin
settings and renames it Understory there (held). Roku stops sending a playback sample alone as the start estimate;
Apple and Android still do, as Bale does (held). The rest is admin, web and scanner work.

#### silo-android (`3e549e2c1e3b..10ae3b214a85`, 1 commit, 0 act, 0 later, 0 consider, 1 none)

- None for Bale: Home rows remember their focused card by key so Up moves one row and Down returns to it (`10ae3b214`).
  It replaces Compose's `focusRestorer`; Bale's focus router already enters a row on its remembered card
  (`behavior-spec.md` PM-Home-1).

#### silo-apple (`8c755682b95e..3f6c57a62ed8`, 6 commits, 0 act, 4 later, 0 deviation, 2 none)

- `2dc79efa`, `f320ce1d`, `cf8367ff` later (held): Live TV channels play straight from the source's stream in Aether
  on a server with `live_direct` (rewind kept on the device, back to a playlist when a stream shows no picture or keeps
  breaking, HDR10/HLG matched to the TV, HEVC declared so the server no longer converts it), 4K H.264 channels on the
  4K HEVC decode route, and a plain filter panel on older Apple TVs (its glass dropped frames beside a 4K channel).
  Extends the held Live TV line.
- `3f6c57a6` later (held): Back, Close and the player's Guide button end the channel on Apple TV; the small player on
  the Live page is gone (its docked and guide states, On Now's three columns, the playing marks). Stated reason: none
  beyond simplifying; iPhone, iPad and Mac keep theirs. Focus returns to the last channel. Extends the held Live TV
  line (it replaces "Back to the small player", `8c755682`).
- None for Bale: tvOS rendering performance (lazy grid rows, artwork decode budget, `0a90e4e7`) and tvOS 26 focus
  fixes when Home rows come and go (`970bfb02`).

#### silo-roku (`8e1370f4c94f..4ced8ec309c5`, 4 commits, 0 act, 1 later, 1 consider, 2 none)

- `bbb038a` later (held): an initial Auto start sends `bandwidth_estimate_kbps` (source `probe`) only with a current
  speed test for this device, server and network; a playback sample alone is left out, since it can reflect the
  stream's pace. Roku's own doc notes Apple and Android still send the sample. Bale sends the higher of the two
  (`connection_speed/reading.rs`). Waits until Apple or Android does the same.
- `4ced8ec` consider: Home reads the layout with up to four rows included (2 MiB response budget), then each row
  near focus by itself, and keeps loaded rows and focus through a refresh or a failed read. Apple and Android read
  the aggregate sections, as Bale does.
- None for Bale: an Auto lowering names `observed_rebuffer` only when segments arrived slowly (`a75771a`; Bale already
  sends it only with a measured figure below the plan's rate, `buffering.rs`), and translated row titles from
  `home.recipe.*.name` keys (`c960026`; Bale has no app language).

#### silo-server (`eed1fe42edc3..99a7e168d6c2`, 50 commits, 0 act, 13 later, 0 consider, 37 none)

- `f7b90e59c` later (held, contract): live channels passed on as their own transport stream (`live_direct`, session
  `delivery` `hls`/`direct`, `playback`, `start_buffer_ms`, `startup_ms`). Extends the held Live TV line.
- `7bf76ef38`, `f6d53bfbe`, `c6531befd`, `f73154db9`, `56b27427b`, `0a3721bc1`, `76cad0daa` later (held): Watch
  Companion turned on from admin settings and renamed Understory there (descriptions change), a separate AI model for
  it, clearer and faster recaps (with a wait and arrival animation on web), one shared compression worker, and English
  PGS picture subtitles read for it. Extends the held Watch Companion line.
- `9accb3437`, `c728345bc`, `f7e667ed3`, `a88e8f17f` later (contract): `host_gpus` (`HostGPU`) in first-run setup,
  `GET /api/v2/libraries/unlinked-episode-files` with its capability flag, watch-history hiding extended to
  audiobooks, manga and podcasts (missing targets skipped; stated reason: a ticked audiobook stayed in history), and
  ebook progress times up to 2 minutes ahead accepted. Bale calls none of them. Regenerate and check.
- `5508fa163` later (held): web no longer shows the English "Episode N" for untitled episodes. Extends the held
  Untitled episodes line.
- None for Bale: the web player's audio track and version fixes (`35e2e57a9` sends a browser the original only when
  the planned track is the default and the first; for platform `web` only), web disk buffering, IPv6 link-local
  clients counted as local, the PGS track-number backfill, scanner, subtitle-file matching, recommendations ranking,
  webhook sync, shuffle, downloads, backup, notifications, reader, mail, Watch Party, Jellyfin compatibility,
  database and scan performance, and tests.

### 2026-12-28

No act items. Most of the upstream work is Live TV on tvOS and the server, and Silo Direct's slow path on both TV
apps (both held). Two Android playback fixes are worth a console check on Bale: Dolby Vision in MPEG-TS, and laced
ALAC in Matroska. Also: a check of the library collection page on return from a title, admin-only contract changes,
and the server dropping its English "Episode N" placeholder title on web.

#### silo-android (`8041c26c4137..3e549e2c1e3b`, 6 commits, 0 act, 3 later, 0 consider, 3 none)

- `9e22e6cc8` later (check): Media3's TS extractor skips Dolby Vision video in private PES while the audio plays on,
  so no decoder-error fallback runs. Android withdraws the TS containers from its claim for a Dolby Vision TS file, and
  the server repackages it for HLS. Bale claims `ts`/`mpegts`/`m2ts` (`evidence.rs`). Check that a Dolby Vision MPEG-TS
  shows its picture on Bale's direct route (passed through or base layer only, per `decoder-policy.md`).
- `26da2ea4b` later (check): ALAC in Matroska without DefaultDuration: Media3 stamped every laced packet at the block
  time, so the audio clock jumped back and video dropped frames; Android spaces them by the ALAC frame length. Check
  such a file on Bale's FFmpeg route.
- `3e549e2c1` later (held): Silo Direct's `udp_slow` replan waits while 15 s or more (or the rest of the title) is
  buffered, and a replan meanwhile takes the order's transport and HTTP/1.1. Extends the Silo Direct line.
- None for Bale: the decoder-recovery subtitle fix (`4fbc10adc`) is a Media3 selection window; Bale's failure replan
  keeps the plan's tracks (`player_session/replan_body.rs`). Phone remote: VPN address fallback and series poster (2).

#### silo-apple (`aa47fe50908d..8c755682b95e`, 9 commits, 0 act, 7 later, 0 deviation, 2 none)

- `44c5b97f` later (check, held): a library collection keeps the pages already loaded when a title closes (an explicit
  refresh re-reads all of them, a server that keeps refusing cursors ends the read). Check Bale's collection page on
  return from a title. Pin to Home moves into the three-dot menu: extends the held collection pinning line. Consider:
  collection pages open on the detail hero with description and artwork.
- `0d89b9fd`, `d145899f` later (held): a stalling Direct play moves to the regular path once (before lowering quality,
  remembered per network for a day), and a `udp_slow` verdict plays on from the buffer until less than 15 s remain, as
  Android. Extends the Silo Direct line.
- `14e9931d`, `b54178b4`, `753c7e03`, `8c755682` later (held): Live TV: scheduled channels play a version the device
  can play (position follows the version; the card names the next program), a virtual channel's logo over its picture
  (60% in HDR, a device setting, the switch saved per profile), logo tiles without initials behind them, and Back from
  the channel list to the small player. Extends the held Live TV line.
- None for Bale: the iPhone remote's series poster and a macOS Debug build setting.

#### silo-server (`f515befee314..eed1fe42edc3`, 56 commits, 0 act, 9 later, 1 consider, 46 none)

- `44e2fde25`, `d4e301550` later (held): Live TV: a schedule rule may skip 4K-only programs or play only those with 4K
  (`versions` on `AdminTVScheduleRule`, contract), and guide refreshes cut expired programs. Extends the held Live TV
  line.
- `8bce1d639`, `d5b08d2bc` later (held): Watch Companion: recaps from subtitles in languages that translate well when
  English is missing (description change on `getWatchDialogueLines`), and invalid questions and recap times refused.
  Extends the held Watch Companion line.
- `a51d6e6f5`, `286540aae`, `289515eda`, `6d2bbd785` later (contract, admin): `failure_reason` on a storage migration
  result, `max_runtime_ms` and `stop_reason` on task executions, `lock_changes`/`lock_fields`/`unlock_fields` on
  metadata edits (stated reason: two editors' lock changes overwrote each other), and a 409 on deleting an access group
  that a live invitation uses (stated reason: accepting the invitation then created the account in the default group).
  Bale calls none of them. Regenerate and check.
- `f123f695e` later (held): the server stores "Episode N" as the title of an episode its provider left untitled; web now
  shows the episode code instead. Neither TV app does this yet; Bale shows the stored title.
- `631f5b11c` consider: web shows long default Home row titles in full in its row editor.
- None for Bale: web fixes, database, catalog and scanner performance, edition tags in file names (Bale reads
  the server's edition key and name), the Recently Added series poster (Bale already reads `poster_is_episode_still`),
  Trending by completed plays, rescheduled air dates, WMV3 frame rates, subtitle storage, telemetry, docs, tests and
  translations.

### 2026-12-27

One act item, from Android TV: it now claims the Dolby Vision Profile 10 base-layer fallback, the condition the held
line waited for. The rest is Live TV work on tvOS and the server (held), Silo Wrapped on the web, a wider playback
speed list and Shuffle on a collection row's page on Android TV (both wait on Bale building them), and a check of HDR
PGS subtitles whose white is encoded as gray.

#### silo-android (`ba1894e00ef6..8041c26c4137`, 19 commits, 1 act, 4 later, 4 consider, 10 none)

- `649fe4ae3` act: Android TV claims `client_dv10_base_layer_fallback_v1` with a 10-bit hardware AV1 decoder and an
  output for the base range, opens that decoder for the plans the server returns, and refuses a Profile 10 plan whose
  AV1 metadata contradicts it. Bale claims only the Profile 8 one (`PlaybackStartBuilder.cs`). See Open items.
- `4286d6231` later (held): the TV player offers 0.5x to 3x (was 0.75x to 2x), as phone and web, and shows a saved speed
  between two steps as the checked one. Bale has no playback speed.
- `eaa85ebca` later (held): a collection row's full page offers Shuffle (Apple `eacb13fa` since 2026-12-26), dropped
  when the row is gone. Extends the held Shuffle line.
- `3dd1edd61` later (check): some HDR discs encode white PGS letters as mid-gray; Android TV raises neutral captions
  with an opaque midtone peak to white (gain at most 2x, colour and dark art untouched). Check how such a disc's PGS
  looks on Bale's HDR output (`PlayerPage.PgsSubtitles.cs`).
- `c86657877` later (held): direct TrueHD passthrough primed at start and rapid skips combined before HDMI reopens.
  Extends the held Direct HD Audio Passthrough line.
- `af5ae4681` consider: Delete profile asks as Apple TV does: the question, what is lost, then Cancel and a red Delete
  profile side by side on glass, focus on Cancel.
- `8041c26c4` consider: phone and TV Search on glass, request results grouped (Bale's Search has no request results).
- `53438d3df` consider: card badge letters spaced evenly.
- `0aab33d26` consider: Calendar keeps episode details directly under short titles (Apple `aa47fe50` the same).
- None for Bale: the For You row header no longer a See all link (`71d737f5e`; Bale's headers take no focus), request
  results matched to the Search filter (`86c0b9b7a`; Bale shows none), phone remote and detail fixes (3), badge, backdrop
  and Home drawing performance (5), baseline profile for sideloads.

#### silo-apple (`11d575d9d4ae..aa47fe50908d`, 12 commits, 0 act, 4 later, 1 consider, 7 none)

- `c52cfe4f`, `a346f571`, `0cdb4cea`, `92078d3a` later (held): Live TV on Apple TV: no program pictures in guide cells,
  the next virtual channel program prepared ahead, display matching per channel run (rate and range in one request,
  kept at the starting mode between channels; a setting controls it), channel switches that release their stream
  before retuning, and the Live tab shown or hidden as soon as channel access changes. Extends the held Live TV line.
- `aa47fe50` consider: Calendar keeps details under short titles and aligns poster tops.
- None for Bale: AirPlay (3), the iPhone rating line and Remote sheet Up Next panel (2), backdrop request sizes (the
  Apple TV 4K hero asks for the same size as before) and tests.

#### silo-server (`189807ced97a..f515befee314`, 19 commits, 0 act, 4 later, 15 none)

- `f515befee` later (contract): Silo Wrapped on web: `GET /api/v2/history/wrapped`, its capabilities and invitation
  routes, an admin invitation route and the `Wrapped*` schemas. No TV app shows it. Regenerate and check.
- `c682ea51c`, `92cd5fdaf` later (held, contract): a scheduled channel plays a version the device can play (a version of
  the same edition within 5 s of the file's length, `start_position` shifted so both end together; descriptions of
  `origin` and the tune answer), and Live is hidden from profiles with no channels. Extends the held Live TV line.
- `0c269ec78` later (held): Catch Me Up answers `empty` with reason `no_subtitles` instead of failing (outside the
  generated list). Extends the held Watch Companion line.
- None for Bale: web and admin Live TV pages (2), memory and performance work (scanner, intro markers, recommendations,
  naming, Dolby Vision conversion; 8), keyframes kept in planned MPEG-TS copies with malformed SEI (server-side), title
  search with three-letter words, Hebrew and Arabic subtitle full stops on web, dialogue reading after FFmpeg copies,
  and translations.

### 2026-12-26

One act item, from tvOS: the player's end notice now follows the server's `reason` (administrator, no progress, or
just "ended"), which meets the held no-progress line's condition. The headline upstream is Live TV, on the server and
tvOS (Android TV not yet), held until the owner decides to build it. The rest is collection Shuffle, settings focus
fixes and a Watch Companion question route.

#### silo-apple (`8f4b31ce8192..11d575d9d4ae`, 12 commits, 1 act, 3 later, 1 deviation, 1 consider, 6 none)

- `3e502b4c` act: besides translations, the player reads the 410 `playback_session_ended` `reason`: `admin` gives the
  administrator notice, `no_progress` a no-progress notice, none or an unknown reason "This playback session ended.
  Start playing again.". Bale shows the administrator notice for every end (`PlaybackServerEnd.cs` `FromType`). Needs
  `Problem.reason` (server `67ad8a0a5`, not yet generated). See Open items. The translation part is later (Bale has no
  app language yet).
- `39fedb94` later (held): Live TV on Apple TV, gated by `GET /api/v2/tv/capabilities` (409 `capability_disabled` hides
  it): a Live TV tab with On Now and Guide (All, Favorites, Collections; Earlier, Now, Later), a channel-by-time grid
  with a docked player, Select tunes, Play/Pause goes back to the playing channel, long press offers Watch, Details and
  favorite, search over channels and programs, On Now rails on Home. Playback opens `POST /api/v2/tv/channels/{id}/session`
  with heartbeats and plays the live HLS master; pause is capped at the timeshift window (30 min without one). Bale has
  none; held until the owner decides.
- `eacb13fa` later (held): a collection row's full page offers Shuffle. Bale has no Shuffle yet; extends the held Shuffle
  line.
- `ab153413` later: settings fixes: profile-setting writes name the account they belong to (metadata language; Bale
  has none), Discard and Try Again for a held poster size (Bale has no poster size), Show Advisory Age re-read on
  foreground, focus kept on the next row in Allowed Titles (extends the Profile editor limits item), and Back from a
  page opened from Settings keeps the pane instead of resetting to General (check on the console).
- `20cbd7d6` deviation: a personal collection shows from its first page and a failed later page retries by itself at
  5, 10, 20 s then every 30 s. Bale already pages collection grids (`grid_list.rs`) and keeps the Retry row (PM-Grid-2).
- `fae8f709` consider: badge ink and text shadow kept readable on light accents (Bale's Vibrant ink picks by contrast,
  `badges.rs`). Its Customize Home fixes don't apply: Bale reads the editor once per visit and saves on leaving.
- None for Bale: iPhone backdrop decoding (`0ae349b5`), SwiftUI grid identity (`82b18f83`), faster date parsing
  (`ad85a75f`), unused code (`e9c22926`), docs (`21d83bd0`) and tests (`11d575d9`).

#### silo-server (`893e2b9f92d0..189807ced97a`, 36 commits, 0 act, 8 later, 28 none)

- `8050e7785` later (held, contract): Live TV guide and playback for library, tuner and playlist channels: 30 routes
  under `/api/v2/tv` (capabilities, channels, guide, on-now, programs, tune, live sessions and heartbeat, favorites,
  hidden collections, home rows, groups, logos, live HLS), 74 admin routes, a `tv` realtime channel, and the optional
  `origin` (`library`, `tv`) on `PlaybackStartBody`, which changes no plan. Library starts now also count live streams,
  so they can be refused with `stream_limit_reached`. Bale sends no `origin`. Regenerate and check; Live TV is held
  with Apple `39fedb94`. `b7c672a9d`, `fafe3c07c` (descriptions only), `189807ced` are its fixes.
- `cd3a4e46d` later (held, contract): Watch Companion's story-so-far question from the player
  (`POST /api/v2/watch/{id}/companion/ask`, optional `ask` on `WatchCompanionCapability`). No TV app calls it; extends
  the held Watch Companion line.
- `fb5683fed` later (check): removed movies and series keep their History metadata; reading such a title by id needs
  the viewer's own History entry, and progress uploads are checked against the profile's catalog access. Check that
  Bale opens one from History without an error (`title_calls.rs`).
- `946a44ec2`, `8007b626d` later (contract): download transfers held to account limits (429 description reworded) and
  an admin media-transfer list. Bale calls no download route; description and admin changes only.
- None for Bale: jellycompat (6), web (4), performance work on catalog, recommendations, admin history and Upcoming
  (4), metadata, backup, storage and search fixes (6), download preparation, docs, CI and tests, and two refactors
  (`silo.yaml` no longer imported, SQLite-to-Postgres import dropped). No commit changes the playback decision code.

### 2026-12-25

Four act items, all from Android TV: its profile editor now has the limits Bale's lacks (tvOS added them on
2026-12-19), the language lists offer regional variants, the remote's Play key starts the focused card, and title pages
get the star rating again, which ends the hold on that item. The server keeps one resume point for split movies and
episodes (no official app claims it yet), lets a start that lost its database be sent again after `Retry-After`, and
adds Silo Control groups and Watch Companion (AI recaps). Roku and Apple are Silo Control work and checks.

#### silo-android (`8e22ef128347..ba1894e00ef6`, 197 commits, 7 act, 95 later, 2 deviation, 5 consider, 88 none)

- `5bcbec96b`, `46a8f1b36`, `b9e211592`, `3f38275f9` act: Android TV's profile editor gains what tvOS's has: Child
  Profile off and on keeps each mode's limits, a maximum playback quality, a maximum advisory age with "require an age",
  and an Allowed titles page for single titles above a profile's limit. Bale's `with_child` (`profile_form.rs`) resets
  the limits when Child Profile goes off, and `ProfileAccessLimits` has none of the other rows. Extends Open items'
  Profile editor limits.
- `2d86ddd4d` act: the audio and subtitle language lists offer the whole catalog, regional and script variants included
  (pt-BR, zh-Hans), and automatic subtitles and a series' remembered subtitle prefer the exact variant within the same
  track class; Chinese regions count as the script they write. Bale leaves regional tags out "as on Android"
  (`SettingsLanguages.cs`). See Open items.
- `ee90a3e0c` act: Play or Play/Pause on a focused movie, episode or audiobook card starts it where it was left off
  (a series, box set or collection ignores it); grids leave the position to the player, as on Apple TV, and key
  repeats don't count as a new press. Bale's shell maps no Play key (`ShellPage.RustKeys.cs`). See Open items.
- `ea19b7441` act: movies and series can be rated on the TV title page again (`TvRatingActionButton.kt`). That meets
  the held Star rating line's condition (Apple `c4cbdeb4`); Bale has no rating action. See Open items.
- `1d4fe2a20`, `feff64390` later (check): MKV and MP4 films start without waiting for the seek index or the whole index.
  Check Bale's start time on a large MKV and MP4.
- `2e2528c66`, `e400a0b27`, `3eb178974`, `cf4db12d0`, `22accfd38`, `de4a303d5`, `fe15763d4` later (check): subtitles: the
  old track leaves while a chosen one loads, the preferred language lists first in both players and title pages,
  italics, bold and authored colours in text subtitles, long and bracketed titles, ASS drawn in the video's attached
  fonts (extends the attached-fonts check).
- `b7803e88a`, `5537929b1`, `d67a2da83`, `2abaf2f24` later (check): Android TV now has a Home Sections editor (add,
  delete, move and reset rows, a moved row kept in view and focused, New Releases First and Hide Watched switches,
  collection pinning). Bale has Customize Home (`native/bale-app/src/home_sections_page.rs`); compare the two. `9368c9535`,
  `39de4d84a`, `b8e93d2c4` are the phone's.
- `569c4123c`, `b8d246b27`, `b5d77bd71` later (held): the TV's Silo Control receiver (remote control, phone-remote
  menus, cast identity). Extends the held Silo Control receiver item.
- `7ec4a878e` later (held): the player says when an administrator pauses, resumes or messages playback. Extends the
  held Control socket item.
- `80bf6dc16`, `3bd137115`, `3141deb5a`, `c9505ace9`, `740d47e48`, `7c02f5e31`, `88438a02a`, `3d141de31`, `4117bffb9`,
  `870f79fdb`, `a5a2aec16`, `6e20f7094`, `c485bc07b` later (held): audiobook fixes (paused book, chapter list,
  finished book, sleep timer, time left, media controls, remote scrub, streamed listening). Extends the held Audiobook
  player item.
- `7d086a7e7`, `ffcb38190`, `f3d8edacf`, `af994ebc0`, `cc110ab4e` later (held): Watch Party picker rows, episode choice,
  return to the lobby, a host's title change, title availability. Extends the held Watch Party item.
- `64d4914f3` later (held): a profile is asked again after Silo was ended in the background. Extends the held Profile
  Selection After 1 Hour / After 12 Hours item (Apple `52d71443` did the same).
- `79f1c8756`, `f26864774`, `d381d5dd1` later (held): regional languages in subtitle search and AI subtitles, AI
  subtitles shown while they are made, transcription without translation. Extends the held Subtitle search item; Bale
  has no AI subtitles.
- `82251ebba`, `5f4997576` later: description translation over 45 s and Translate for episode descriptions. Bale has
  no description translation (Future improvements).
- `9aec488ef`, `b3e18f8f2` later: a second subtitle track above the first, and add a title to a collection from More.
  Bale has neither.
- `30df07dbf` later: a new server's sign-in returns to the open account. For the several-accounts work.
- Other later (check) items, for a pass over the player and title pages: player edge cases (Back during the first
  load or in Up Next, Up Next when the next episode fails or has nothing to play, a skip during a stream swap, a stream
  that stops early, chapter marks, a local trailer ending: `e9fc0ced6`, `22297555f`, `0c5e1df45`, `30a0805e5`,
  `33d262ebd`, `f0342494e`, `080e2ac62`, `b9e540819`, `958a73c56`; `1fd28c188` touches the shared episode-range model,
  multi-episode files), the Info panel and Media Info (`5fd1426e4`, `944f1ed1a`), playback stats naming the route and
  reason (`ea90baa38`), Play on the first press after an outside pause (`745c456cb`), the lock screen's timeline
  (`d89ce6eba`), 17 title-page, Home and card fixes (`929ca75a2` and others: featured-row title link and Explore all,
  season load errors with Retry, return to the opened card, per-profile version and track picks), and settings and
  profile fixes (`d627c97e8` and 14 others: unsaved settings kept, Delete profile starts on Cancel, the PIN shown as
  dots so the room can't read it, Manage Profiles locks again, Change account and Sign out when profiles fail to load).
  Left in Settings always leaves a row because it is also the way back (`7711de155`, `11c10d729`); Bale's spec decides
  its rows.
- `247fac6bf` deviation: a quick skip applies at once, not 200 ms after the press. Bale's tap skips on release (player
  controller map, `docs/deviations.md`).
- `900b1d36a` deviation: series years on cards. Bale's cards show the title only (`docs/deviations.md`).
- `70bba1057` consider: the TV player's look matched to iOS and tvOS.
- `703fb968f` consider: the player's menus get a round shadow.
- `b75530109` consider: a library's Sort, Filter and Shuffle row sits below the top menu.
- `09b2b127b` consider: settings labels stay readable beside their values.
- `0fe308ec5` consider: the TV layout reads from the right in Arabic and Hebrew.
- None for Bale: For You card actions (`0f84d7325`; Bale's For You menu has watched, Favorites and Watchlist,
  `CardMenu.ForFlags`), the Calendar filter kept after a restart (`c689989cf`; `AppSettings.CalendarFilter`), Retry and
  Go Back on a failed start (`2f9c86037`; `PlayerPage.xaml.cs` `OnRetryClick`), SDH from the server flag, last profile
  focused, Calendar refresh on return, DV labels, Skip Credits, cancellable connect, session renewal on 404, rows
  named in English only, 35 phone-only commits, 19 download commits (the TV app has none), builds and dependencies.

#### silo-apple (`70858e763aa9..8f4b31ce8192`, 18 commits, 0 act, 5 later, 2 consider, 11 none)

- `5cceb8c5` later (check): tvOS keeps the two newest hero backdrops through a playback start, decoded at 1.6x, for a
  3 GB Apple TV. Bale releases cached UI art at each playback start on purpose (`UiResidency.EnterPlayback`) so the 4K
  decoder has room in the shared pool; measure a return from a film before copying a retention rule
  (`docs/resource-budget.md`).
- `2aa3b555` later (check): the startup spinner stays until the picture shows. Bale hides it once the player clock
  moves while Playing (`PlayerPage.Media.cs` `UpdatePlaybackState`), so a picture still blank through an HDMI mode
  switch could show none; check on the console.
- `763a681f` later (held): the TV side of Silo Control groups: a joining TV follows the command its start was written
  for, declines a start its page would hide, and times the start to the server's clock. Extends the held Silo Control
  receiver item.
- `18b0aa5c` later (held): Settings › General lists the titles marked Not Interested, each with the mark that clears
  it. Extends the held Not interested item.
- `8f4b31ce` later (held): a subtitle found during Silo Direct playback needs a new plan that selects it (the Direct
  gateway serves only its plan's subtitle URLs). Extends the held Subtitle search item.
- `ce315008` consider: the focused timeline drawn thicker and the played part dimmed (the focus rules already match,
  OV-3 and PM-Settings-5).
- `47b26b69` consider: the sign-in field reads "Username or email" (the server takes either); Bale's reads "Username".
- None for Bale: iPhone, iPad and Mac work (Duo fold, player panel, phone remote picker and follow, metadata locks),
  the Devices picker's focus close, Watchlist Sort and Filter (Bale's lists have both), a debug automation script, the
  AetherEngine pin (`9e5cf244`), and no Up Next for a local extra (`ef63b056`; Bale loads one only for episodes).

#### silo-roku (`65b16fb45966..8e1370f4c94f`, 2 commits, 1 later, 1 none)

- `8e1370f` later (held): Silo Control receiver: incoming playback shown above the screen until its first frame, moves
  and groups of screens on one profile (seek landings measured, Play and Pause from the Roku's own remote shared with
  the group, skips offered rather than taken in a group), `context_actions_v1` and `command_receipt_v1`, the
  `handoff_approved` wakeup, a failed start answered in time. Extends the held Silo Control receiver item.
- None for Bale: `67373be` (the CJK caption painter observed the player once more at every position report, slowing
  the app until Roku ended it; Roku-only).

#### silo-server (`c90f6599d1ff..893e2b9f92d0`, 105 commits, 0 act, 15 later, 90 none)

- `1f2c626d9` later (check, contract): split movies (CD1/CD2) and split episodes keep one resume point for the whole
  title. Clients that list `multipart_item_timeline_v1` leave out `start_position` and the server picks the part; only
  the last part marks the title watched; positions are converted for older clients. No official app claims it yet,
  Bale neither; check that a split film played from Bale still saves progress. Its `allow_alternate_versions`
  description changes: regenerate and check.
- `94a0a8bc3` later (check): a start that loses the database answers 503 `dependency_unavailable` with `Retry-After`,
  stores no failure, and the doc says to send the same body again. Bale sends a start once
  (`playback_calls/session.rs`), so such a start fails the attempt.
- `a287ac1c6` later (check): after an audio switch on an encoded stream the new track starts at the segment start and
  the old segments are deleted; check against `docs/playback/audio-switch.md`.
- `391829952` later (check): an HLS playlist over 128 MiB or a query over 16 KiB gets 400 `malformed_request`; check
  that Bale's HLS reader (`hls.rs`) fails cleanly without a retry.
- `670bf7206` later (check): a server collection can hide each viewer's watched titles, so counts and pages differ per
  viewer; check a hide-watched collection.
- `b7391c9e7` later (check): a running show's next episodes reach the Calendar before their files arrive; check the
  Calendar for an upcoming episode without a file.
- `2ffd89e54`, `88b6039c9` later (check): with `metadata.saved_languages` set (default empty), viewers get titles and
  provider descriptions in their language, in the ordinary fields; check title, search and Detail.
- `e6c0f95c7`, `7e2977511` later (check): untagged non-UTF-8 subtitle text is decoded as Windows-1255 or Windows-1252,
  and the web player decodes character references in cue text (`&amp;`, `&#39;`); a grep of Bale's subtitle code finds
  no such decoding. Check both on the console.
- `671881ad3` later (contract): `name_prefix` with `q` now filters the search; Bale never sends both
  (`grid_calls/source.rs`). Description text only: regenerate and check.
- `0677115a7`, `01ba64927`, `c5980c44e` later (held): Silo Control is always on with Redis; a title can start on another
  phone or tablet; playback and control groups of screens move on one profile. Extends the held Silo Control receiver
  item.
- `893e2b9f9` later (held): Watch Companion (AI recaps and dialogue lines, consent from the library's
  `dialogue_processing_enabled`). Routes outside Bale's generated list; held until an official TV app shows it.
- None for Bale: CI, builds and tests; web and admin-web changes; admin-only Silo Direct (`9737a20f7`, `00357d6d4`);
  jellycompat, audiobooks, backup, metrics, scanner, metadata, sections and markers work with no contract change; HLS
  and subtitle-switch fixes Bale needs no change for (`e8ac3d711`, `74c524974`, `aa4a571bf` and others).

### 2026-12-23

Two act items, both from Android's shared title-page and player code: Details names crew by whole job and writes
episode air dates in full, and audio track titles drop codec words as whole words only. The server now signs farm
profile pictures (all three apps follow; Bale passes the link through, so the Farm avatars item gains the signed catalog
field) and turns direct connections on by default (planned only when a start asks for it; Bale doesn't). The rest of the
server's 84 commits are memory, database and scanner work.

#### silo-android (`d3962e4fc6a4..8e22ef128347`, 28 commits, 2 act, 8 later, 1 deviation, 17 none)

- `b3257889c` act: the TV and phone Details rows now come from shared `DetailFacts.kt`. Director and the writer rows match
  the whole job (an "Art Director" or "Director of Photography" is no director; Writer when a job is exactly
  "Screenplay", else Written by; up to three names), where TV matched substrings before; an episode's Aired date is
  written out in full like Released. Bale matches substrings (`DetailSections.cs` `Credits`) and writes Aired as
  "MMM d, yyyy". See Open items.
- `58b45d7a0` act: audio track titles keep their own words and drop codec, channel, bit-rate, sample-rate and language
  words as whole words ("TrueHD Atmos 7.1" reads "Atmos", "Commentary (AC-3)" reads "Commentary", "Commentary by
  Isaac" stays; JOC reads Atmos; release names and "Track 2" give none); it follows Apple's `TrackLabels.audioTitle`.
  Bale's `useful_audio_title` (`track_labels.rs`) drops the whole title when a codec term appears anywhere in it, so
  all three examples lose their title. See Open items.
- `98a68af9f` later (check): a quick trip to Home that ends before the player closes now plays the film on unless the
  viewer had paused it. Bale stops the player on suspend and offers Retry (`App.xaml.cs`); check what a Guide or Home
  press and return does on the console.
- `58994f738` later: on the phone series page Watched marks the shown episode, a later episode of a multi-episode file
  writes to the row that holds the file's watch state, and a second change waits for the first. Bale's Watched actions
  are named More entries already; the write-target rule extends the multi-episode files item. Bale drops a second change
  while a write runs (`title_page/writes.rs`) where Android queues it.
- `99373c2ca` later (check): a resumed remote Matroska file opens its own HTTP/1.1 connections for the parallel range
  reader (OkHttp shares none with the HTTP/2 ones opened ahead). Extends the remote Direct Play throughput check.
- `221c53deb` later: the silo-direct bundle is a release now (0.1.1, a 32-bit crash fix). Extends the Silo Direct item.
- `5b95c7859` later: farm pictures load through the signed links (server `fd27a07ba`), and avatar choices wait for the
  server's list. Extends the Farm avatars item.
- `55030d21e`, `a77f8036e`, `45cbd4dab` later (held): an audiobook resumes from the newest place (not the page's), a
  finished book offers Resume on a second listen, Next Chapter in the last chapter no longer jumps back. Extends the
  held Audiobook player item.
- `8d4f43590` deviation: TV Calendar moves focus to the nearest scheduled day; Bale keeps its Calendar focus rule
  (`docs/deviations.md`).
- None for Bale: the Next Up countdown stopping when Auto-play is turned off (`c33202324`; `playback_up_next.rs`
  already does), per-person tabs (`a2de852cc`; Bale builds a new shell per profile), For You tab picks, Down from the
  password field, Android 15 Back in dialogs, launcher Continue Watching, slow-box subtitle reads, phone-only fixes
  (posters, PiP, series page, Find trailers, pairing, push), translations and tests.

#### silo-apple (`f3337d0def9d..70858e763aa9`, 9 commits, 0 act, 3 later, 6 none)

- `5f3eec9b` later: profile tiles and the editor load the catalog's signed `image_url` (accepted only under the
  server's own `/api/v2/profile-avatars/{id}.` path, else the old `url`) and show the initial while a picture fails.
  Extends the Farm avatars item.
- `4f191290` later (check): the font bundle is registered for every embedded ASS track the player binds, not only the
  one picked at the start, so a track switched to mid-play keeps its authored fonts. Bale passes the picked track's
  `FontBundle` per subtitle source (`PlaybackSubtitles.cs`); check a mid-play switch to another embedded ASS track on
  the console.
- `52d71443` later (held): with Profile Selection After 1 Hour or After 12 Hours, the time someone left survives the
  app being ended in the background, so a protected profile no longer reopens without its PIN. Bale offers only
  Automatic and Every Time (`ProfileLaunch.cs`).
- None for Bale: a failed request no longer marks the server unreachable until a health check within 5 s agrees, and a
  refresh after recovery rests 30 s (`e2c772a3`; Bale's verdict comes from its own periodic probe,
  `ServerReachabilityMonitor.cs`, not from failed requests); Back from Up Next no longer shows the tvOS controls
  (`31ab5756`; Bale's `DismissUpNext` shows none); "No new trailers found" (`a7cfb253`; Bale has no Find Trailers);
  the menu's profile and account switcher (`70858e76`, iPhone, iPad and Mac), tvOS row performance and iPad keyboard
  layout.

#### silo-roku (`2225098aad61..65b16fb45966`, 1 commit, 1 later)

- `65b16fb` later: profile creation and the picker load farm pictures through the signed links. Extends the Farm
  avatars item.

#### silo-server (`f599790e5622..c90f6599d1ff`, 84 commits, 0 act, 9 later, 1 consider, 74 none)

- `fd27a07ba` later (check, contract): farm profile pictures are signed links: a profile's `avatar_url` reads
  `/api/v2/profile-avatars/<id>.<revision>.png?exp=…&sig=…`, the catalog's presets gain `image_url` and `url` (the
  public `/profile-avatars/` files) is deprecated. The image request takes no credentials; a link holds up to 72 h and
  its picture never changes, so cache it under the path without its query; an expired link is 404, then read the
  profile or catalog again. Bale passes `avatar_url` through (`ProfileAvatars.cs`) and caches by host and path
  (`ArtworkIdentity.cs`), so today's pictures should load; check on the console. Extends the Farm avatars item.
- `b2053c648` later (check): direct connections default to on where no administrator chose; a start or replan plans
  Direct only when it asks `media_transport: direct` (omitted means regular). Bale sends none; check a start on a
  default server still plans regular. Extends the Silo Direct item.
- `740b71310` later (check): with Redis stalled, a stop waits up to 2 s for its deny marker and retries it for 30 s, and
  a process that read a denial keeps it for the token's life. Extends the stream cut-off check.
- `3fd7c91a8` later (check): a transcode stops right at its throttle limit and resumes once the gap closes by a tenth;
  check a long pause, resume and a seek back on a transcode (`hls.rs`).
- `ea87207ef`, `1cce187e0` later (check): a partial last word matches title words that start with it, and Meilisearch
  matches titles typed without apostrophes or spaces. Bale sends the query as typed; extends the held search check.
- `37a48e3e6` later (held): subtitle search scoring ignores punctuation in titles. Extends the held Subtitle search item.
- `a37b8fef4` later (check): favourites and the watchlist leave out a title whose file a library's removal grace holds;
  check Bale's Watchlist and Favorites rows with such a title.
- `6ceeb7aa1` later (contract): `POST /api/v2/notifications/push/devices/{device_id}/reset` and
  `installation_reset_available` (Android push only); regenerate at the next pin move. `f374cb494`, `2f8e32d61`,
  `b1450d3f4`, `40754b31d` change admin routes only.
- `4230a6d7e` consider: the web app takes TV-remote and arrow-key navigation.
- None for Bale: transcode and GPU paths (NVIDIA image subtitles, HEVC through VAAPI on QSV, HDR and caption cost on
  Intel and AMD), subtitle index memory, the progress write in fewer statements (same responses), Home and section
  reads with the same rows, the early file check of a start, the app build shown in admin (Bale already sends
  `X-Silo-Client-Build`), and scanner, metadata, artwork, intro markers, backups, plugins, database, memory, build and
  CI.

### 2026-12-22

One act item: both TV apps now play video over Silo Direct and choose it automatically (Android `a7e821b7a`,
`d3962e4fc`; Apple `0a957d4c`, `f3337d0d`), which was the condition on Bale's held direct-path item. The server serves a
CJK subtitle font to clients whose own font lacks those characters (Roku draws with it now); Bale needs a console check
before it needs the route. The server's other work is transcoding and scanner speed, web, admin and sync.

#### silo-android (`f91885807205..d3962e4fc6a4`, 4 commits, 2 act, 2 later)

- `a7e821b7a` act: phone and TV video starts use Silo Direct. They ask for credential-free media URLs
  (`header_authenticated_media_v1`) and, only when the server advertises both, for proxy origins that take the account
  header (`authorized_media_origins_v1`); a negotiated plan's proxy origin covers only its own `/stream/v3/{session}`
  paths, the bearer goes to it alone, a 401 refreshes once and a proxy that refuses a fresh token is not asked again;
  redirects from that route drop credentials; the scope stays with the identity that first read the stream. Cast and
  audiobook starts keep signed URLs. Bale sends the first feature but never the second (`PlaybackMediaUrl.cs`) and has no
  direct path. See Open items.
- `d3962e4fc` act: Silo Direct is automatic and the Connection path setting is gone (a saved "Direct only" is ignored).
  The automatic speed test measures regular then direct where no current comparison exists for the network; a start or
  a viewer's replan takes Regular only when Direct measured below 100 Mbps and Regular at least twice as fast. The
  comparison obeys `retest_after`, runs at most hourly per connection, never delays the ordinary test, and is kept per
  account and network (transport, interface and router addresses; 16 newest networks) for 24 h when Regular won, 7 days
  otherwise. Same item.
- `da65c5dea` later (check): the display-mode switch guard now also drops a dedicated Pause the system dispatched with no
  input device behind it (Fire TV Cube), also while buffering; Play/Pause toggles and keys from a remote, keyboard or
  another app still pass. Extends the existing Pause-key check.
- `3d462c3a2` later (held): app-packed HD audio passthrough keeps its last verdict through the HDMI drop of a frame rate
  switch until the settled route replaces it, and reselects only for a track refused during the drop. Extends the held
  Direct HD Audio Passthrough item; Bale claims no encoded passthrough.

#### silo-apple (`6f32b3edcef6..f3337d0def9d`, 4 commits, 2 act, 2 later)

- `0a957d4c` act: iOS, tvOS and macOS link the `SiloDirect` package (the silo-direct Go library behind one actor; no
  release yet, built from a pinned commit), enroll the device per server and account once the capability document is
  read, and carry video over the direct path. Same item as Android's.
- `f3337d0d` act: Direct automatic, Connection path row removed, the same 100 Mbps / twice-as-fast rule; both legs up to
  3 s each; a start that waited for the direct path reads the comparison again; a result the server refused makes no
  comparison. Same item.
- `9c5375b2` later (check): switching to a saved account whose login the server refuses at that moment (or choosing a
  PIN-less profile of it) opens sign-in instead of leaving Home up with no usable login; sign-out completes when the
  server refuses the login partway. Bale's Change Account handles `NeedsSignIn` (`ChangeAccountPage.xaml.cs`); check an
  account revoked since it was saved. Its tvOS focus fix (top-bar menus over an error page) is focus behaviour Bale's
  router decides.
- `08483678` later (check): Play/Pause and Stop pressed while the player loads (before the first frame, during the detail
  lookup or an audio probe) are kept and applied when the transport starts. Check Bale's loading player does the same.
  The rest is Apple TV HD work (H.264 level 4.2 cap, software deinterlacing, stalled direct stream recovery, Home focus
  cost, Sort and Filter panels).

#### silo-roku (`c18b4ead7187..2225098aad61`, 1 commit, 1 later)

- `2225098` later (check): Roku draws Chinese, Japanese and Korean subtitles itself in the Noto Sans CJK the server now
  serves (server `f599790e5`), with Roku's caption colours and sizes; without the font it falls back to Roku's captions.
  See the server line.

#### silo-server (`117e792bf878..f599790e5622`, 100 commits, 0 act, 7 later, 5 consider, 88 none)

- `f599790e5` later (check, contract): `GET /api/v2/capabilities/subtitle-fonts` and
  `GET /api/v2/subtitle-fonts/cjk/{region}` serve Noto Sans CJK with the asked region's face first, for clients whose
  font has no CJK. Check on the console whether Bale's libass overlay (`PlayerPage.Subtitles.cs`) finds a CJK face for
  SRT and ASS without it; if it draws boxes, load the server's font.
- `50df89beb`, `ee9d3ca3e` later (contract): 15 batch endpoints (catalog, watch state, collections, settings, admin) and
  `PUT /api/v2/auth/keys/passkey-approval` (Silo Sync passkeys approving admin devices). Bale's per-item writes keep
  working; regenerate and check at the next pin move. `1e809a871`, `09e33c3b2`, `fb8015283` change descriptions only.
- `9eb4c5d0a` later (held): AV1 Dolby Vision Profile 10 with an HDR10, HLG or SDR compatible base layer plays through that
  base layer on non-DV outputs under a new `original_http` claim `client_dv10_base_layer_fallback_v1` (promises an
  ordinary AV1 decoder; plan reason `client_dv10_base_layer`). Bale claims only the DV8 one (`PlaybackRequests.cs`);
  neither TV app claims DV10 yet.
- `927e28730` later (check): non-web clients that claim `client_managed_dynamic_range_v1` (Bale does) now also get the
  client-managed original candidate when the original delivery's HDR details refuse a native copy, where they used to
  fall through to remux or transcode. Check an HDR10 title on an HDR display still plans as before. The rest is the web
  player's HDR presenter.
- `2cb9fbc92` later (check): software H.264 encodes no longer force level 4.1 (a 1080p60 encode can signal 4.2) and a
  fixed rung keeps its own bitrate; check a 1080p60 transcode and a fixed quality pick on the console.
- `1e809a871` later (check): windowed PGS can start before the asked position so the current subtitle shows after a
  seek; Bale sends `windowed=1` (`PgsSubtitleRange.cs`), check a PGS seek on the console.
- `81360ab06`, `f2598f0b3`, `a8fdd00e1`, `fb526ac5b`, `caed282da` consider: web Featured shows the series name above the
  episode title; web Home keeps rows in place and sizes loading rows like the rows that replace them.
- None for Bale: transcoding, remux and HLS segment speed and correctness on the server's side (first remux segment
  sooner, playlist published after the winning encoder, failed copy segments across seeks, decoder-limit fits, NVDEC,
  Radeon, Intel and Arc paths, throttle accounting), scanner speed, Recently Added TV once per series (`b9ff21808`) and
  episode plays counting toward their show (`4827f1d0a`; server rows Bale reads as given), offline progress sync, admin,
  backup, plugins, metadata, webhooks, watch sync, requests and web fixes.

### 2026-12-21

One act item: Android TV's Up Next now says "Play Next Up" as tvOS and Roku do, which was the condition for Bale's
rename. Android TV also has tvOS's missing and upcoming seasons in the season picker, but the server route both read is
still not on server main, so that stays held. tvOS stops an audiobook when Back leaves its player. The server's commits
are its own work; the contract change is admin-only.

#### silo-android (`192eccc840f4..f91885807205`, 3 commits, 1 act, 1 later, 1 none)

- `f91885807` act: Up Next's primary button reads "Play Next Up" and the button that leaves the player "Exit Playback"
  (was Back), matching Apple. Bale's card still says "Play Now". See Open items. The pills growing to fit a longer label
  is look; Bale already measures its label.
- `aa5ed6d4f` later (held): missing and upcoming seasons in the phone and TV season picker, as tvOS's `bfa6f760`. Rules
  Android spells out: the season count ignores them; a season in an unknown state is left out; whether the page has
  something to play is decided from the library's seasons alone, and nothing is listed until those are read; a picked
  one never reads the episode endpoint, and the hero keeps Watchlist and More without Play, Start Over or the
  selectors; the rail has one marker per run of skipped missing seasons, split where the picker splits; the list is
  read once per page. `GET /api/v2/catalog/items/{series}/unavailable-seasons` isn't on server main (`117e792bf`).
- None for Bale: separate track menus and touch lock on phones and tablets (`97fd4c6df`; its shared subtitle size change
  is phone only).

#### silo-apple (`5856f438efb9..6f32b3edcef6`, 3 commits, 1 later, 1 consider, 1 none)

- `6f32b3ed` later (held): Back on the tvOS audiobook player stops the book instead of leaving it playing with nothing on
  screen to show or stop it (tvOS has no mini player); a Siri search stops it too. The book page re-reads once the final
  position is saved, and a new start waits for a close that is still saving. Bale has no audiobook player yet.
- `48267f7f` consider: loading placeholders in audiobook libraries are square, at the real covers' size.
- None for Bale: the same track menus and touch lock on iPhone and iPad (`5e46a895`).

#### silo-server (`44462fbe4cdb..117e792bf878`, 5 commits, 0 act, 5 none)

- None for Bale: same-day episodes matched by default order (`025939d14`), library removals reported when emptying trash
  fails (`86b207032`), Jellyfin clients' buffered playback across server handoffs (`f597b010c`), rating limits and title
  allowances saved together (`e4f4695a5`; server-side locking, no API change), playback problems in Insights
  (`117e792bf`; the contract changes only under `/api/v2/admin/insights`).

### 2026-12-20

One act item: Auto subtitles skip commentary tracks on Android and Apple; Bale's resolver doesn't. The server lets a
household manager hide titles with chosen custom tags from a profile; only the web's editor has it, so it is held. The
rest is server-side (resume points, transcoding, scanner, backup), web or phone work.

#### silo-android (`ee5370fbe436..192eccc840f4`, 4 commits, 1 act, 3 none)

- `478a6b98a` act: Auto ranks a commentary subtitle (a word starting with "comment" in its title or label) behind every
  other track in the wanted language, and a remembered series choice matches on commentary or not before its other
  traits. Bale's `auto_subtitle.rs` `best` starts on a commentary when the film's own track is SDH. See Open items.
- None for Bale: AVI files opened as MP3 for want of the server's Content-Type (`192eccc84`; a Media3 extractor-order
  problem, Bale demuxes AVI with FFmpeg), camera cutouts and folds (`ae4ea6454`), downloads and Watch Next on Android 11
  and older (`a08a0c34e`).

#### silo-apple (`4b7e6558c120..5856f438efb9`, 2 commits, 1 act, 1 none)

- `5856f438` act: the same commentary ranking on iOS and tvOS (`SubtitleAutoResolver`). See Open items.
- None for Bale: the iPhone Duo cover display (`14ebac79`).

#### silo-server (`7d4858285c2a..44462fbe4cdb`, 24 commits, 0 act, 1 later, 23 none)

- `06d028e8d` later (held): custom tags. Curators label movies and series; a profile's `excluded_tags` hide every title
  carrying one (404 when opened), and no title allowance lifts it. The server enforces it, so Bale needs nothing to
  respect it, and a profile edit that omits the field leaves it alone. Only the web's profile editor sets it. Contract:
  regenerate and check, additive (`excluded_tags`, `excluded_tags_supported`, `GET /api/v2/catalog/custom-tags`,
  allowance state `hidden_by_tag`).
- None for Bale, playback and progress (server-side, Bale benefits as is): an abandoned session's expiry no longer
  overwrites a newer resume point (`12c5e20ef`), a refused start or replan names the requested version's reason when no
  other version plays (`4fbc5294d`), software retries skip workers that refused the source (`01f25523a`), AMD VAAPI HDR
  tone mapping and H.264 presets (`f43086f12`, `93f54000d`), GPU node balancing (`e96113d89`), the Intel driver
  (`c6688515f`), direct connections (`06ba36f60`; Bale has no direct path).
- None for Bale, the rest: Watch Tonight and Next Up without unplayable episodes (`af75aa70f`), a series' whole-run cast
  on its request page (`1a295c314`; same field), watchlist docs (`8c54de734`: pages of `GET /api/v2/watchlist` can be
  short or empty with more to come; Bale lists the watchlist through the catalog query, which filters before paging),
  scanner (`7407157dd`, `1ccc906e9`, `408930363`), history import (`32f705834`), backup (`957e55609`), tasks
  (`dd7a38ad6`), telemetry (`ec9abd913`), Jellyfin Web (`5f55dba2a`), web (`7e2f52535`, `9fd07c547`, `bd6fc8f5f`,
  `44462fbe4`).

### 2026-12-19

One act item: tvOS's new profile editor sets limits Bale's doesn't (advisory age, maximum playback quality, allowed
titles). The server adds custom card overlays (badges an administrator or a tool such as Kometa defines); only the web
draws them so far, so they are held. Proxy nodes now work without the database, and a direct or progressive stream whose
session ended breaks off mid-response: a console check. All four clients resized the watched check and the episodes-left
count and fit the badges beside them, which is look, so the spec decides.

#### silo-android (`974c4b4771e0..ee5370fbe436`, 5 commits, 0 act, 1 later, 2 consider, 2 none)

- `18c6f604a` later (check): Android TV draws ASS over the whole displayed video instead of the 5% title-safe caption
  area, so signs near the frame edges are no longer cut; text cues keep the inset, and the script still shrinks above
  the controls. Bale already gives libass the whole video rectangle (`SubtitleOverlayLayout`, `subs/mod.rs` `margins`);
  added to the existing controls-up ASS check.
- `6d9b7c23d` consider: badges measure the watch status and fit beside it (combined formats split at field boundaries,
  crowded ratings stack the source above the score, no empty badge shells).
- `ee5370fbe` consider: the same fitting on the TV, with the watched check also on wide stills (never the count), badges
  on the player's On Deck cards, and the emerald check on Detail's episodes.
- None for Bale: the phone's profile menu (`e4b8fda25`), CI (`7fa2cd801`).

#### silo-apple (`85acefc6e43c..4b7e6558c120`, 5 commits, 1 act, 4 consider)

- `8276868b` act: Manage Profiles on Who's Watching: edit and delete a household profile as the verified primary. Bale
  has the page; its editor lacks the advisory-age limit, the maximum playback quality and Allowed titles, loses the
  limits when Child Profile is switched off and on, and doesn't re-read after a lost answer. Avatar upload is iOS only
  in practice (photo picker). See Open items.
- `ee65847e` consider: a clipped description on tvOS Detail takes focus and opens a full-screen reader with poster and
  facts; on an episode it also shows the series overview, and the episode tabs of a shared file move above the text.
  Bale's synopsis already opens its own reader, with the episode's text only.
- `40ac20b2` consider: larger avatar and a plain, brighter server name in the tvOS profile menu.
- `4d3778ef` consider: watched check and episodes-left count sized from the artwork, dark check on emerald.
- `4b7e6558` consider: the same emerald check on Detail's episode rail instead of the white disc.

#### silo-server (`c010f9d0b48c..7d4858285c2a`, 9 commits, 0 act, 2 later, 7 none)

- `c0c35f2ef` later (held): custom card overlays. `getOverlayConfig` lists definitions in `custom_overlays`, movie and
  series cards carry `custom_overlays` (`id`, optional `value` and `rank`), and a profile's sparse overrides live in
  `ui.custom_card_overlays` (settings revision 38, behind `supports_custom_overlays`). No TV app draws them yet.
  Contract: regenerate and check, additive for the paths Bale uses.
- `2116b72f1` later (check): proxy nodes use a node key instead of the database and ask the API about their sessions
  about once a second. A direct or progressive response is now cut off when its session ends or the login is revoked;
  the retry answers 404 or 410, and a proxy answers 410 for every end, so the client asks the server (a progress post or
  replan) before it acts. Probe tokens are bound to one proxy.
- None for Bale: Continue Watching's threshold as a fixed time (`291d43928`, `d2314b342`; the server applies it), direct
  connections (`69965a492`, `9bd97b010`; Bale has no direct path), Pick what you love (`3c6c574c2`; Bale has no picker),
  web badges (`2e38a5a83`), autoscan (`7d4858285`).

#### silo-roku (`c508bc9aff87..c18b4ead7187`, 1 commit, 0 act, 1 consider)

- `c18b4ea` consider: the same badge fitting beside the watched check and episode count, drawn into the cached artwork.

### 2026-12-18

Six act items. Android TV's library Recommended rows get Home's card menu (Play/Resume on Continue Watching, Remove
from Continue Watching / Next Up on progress rows). Detail resumes only the edition the saved point belongs to. Server
setup explains an address that is Silo's Jellyfin compatibility API instead of asking for a server update (all four
clients and the server). Android TV now offers Next episode Off (`playback.next_up_enabled`), which was held for it.
Android TV shows the advisory-age chip on Detail as tvOS does. Show Audiobooks is on by default (settings revision 37).
Held: tvOS's missing and upcoming seasons in the season picker (needs the server's unavailable-seasons route, not on
server main yet). The Settings redesigns ("Theatre Glass") on all three TV apps and Roku's player menus are
look-only for Bale, so the spec decides.

#### silo-android (`6e1a13ceb69a..974c4b4771e0`, 16 commits, 4 act, 1 later, 1 consider, 10 none)

- `8310b9425` act: a library's Recommended rows offer Home's card actions: Play/Resume on Continue Watching, Remove
  from Continue Watching / Next Up on progress rows (a video episode dismissal removes the show from every progress
  row), watched, favourite and watchlist; the rows are read again after a watched change or a confirmed dismissal and
  on each return to the tab from playback or Detail. Bale's `CardMenu.ForCard` gives Play and Remove only when
  `home` is true (`RustLandingPage.Menu.cs` passes `_feed == Feed.Home`). See Open items.
- `5ce69b33a` act: Detail's Resume (and its progress fill) applies only when the selected version is in the edition
  the saved point belongs to (the last played file's edition, else `user_data.last_edition_key`; with no clue it
  stays); a file of another part of a multi-part title never shares the point; otherwise Play starts at 0. A rewatch
  with the played flag set still resumes. Bale's `DetailFeed` takes `PlayLabel.ResumePosition` from position and
  duration alone. See Open items.
- `765358ac2` act: server setup recognises Silo's Jellyfin compatibility listener: a 404
  `application/problem+json` with code `jellyfin_compat_endpoint` on `GET /api/v2/system/info` (server `e95214f83`),
  else on a 404 an unauthenticated `GET /Branding/Configuration` whose login disclaimer contains "Silo provides
  Jellyfin-compatible app support" (older servers, proxies; 401/403/408/429/5xx/timeouts are inconclusive, never
  Update required). The message: "This address is for Jellyfin-compatible apps. Use your main Silo server address
  instead." Bale's `ServerSetupProbe.ClassifyContract` reads any plain 404 as `UpdateRequired`. See Open items.
- `e18c119fa` act: the TV app's Settings redesign carries three behaviour changes. (1) A "Next episode" picker
  (Auto-play / Ask / Off; Off only when the server knows `playback.next_up_enabled`): with Off a regular episode plays
  to the end with no Next Up or auto-advance and the player closes at the end; shuffle still advances. This is the
  held Show Next Up Off item (tvOS `aa238dcf`), now on Android TV. (2) Detail's hero shows the advisory-age chip
  beside the rating when `catalog.show_advisory_age` is on (profile, default off), as tvOS's `TVDetailHero` already
  does; Bale shows `advisory_age` only as a card badge. (3) Show Audiobooks defaults to on (server `dc70f2a05`);
  Bale's `ShowAudiobooksSetting.Default` is false. Look (Theatre Glass rows and tokens) is consider; per-library
  Recommended row editing goes with the held Home row editor. See Open items.
- `3a9f71b39` later (held): the TV Cast receiver keeps its standby cover and focus until the player registers and
  sends state at first frame, launches fenced to the latest handoff and the accepting account and profile. Joins the
  held Silo Control receiver item.
- `550368a13` consider: Detail's synopsis takes D-pad focus only when its text is cut off; the reader sizes to the
  text. Bale's spec (PM-Movie-1/2) makes it focusable whenever it has text; the spec's call.
- None for Bale: a failed title logo falls back to the text title (`89c3a90be`; Bale already keeps the text title,
  `Artwork.cs`), phone and cast-sender changes (`4c9607caa`, `9a7e10399`, `84710279d`, `bb86ceeb1`, `47fea593f`,
  `022f3ed65`, `6b7bf8fb2` (Not interested on phone only; the held item waits for Android TV), `2ca6321d4`), docs
  (`974c4b477`).

#### silo-apple (`9246929664e1..85acefc6e43c`, 7 commits, 1 act, 1 later, 1 consider, 4 none)

- `904d45cd` act: the same Jellyfin compatibility setup message on iOS and tvOS. See Open items.
- `bfa6f760` later (held): the season picker lists seasons no library has a file for, in season order: missing ones
  outlined, upcoming ones dashed with their premiere date, runs of two or more missing seasons folded into one entry;
  picking one shows its episodes as gap cards without Play; the tvOS episode rail marks where it skips missing
  seasons; re-read on a new local day. Reads `GET /api/v2/catalog/items/{series}/unavailable-seasons` when the
  unavailable-episodes capability reports `unavailable_seasons`; that route is not on server main yet.
- `cb9996e4` consider: Theatre Glass Settings on tvOS (look); title-art scope grouped, device download limits.
- None for Bale: iPhone loading posters (`50e24e7a`), CarPlay (`6be80825`, `75df573b`), docs (`85acefc6`).

#### silo-server (`c7bd80b27d71..c010f9d0b48c`, 12 commits, 2 act, 10 none)

- `e95214f83` act: unmatched `/api/v2` paths on the Jellyfin compatibility listener answer 404 problem+json
  `jellyfin_compat_endpoint` (`Cache-Control: no-store`). The server side of the setup act item.
- `dc70f2a05` act: settings manifest revision 37: `nav.show_audiobooks` defaults to true (Audiobooks left
  Experimental; navigation still hides it with no audiobook library), shorter descriptions, an Audiobooks onboarding
  card. Goes with Android `e18c119fa`.
- None for Bale: an Auto start over Direct no longer capped by one playback sample (`35d3599c7`) and a recovery onto
  the direct path keeping its recipe (`19284053d`), Direct-only subtitle and font fetches (docs, `5d38fb430`) and
  `playback.connection_path` listed for tvOS (revision 36, `811b87e53`): Bale has no direct path; catalog query
  plans (`0b6a8a0ff`, `3f7750c22`; server-side, Bale benefits as is), web (`569a261a0`, `4e54a4172`), CI and docs
  (`bdd7783cd`, `c010f9d0b`).

#### silo-roku (`cce958a9f102..c508bc9aff87`, 5 commits, 2 act, 1 consider, 2 none)

- `6d469df` act: the same Jellyfin compatibility setup message. See Open items.
- `5e7f86c` act: Next episode Off (`next_up_enabled`) in Roku's settings and player, with the Theatre Glass look
  (consider). Goes with the Android TV item.
- `1cffa0d` consider: Audio, Subtitles and Playback beside the timeline, after tvOS `c4c744f9` (Info under Down,
  chapter cards cut from seek-preview sheets within a memory budget, a menu drops a pending seek). Bale already has
  Audio, Subtitles and Options on its row.
- None for Bale: title art kept local unless sharing is on, readability (`dfa13b0`; Bale has no title art row yet,
  Settings parity), docs (`c508bc9`).

### 2026-12-17

One act item: all three TV apps show upcoming and missing episodes in the season rail from the server's new
unavailable-episodes list (server `4511242a6`), with folded stacks of missing episodes and a season Request chip.
Checks: a pause key after a display-mode switch (Android ignores one for 3 s), a hidden Home hero kept through a Bale
Home-section save, and the new AetherEngine pin (a performance wave with a few behaviour fixes). Held: Android's
four-connection manual speed test (tvOS hasn't adopted it) and a picked quality's own bitrate as its cap (Bale has no
player Quality menu). Both TV apps move Audio, Subtitles and Playback menus beside the timeline; Bale already has
Audio, Subtitles and Options on its transport row, so the menu layout is the spec's call. Contract: three new catalog
routes, the probe group header and Silo Sync v2 (breaking, in routes Bale doesn't call).

#### silo-android (`18a329c7edd7..6e1a13ceb69a`, 9 commits, 1 act, 3 later, 3 consider, 2 none)

- `759a22c04` act: upcoming and missing episodes in the season rail when `GET /api/v2/capabilities/unavailable-episodes`
  reports it: cards from `GET /api/v2/catalog/items/{season}/unavailable-episodes` (a repeated `content_id` listed
  once), long runs of missing episodes folded into a stack, upcoming split from missing by today's date (re-checked
  each minute), spoiler settings honoured (season or series art, no overview), the TV hero drawing the gap's own art;
  a missing card's Request chip reads `GET /api/v2/catalog/items/{season}/request-state` only when an aired episode is
  missing, posts the body it returns and holds every chip of the title while a request is in flight; a failed
  capability read is retried on the next season; Up from a gap card with no header button lands on the hero actions.
  Bale's Detail season rail lists only the server's episodes (`DetailFeed`). See Open items.
- `8319d9b6a` later (check): for 3 s after the TV app changes the active display mode, a pause or play/pause key that
  would pause running playback is dropped (an AV receiver's HDMI-CEC sent one after the re-handshake on a Fire TV
  Cube); only when the mode actually changes. Bale switches modes in `DisplayHdrOutput.Match` and takes media keys in
  `EngineSystemControls`; console check whether a mode switch through a receiver pauses Bale.
- `52867a7e9` later (held): the manual speed test in Settings measures one connection for Auto, then four downloads
  on the same route sharing a `Silo-Probe-Group` UUID when the server advertises `parallel_bandwidth_probe_v1`
  (server `7a367305a`); the combined rate stays local to Settings and diagnostics. Android only; Bale's
  `PlaybackClient.ConnectionSpeed` runs one download. Waits until tvOS adopts it.
- `e23de5e8e` later (held): a rung picked in the player's Quality menu sends its own bitrate as the cap (as the Apple
  apps do), kept across reloads of the same file and only for menu picks; Auto, buffering step-downs and Watch Party
  offers keep the session's cap. Bale has no player Quality menu yet (Options has Auto-play only).
- `6e1a13ceb` consider: Audio, Subtitles and Playback buttons on the transport row, each opening its own menu above
  the timeline (Playback: Chapters strip, Info, video and playback settings, Stats); Down opens Info only while the
  controls are hidden; a picker choice closes the menu; Back returns to the menu's button; one subtitle Brightness row
  naming the range on screen. Parity with tvOS `c4c744f9`. Bale already has Audio, Subtitles and Options on its row.
- `0d3b885da` consider: audiobook rows use square cards as tall as poster cards, and the hero frames the whole cover
  top-right with a glow and shadow when there is no backdrop (matches tvOS).
- `a64cfc5c0` consider: TV dropdowns drop repeated menu headings (the rest is the phone toolbar).
- None for Bale: localized season labels (`9399c01a3`; Bale already writes "Season N" / "Specials" from the number,
  `DetailFeed`, `HeroMetadata`), CI (`758794fed`).

#### silo-apple (`51b7e886858e..9246929664e1`, 5 commits, 1 act, 1 later, 1 consider, 2 none)

- `600d45a3` act: the same upcoming and missing season-rail cards on iOS and tvOS (gap air dates read as Gregorian).
  See Open items.
- `5d0d1ba0` later (check): AetherEngine pinned to `0ec76b86` (Silo-Server/AetherEngine#37–#40, "optimize engine
  efficiency"): mostly performance and refactoring, with behaviour fixes inside (paused progress published, a
  subtitle clear honoured during track publication, the cadence retimer returning to the grid after a
  discontinuity, progress kept at probe and selection boundaries). The local AetherEngine clone tracks the original
  upstream; the Silo-Server commits were fetched by hash for this review.
- `c4c744f9` consider: Audio, Subtitles and Playback beside the timeline (chapters and info under Playback); Select
  that reveals the controls keeps playback running, as Bale's A already does.
- None for Bale: localized season numbers (`6c35dc74`, as above), CI (`92469296`).

#### silo-server (`5de016e815a1..c7bd80b27d71`, 8 commits, 1 act, 3 later, 4 none)

- `4511242a6` act (regenerate and check): `GET /api/v2/capabilities/unavailable-episodes`
  (`UnavailableEpisodesCapability`), `GET /api/v2/catalog/items/{id}/unavailable-episodes` (a season's dated
  episodes with no file; 404 for a season the viewer can't see) and `GET /api/v2/catalog/items/{id}/request-state`
  (`CatalogItemRequestState`). The client side of the act item above.
- `7a367305a` later (contract, held): `Silo-Probe-Group` on the bandwidth probe (up to four equal downloads of at most
  250 MB share one slot and quota), `parallel_bandwidth_probe_v1` on the serving node. Goes with Android `52867a7e9`.
- `73ecb7320` later (contract): Silo Sync v2 (breaking, approved): ML-DSA-44 signed requests and ML-KEM-768 sealed
  login replies, v1 app keys and their sessions retired; app-key capability schema changed. Bale doesn't call the
  Sync routes; check the regenerated client still builds.
- `ae19f77aa` later (check): one featured (hero) section per page; a settings read reports a hidden row as not
  featured, and the web now keeps a hidden hero's saved choice on save. Bale's `ProfileHomeLayout` writes `featured`
  as read, so showing a hidden hero again from Bale may drop its hero choice; bale-cli or console check.
- None for Bale: slow encoders given time to finish a requested segment, subtitles waiting with them (`c7bd80b27`,
  server-side, Bale benefits as is); web series page seasons (`c1871ac89`); CI (`e03023ed2`, `ae2ac8ee3`).

#### silo-roku (`8a67bf8f82cd..cce958a9f102`, 3 commits, 1 act, 2 none)

- `d30fd8d` act: the same upcoming and missing episodes in the Roku season rail. See Open items.
- None for Bale: localized season numbers (`4ecf01d`), CI (`cce958a`).

### 2026-12-16

Two act items. Android TV adopts "Original language" for audio and drops its English fallback: with no language set,
the local pick is the item's original language, then the default-flagged track, then file order; this extends the open
Original language item, since Bale still ports Android's old order with English. Android's profile forms gain an Allow
requests switch (`requests_allowed`, server `91611b42`), the condition the Profiles open item waited on. One check:
Android reads remote Direct Play files over up to four parallel ranges. Android and Apple move metadata management to
phones and tablets (not tvOS). No contract change in the server commits.

#### silo-android (`f57f295cdf48..18a329c7edd7`, 13 commits, 2 act, 1 later, 10 none)

- `badb4c466` act: Original language for audio. `x-silo-original` (and aliases) is kept and leads the device pickers;
  with no language or Original language, Android TV looks for the item's original language (the series' for an
  episode, from the detail cache; TMDB `cn` as `yue`, `xx`/`und`/`zxx` as none), then the default-flagged track with
  compatibility deciding only inside it, then file order; no English tier, and the preset always resets the copied
  Media3 language list (`TrackSelectionPresets.kt`, `TvVideoPlaybackStarter.kt`, `LanguageOptions.kt`). Bale's
  `PlaybackAudioSelection.SelectBestCompatibleAudioTrackOrdinal` still tries the preferred language, then English, and
  ranks any compatible track before the default. See Open items.
- `d04479a89` act: Allow requests on phone and TV profile create and edit when the server reports
  `requests_allowed_supported` (Child Profile turns it off; Edit sends it only when changed); request and discovery
  refusals (403 `permission_denied`, `capability_disabled`, `capability_not_configured`, `capability_unsupported`)
  re-read the requests status so entry points go away mid-session. Bale's `ProfileForm` has no switch. See Open items.
- `18a329c7e` later (check): remote Direct Play reads the first 4 MiB at once, then later ranges over up to four
  connections, validating ETags only on 200/206 from the original URL (`ParallelRange.kt`). Bale sends
  `header_authenticated_media_v1`, so it gets no `parallel_range_url`; console check of `range_stream.rs` throughput.
- None for Bale: 10 commits.
  - Bale already does it: Home row order and visibility saved to the profile on the server (`cfbe34c67`; Bale's
    `HomeSectionsFeed` stores nothing on the device); expiring tokens refreshed before a write (`83883aa83`;
    `SiloClient` tracks the access token's expiry).
  - Not in Bale: notification toggles for Favorites, Watchlist and Continue Watching removed and
    `watchlist.available` shown in the inbox (`9f87e7e59`; Bale has no inbox or notification settings, as the TV
    shell has no inbox route); TV hands control back when Back leaves a phone-controlled title (`c5da26940`; Bale has
    no phone remote receiver); push login-session rebind (`a9b7a9732`, phone push).
  - Accessibility of TV profile form switches (`d595f6cb1`, TalkBack role and state); metadata management on phones
    and tablets (`852e68318`); dependencies, tests and CI (`a2e9003d4`, `bc030b47b`, `090915d1b`).

#### silo-apple (`3765f4045b26..51b7e886858e`, 2 commits, 0 act, 2 none)

- None for Bale: `51b7e886` (match, artwork and metadata management on iPhone and iPad; the tvOS and macOS surfaces are
  removed and the curation modules excluded from SiloTV), `05570cee` (dependencies and release tooling).

#### silo-server (`30dfaaaf5d60..5de016e815a1`, 12 commits, 0 act, 12 none)

- None for Bale: 12 commits.
  - Server-side, Bale benefits as is: Silo FFmpeg 8.1.3-silo7 (`067d7a251`), the series watched count kept fast on
    pooled connections (`70edd3970`), hidden extrafanart files skipped (`738cc548d`).
  - Web, admin, compat or CI only: library tab strip beside the A–Z rail (`fcaa6b6a8`), marker saves on the displayed
    file (`b7ecd1dc4`), Jellyfin person search punctuation (`bbfbb4f4d`), scheduled work deferred in UI sandboxes
    (`9caa8f954`), dependencies (`3b6452775`), tests and CI (`0f0564754`, `cb9a018e5`, `29caa0a60`, `5de016e81`).

#### silo-roku (`737770b6d8ef..8a67bf8f82cd`, 1 commit, 0 act, 1 none)

- None for Bale: `8a67bf8` (BrighterScript tooling and synced Watch Party labels).

### 2026-12-15

One act item: farm avatar choices now come from the server (`GET /api/v2/profiles/avatar-catalog`, localized
labels, 72 presets), adopted by Android TV, tvOS and Roku; it extends the open farm avatars item. Silo Sync is
withdrawn from all three TV apps and closed for new enrollment on the server (opt in with `SILO_SYNC_ENABLED`) while
it is tested on a separate branch. All four repos prepare the next episode in Watch Party (Bale has none). The
server now ends plays that make no playback progress for 30 minutes with 410 `playback_session_ended` and an
optional `reason` (`no_progress`); Bale would show the administrator notice, as the TV apps still do. Contract:
`getAvatarCatalog`, the admin subtitle job routes, `Problem.reason` and a Discover scope header.

#### silo-android (`aba4e0008c26..f57f295cdf48`, 4 commits, 1 act, 2 later, 1 none)

- `f5223876a` act: the profile editor (phone and TV) reads the avatar catalog from the server in the device locale
  and shows its categories and presets in response order; the bundled 40-preset list stays as the fallback when the
  catalog is empty or missing (older farm servers), and a saved preset outside the list keeps its category
  (`FarmAvatars.kt`, `TvProfileForm.kt`, `AvatarCatalog.kt`). See Open items.
- `98df6383d` later (held): Watch Party prepares the next episode (countdown, prepared player through reconnects,
  limited guest controls a TV host can revoke). Bale has no Watch Party.
- `d32c269a2` later (held): Silo Sync setup reverted on Android and Android TV (kept on a dedicated branch while
  phone, tablet and TV setup are tested); saved servers, profiles and ordinary pairing are preserved. Updates the
  held Sync line.
- None for Bale: `f57f295cd` (stop on damaged Dolby Vision Profile 7 video, empty HEVC NAL units, without
  switching routes or blaming the device, two bounded skip attempts on the original route; this lives in Media3's
  Profile 7 converter, which Bale doesn't have: Bale passes Dolby Vision through or drops it).

#### silo-apple (`6e33f40e63a0..3765f4045b26`, 4 commits, 1 act, 2 later, 1 none)

- `ad286a23` act: avatar choices from the server catalog on Apple devices, with the bundled list as the fallback for
  farm servers that predate it (`ProfileAvatarPresets.swift`, `CreateProfileView.swift`). See Open items.
- `b9c77bec` later (held): Watch Party focuses the next episode and prepares synchronized playback. Same condition.
- `6f9d1434` later (held): Silo Sync setup reverted on Apple devices (dedicated branch); saved pairing records,
  viewer and server selection kept. Updates the held Sync line.
- None for Bale: `3765f404` (session and navigation state kept stable while profile access refreshes; internal to
  the tvOS app's stores).

#### silo-server (`fee449c86015..30dfaaaf5d60`, 17 commits, 1 act, 4 later, 12 none)

- `b05789f7a` act: `GET /api/v2/profiles/avatar-catalog?locale=` (profile optional) lists categories and presets
  (`id`, localized `label`, server-relative `url`) in display order; 32 new farm icons (72 in all); `avatar` is sent
  as `preset:<id>`; a 404 on a farm server means the original 40 presets. Regenerate and check. See Open items.
- `67ad8a0a5` later (held): a play without playback progress (media bytes reaching the client, or a single-response
  play's reported position moving forward) gives up its stream slot after 5 minutes and ends after 30; a play whose
  last report was a pause is left to the paused timeout. Its progress, replan and media requests then answer 410
  `playback_session_ended`, and progress and replan add an optional `reason` (`admin` or `no_progress`) to the
  Problem. Bale already leaves on that 410 (`PlaybackServerEnds`) but names an administrator; the web shows its own
  notice for `no_progress`, the TV apps don't yet.
- `c92b7a048` later (held): Watch Party queues the next episode and starts prepared players together (new v2
  request and countdown fields). Bale has no Watch Party.
- `4969723c0`, `b59b8d57e` later (held): Silo Sync enrollment withdrawn; returning devices, recovery and revocation
  keep working, and operators reopen new enrollment with `SILO_SYNC_ENABLED`. Updates the held Sync line.
- None for Bale: 12 commits.
  - Server-side, Bale benefits as is: complete keyframe-planned playlists for MPEG-TS copy remuxes (Roku's container;
    Bale gets fMP4) and a planned copy's playlist and timeline kept across node moves (`f88cd1936`, `3c0910790`,
    `2af214e1c`), admin subtitle defaults for new profiles (`e90d256c0`).
  - Web or admin only: For You rows kept on a failed refresh (`18219ad96`, adds `X-Silo-Discover-Scope`), AI
    subtitle job monitor (`8e36c6bc6`), history import profiles (`709317b0d`), artwork picker (`b0524ef65`), plugin
    asset compression (`3777ae6ed`), AI language hints (`304235a89`), Plex webhooks (`d06af29c2`), CI (`30dfaaaf5`).

#### silo-roku (`4fa043d8375f..737770b6d8ef`, 5 commits, 1 act, 2 later, 2 none)

- `737770b` act: farm avatars loaded from the server catalog in Create Profile and first run. With server
  `b05789f7a`.
- `cce00c8` later (held): Watch Party prepares the next episode and shares playback controls. Same condition.
- `25a10db` later (held): Silo Sync setup reverted on Roku; saved viewers preserved. Updates the held Sync line.
- None for Bale: `ea7bf51` (Roku seeks within complete MPEG-TS copy playlists), `2dce2d8` (Opus direct play limited to
  stereo on Roku because a 7.1 track can play silently there; a Roku device limit).

### 2026-12-14

One act item: "Original language" is now the unset audio language (server, tvOS, Roku), and Bale still falls back to
the profile's language. The big change is Silo Sync (all four repos): phones authorize TVs, share accounts and
profiles to them and manage connected apps; held until the owner decides to build it. tvOS and the server add a Show
Next Up Off choice (held until Android TV). The contract grows by the Sync routes (app keys, profile sets, device
pre-approvals, sign-in links) and settings revisions 33/34.

#### silo-android (`0d28ea222f0a..aba4e0008c26`, 2 commits, 1 later, 1 none)

- `aba4e0008` later (held): Silo Sync on Android and Android TV. The TV side pairs with a phone (`TvSyncPanel`,
  `TvInbox`, `TvSharedProfiles`), receives approved accounts and invitations from the Sync inbox, shows shared
  profiles on profile selection (guarded from ordinary deletion) and reconciles profile PINs. Large new feature with
  its own service; Bale has none of it.
- None for Bale: `c415d61d2` (phone remote picker shows TV names).

#### silo-apple (`7c584b523570..6e33f40e63a0`, 4 commits, 1 act, 2 later, 1 none)

- `b61cacc6` act: Settings › Audio Language offers "Original language" after "Use Profile Setting" (stores
  `x-silo-original` for the device; the sentinel in either spelling is that one row and never a language passed to
  the player; a legacy local `original` migrates). Bale has no such row and falls back to the profile language
  (`ShowAudioLanguageV2`, `PlaybackAudioSelection.EffectivePreferredAudioLanguage`). See Open items.
- `aa238dcf` later (held): Show Next Up offers Off first (`playback.next_up_enabled`, settings revision 33, profile
  and device, default true; offered only once the server reports it). With Off the player opens no Next Up before
  the end or over credits running to the end and closes at the natural end as Close does (also when Next Up was
  opened by hand); a shuffle still advances; the Auto-play toggles hide; only the end or a credits skip marks the
  item finished; choosing a time writes both keys; Use Profile Setting clears both. Bale's Show Next Up picker has no
  Off (`NextUpPromptChoices`, `PlaybackSettingsFeed`). Waits until Android TV offers it.
- `6e33f40e` later (held): Silo Sync on Apple devices (encrypted accounts, device approvals, shared TV profiles).
  Same condition as Android's.
- None for Bale: `4a2d64a7` (remote picker TV names; the tvOS receiver now advertises the system device name, Bale
  has no Silo Control receiver).

#### silo-server (`db2ac8d8ba16..fee449c86015`, 10 commits, 1 act, 3 later, 6 none)

- `ed881c659` act: unset audio language plays the original language (original, then default-flagged, then first;
  main mix before commentary; `und`/`zxx` count as unknown; TMDB `cn` matches `yue`); the old fallback from
  `x-silo-original` to the profile language is gone; settings revision 34 labels unset "Original language". Contract:
  descriptions only. See Open items.
- `fee449c86` later (check and held): Silo Sync on the server: app keys and pending app-key approval, profile sets
  with owner overrides, device-login pre-approval (a phone can approve a TV's code sign-in in advance), sign-in links,
  API keys, connected-app management. Large additive contract change; regenerate and check that the login,
  refresh and session schemas Bale uses still match (fixtures `login_ok`, `refresh_session_ok`,
  `poll_device_login_ok` changed).
- `b680c6d4c` later (held): `playback.next_up_enabled` (settings revision 33): false means no card, countdown or
  automatic next episode; the player closes as Close does; `next_up_prompt_seconds` counts from the end of the file.
  Web picker gets Off. With Apple `aa238dcf`.
- `93ee8fe29` later (held): `ui.card_unstarted_episode_counts` (settings, off by default) shows episodes-left counts
  on posters of series and seasons not started yet; the cards already carry the counts. Web only; take it if a TV
  app adopts it.
- None for Bale: 6 commits.
  - Server-side, Bale benefits as is: season badge query stalling Home (`50d4c9d90`), badge file pick by index
    (`4b5b06df7`), hidden files and `__MACOSX` skipped by scans (`35f5e022f`), library titles kept when replacement
    paths are unreachable (`4ff6fdc28`).
  - Web only (`74f3bdbe4`), Jellyfin compatibility (`3f5ff7ea5`).

#### silo-roku (`c3223d5bcb01..4fa043d8375f`, 4 commits, 1 act, 1 later, 1 consider, 1 none)

- `d3633c3` act: one "Original language" audio row (the manifest's unset label), and the local audio fallback drops
  English first: no language, `x-silo-original` or legacy `original` go to the playable default, then the best main
  mix. With server `ed881c659`.
- `1efe69e`, `4fa043d` later (held): Silo Sync on Roku (paired shared accounts, invitations fetched from the Sync
  inbox and redeemed only at their approval route). Same condition as Android's.
- `8317e36` consider: Up Next's primary pill reads "Play Next Up" and grows to fit its label; a shuffle's Pick Another
  gets its own row under it, as Android TV stacks them. Label already held (Android `4d661fe1` line); layout is
  Bale's spec.

### 2026-12-13

No act items. The server's alternate-version fallback now also skips versions whose audio an account may not
convert (`audio_transcoding_disabled`), which Bale gets without a change; Android TV gains an opt-in app-packed
TrueHD/DTS-HD passthrough for Fire OS; tvOS pins AetherEngine 7.82.0 with subtitle fixes. Contract changes are
admin-only (library `providers` on create, `library_id` on item metadata refresh, a 409, break-glass descriptions).

#### silo-android (`86ea009226ea..0d28ea222f0a`, 3 commits, 1 later, 2 none)

- `ba99870ef` later (held): Direct HD Audio Passthrough (Android TV setting, per profile, off by default): the app packs
  TrueHD (MAT), DTS and DTS-HD into IEC 61937 itself because Fire OS's HAL silently converts them, and claims them
  only while HDMI owns the route (DTS only when the receiver decodes it; 48 kHz family only). Reason is a Fire OS HAL
  trade-off, not binding for Xbox; Bale claims no encoded passthrough.
- None for Bale: `0d28ea222` (decode Dolby audio to PCM when the HDMI sink can't bitstream it; Bale decodes AC-3/E-AC-3
  in Media Foundation and claims no passthrough), `ea88fac2f` (agent docs).

#### silo-apple (`e283572d7d34..7c584b523570`, 5 commits, 1 later, 4 none)

- `2392deb2` later (check): AetherEngine pinned to 7.82.0 (Silo-Server/AetherEngine#34, "subtitle repairs") with
  FFmpegBuild 4.1.1. Bale follows AetherEngine for playback behaviour: read the engine's subtitle changes since the
  last pin for anything Bale's subtitle path lacks (the local reference clone is at 7.70.0).
- None for Bale: `3f84eacb`, `6674adfc`, `ed12daa1` (iPhone/iPad only), `cf7bd9c7` (agent docs).

#### silo-server (`54a6b450a6b9..db2ac8d8ba16`, 12 commits, 1 later, 11 none)

- `61f6703ea` later (check): with video and audio transcoding both off for an account, the planner passes over routes
  that convert audio (surround bitstream conversion included), refuses a version with no other route with
  `audio_transcoding_disabled`, and the server's alternate-version fallback finds a version whose audio plays as it
  is, keeping the selected audio language. Server-side; Bale keys on no refusal reason, so check once on the console
  with such an account.
- None for Bale: 11 commits.
  - Contract changes Bale doesn't use: break-glass sign-in policy (`bf28caf02`, descriptions), library-scoped item
    metadata refresh and initial library providers (`80b6c9869`).
  - Server-side, Bale benefits as is: intro markers (`431c94e5a`, `db2ac8d8b`), NFO edits after a match
    (`0462d07ea`), poster overlay audio codec (`160465c75`), smart collection rules (`fc9476cd0`), Recently Added
    performance (`8ab17fb6e`).
  - Push relay retries (`7fc2ead30`), web only (`508cd658c`), agent docs (`411711cd6`).

#### silo-roku (`517d9ed856ad..c3223d5bcb01`, 1 commit, 1 none)

- None for Bale: `c3223d5` (submission rules moved to the README).

### 2026-12-12

Four act items: connection recovery (`connection_recovery_v1`, shipped by all three TV apps), farm avatars, the
library "#" jump, and the stream token that moved into transcode URL paths. The contract gains
`PlaybackConnection.retest_after`, `ProfileCollection.farm_avatars_supported`, the path-token transcode routes and
trickplay library fields.

#### silo-android (`3d6faa0b4a0d..86ea009226ea`, 3 commits, 2 act, 1 none)

- `83e28c8e4` act: `connection_recovery_v1` headroom recovery and `retest_after` (see Open items).
- `86ea00922` act: farm avatars in New Profile on Android TV, DiceBear dropped (see Open items).
- None for Bale: `000ae7fc8` (child profiles send diagnostic reports to their own server; Bale sends none).

#### silo-apple (`aba699460ad4..e283572d7d34`, 9 commits, 2 act, 1 later, 2 consider, 4 none)

- `37650bd7` act: `connection_recovery_v1`, as Android, plus HLS `plan_summary` throughput (see Open items).
- `509b94f3` act: farm avatars in New Profile (see Open items).
- `3799c3d5` later (check): a large design-system refactor; its tvOS behaviour changes: Detail drops a remembered
  subtitle the server can't deliver (no codec) back to Auto, Off always stands (`DetailPlaybackSelection`); the
  letter rail leaves # out; the player scrubber takes focus (Left/Right preview, Select or pause seeks, Menu
  cancels; Bale's controller map is its own). Check Bale's Detail with a codec-less subtitle track.
- `e283572d` consider: the Resume button is shaded to show playback progress.
- `217df2f3` consider: top-menu dropdowns drop their repeated heading.
- None for Bale: `6705abb9`, `39322a6d` (iPhone Duo), `6741c943` (cross-platform fixes and dead code), `b11c9304`
  (child-profile diagnostic reports).

#### silo-server (`6ffa6f59d667..54a6b450a6b9`, 46 commits, 4 act, 1 later, 1 consider, 40 none)

- `c219110a7` act: escalating learned-limit TTLs, `retest_after`, headroom recovery (see Open items).
- `118226ed7` act: farm avatars replace generated ones; `farm_avatars_supported` (see Open items).
- `c988df0e0` act: `name_prefix=#` returns the # titles; Bale sends `0-9` (see Open items).
- `ac5997c57` act: the stream token moves into the transcode URL path (see Open items).
- `0b35108ba` later (held, shuffle): shuffled unfinished-episode cards carry `position_seconds` and
  `duration_seconds` (playback still starts at 0). Bale has no shuffle.
- `27c37c6fd` consider: web season posters show episodes left from `watched_count`/`unplayed_count`.
- None for Bale: 40 commits.
  - Contract additions Bale doesn't use: admin Problems insights (`e0fef3293`), trickplay import with
    `trickplay_generate` / `trickplay_sidecars` (`d14f9ff28`), descriptions only (`83e0f7e35`, `22eeb73a3`,
    `6677e714f`).
  - Already right in Bale: SRT cues end at a whitespace-only line (`8bfdc0950`; `srt.rs` trims first), numbered
    opening and ending songs as intro markers (`b2f8541e3`; server markers).
  - Diagnostic reports from child profiles (`83e0f7e35`), Date Viewed estimated totals (`6a694f48f`), Infuse sign-in
    limits (`79eff330b`), onboarding (`ca4d2d9bc`, `d41d7d5f2`), jellycompat (`c9a3375ab`, `fbf9809d4`, `c4c47ecb5`),
    Matroska keyframe walks (`03ce7b197`), shared Home row cache (`02a9a0f6e`), scanner, metadata and artwork
    performance (`9fa1b5d94`, `b528b7da4`, `f2e1e62ea`, `50ba8ae31`, `78bc8dc1f`, `35684427c`, `22eeb73a3`,
    `54a6b450a`), plugins (`e44b2f1e5`, `41318d8d8`), Mac nodes (`6677e714f`), tracing (`7d7d10780`), tests and deps
    (`457c74323`, `c9025ea3d`, `979551186`), web only (`9116cae9e`, `dc6076e86`, `cc4bf482b`, `b849bfc05`,
    `804c0a49f`, `79c91e66d`, `98e8a61e4`, `50c895da0`, `22dcd141c`, `f23f7ae8d`, `1835d0f1d`).

#### silo-roku (`be84365bd9e0..517d9ed856ad`, 3 commits, 2 act, 1 none)

- `d28d7e2` act: `connection_recovery_v1`; a playback start and connection read wait up to 1000 ms for a queued
  `plan_summary` (see Open items).
- `517d9ed` act: farm avatars for a new profile (see Open items).
- None for Bale: `1cd8780` (hosted diagnostic reports only from adult profiles).

### 2026-12-11

One act item: name the app in the User-Agent, as Android now does. The rest is iPhone layouts, an Apple TV Home fix Bale
already matches, and server hardening. The public contract gains only the optional `keyword_rules` search capability.

#### silo-android (`974ac543b346..3d6faa0b4a0d`, 4 commits, 1 act, 1 later, 2 none)

- `ca4f096fa` act: a Silo User-Agent with the app version on every request, reduced to the product name off the
  user's own server (see Open items).
- `3d6faa0b4` later (held, subtitle search): the player's subtitle search results, pending search and download are
  tied to the media file and cleared when the next episode starts in place; before, a pick stored the previous
  episode's subtitle on the new one. Bale has no subtitle search yet.
- None for Bale: `bf385ce34` (Android's reported decoder bitrate is sent only for H.264, since the server refuses to
  direct play above it; Bale reports no Android-style table value, and the caps it does claim are its own measured
  software and rav1g envelopes), `41f247402` (distinct mDNS names for SiloCast and pairing; Bale advertises neither).

#### silo-apple (`67d78d712972..aba699460ad4`, 4 commits, 4 none)

- None for Bale: `aba69946` (tvOS Home draws episode stills only for Continue Watching and Next Up, posters for
  every other row; Bale's `BrowseFeed.IsProgressRow` / `CardMenu.IsProgressRow` already choose by the progress row, and
  a books' `next_in_series` row stays a poster row), `a83a9dcc`, `7c28d3fb` and `fb11890c` (iPhone Duo, iPad and
  audiobook player work).

#### silo-server (`57a91105d7b9..6ffa6f59d667`, 22 commits, 1 later, 21 none)

- `4b5817d9f` later: rule groups accept `keyword` (is / is_not), advertised by `keyword_rules` on the search
  capabilities, a schema Bale generates. Optional and only useful to a rule editor; goes with the next `SILO_REF` bump.
- None for Bale: 21 commits.
  - Your Requests and Recently Requested Home rows (`400a9cf2c`): ordinary sections, so Bale shows them, and its Add
    row list takes them from the server's gallery (`HomeSectionsFeed.RecipeChoices`).
  - Local FFmpeg and ffprobe are held to the cataloged containers (`1fa99d8bb`), embedded subtitle reads have a byte
    limit (`699752060`), and AI translation refuses synthetic language tags, with 20 translate jobs an hour
    (`77921ca5e`; Bale doesn't request translations). No client change.
  - Uploading or removing another profile's avatar now needs the household manager (`82d41b908`); Bale generates
    neither route, it only picks presets.
  - Live admin playback positions (`6ffa6f59d`, admin contract only), local artwork across libraries (`b01aef1f3`),
    SVG checks (`045245e9a`), plugin proxy paths (`6f4f8bf99`), LAN discovery answers (`46a3e2df0`), jellycompat and
    Audiobookshelf (`d1748be38`, `ebae1bb2e`, `160fc5796`, `f165e78c9`), Mac nodes (`2126053c7`, `6fe738191`,
    `dfe65b324`), web only (`8afe4add6`, `34093f6cd`, `9d9aa5a2c`) and tests (`b43a179f9`).

### 2026-12-10

No act items. A server-only day: HTTP compression and conditional requests across the API, mostly
`[NBR]` performance work, plus transcode-node pairing for Macs, metadata fixes and web fixes. The commits up to
`a11f53a24` are already inside the pinned contract (`SILO_REF`); the two after it change no OpenAPI, so no bump is
needed for this review.

#### silo-server (`82d2a3b42652..57a91105d7b9`, 44 commits, 1 later, 1 consider, 42 none)

- `612faeb84` later: NVENC tone-mapped HLS now forces IDR keyframes on segment boundaries, so segments match the
  2 s the playlist lists (before, they were cut on the 60-frame GOP, 2.5 s at 23.976 fps). Bale's Rust HLS reader
  (`hls.rs`) benefits without change; a console check needs a server with the NVENC tone-map path (Held).
- `410ea7d28` consider: the web item page shows the text title when the logo image fails to load; Bale's Home
  marquee and player-start logo could take the same fallback (not checked).
- None for Bale: 42 commits.
  - Compression: native API JSON and text (`router.go`), HLS playlists (`f0847b43f`, including the proxy and node
    relays), text subtitles with weak ETag, 304 and Range (`953def7e1`), capability docs and `openapi.json` with weak
    ETags and 304 (`87f9fed04`), static web files (`07d17aaa6`), shared negotiation and a HEAD fix (`3bfa9ec66`).
    The server compresses only when `Accept-Encoding` asks (zstd, br, gzip; identity when the header is missing or
    the body is under 256 bytes). Bale's .NET API clients offer gzip, deflate and br (`SiloConnection.cs`) and decode
    them; sign-in and probes use bare handlers and the Rust core's ureq has no compression features, so HLS
    playlists and subtitles stay identity. Bale sends no `If-None-Match` or HEAD. Adding zstd to any offer would
    need a decoder.
  - The events socket skips permessage-deflate below 256 bytes (`e5e8f3c6d`); Bale's socket never negotiates it.
  - `d7c255e82` removes `keywords` from catalog cards (breaking schema change, already in the pin; Bale never read
    it).
  - Continue Watching drops episodes with no file left (`1820921c9`) and See All opens for home rows filtered on
    watched state instead of 422 (`388e74dd8`): server fixes Bale picks up as is.
  - The web now starts a new playback session when progress answers 404 `not_found` (`57a91105d`); Bale already
    renews on that answer (`PlaybackSessionLoss.cs`, `PlayerPage.SessionRenewal.cs`).
  - SDR transcode presets (`playback.transcode_preset`, speed / balanced / quality) and SDR encoder tuning for five
    backends (`e0acb58ba`, admin setting, public contract unchanged), an episode date-added rule fix (`0db2db666`;
    Bale filters only on year), intro detection of numbered OP chapters (`670b24aa7`), jellycompat (`327cc5f67`,
    `61ac90665`), Audiobookshelf (`6a35a1c8c`), image colour profiles and rotation (`fd58ede8f`), Mac transcode
    nodes (`29925f77c`, `a10fb599e`, `c0836268a`), metadata (`067bbeb4c`, `9abccc627`, `fe082da8c`), server and
    storage performance (`2d07926d6`, `3c5053e7b`, `62520366b`, `d425d4b71`, `58f6c0556`, `9aa6187b3`,
    `319118521`, `47b4bfa68`), Go 1.27.5 (`696a87a02`) and web-only work (`034f9f33c`, `2a4064eb4`, `8c5179aad`,
    `f0daf2471`, `717957280`, `1017ae5a4`, `7e9568982`, `0172ca426`, `03adf5cbb`, `a11f53a24`).

### 2026-12-09

One act item: subtitle brightness set separately for SDR, HDR and Dolby Vision (settings contract revision 32),
shipped together by Android TV, tvOS and the web. The rest is server-side artwork and avatar caching, metadata
Identify fixes and dependency moves. The OpenAPI contract is unchanged for the paths Bale generates; the new key is a
settings-manifest value, so no `SILO_REF` bump is needed for this review.

#### silo-android (`c568e0df7620..974ac543b346`, 1 commit)

- `974ac543b` act: per-dynamic-range subtitle brightness (see Open items). Settings rows SDR / HDR / Dolby Vision
  with their own "Only on This Device", Reset and a preview that follows the focused row; the TV HUD lists the range on
  screen first. The range comes from the decoder's output format per mount (kept across a reused codec, so a Profile 8
  title decoded as HDR10 reads HDR, not Dolby Vision), checked against the display probe. Text cues scale their
  colours (alpha kept), bitmap cues go through a colour matrix, libass dims through its layer.

#### silo-apple (`baef1eab3eb6..67d78d712972`, 2 commits, 1 none)

- `66a39467` act (same item): tvOS Settings › Subtitles gains a Brightness section (picker 10-100% in 10% steps plus
  the current value, a low-legibility warning below 30%, `SubtitleBrightness.lowLegibilityThreshold`) and the
  tvOS HUD a brightness dialog for the playing range; server burn-in keeps the delay and style controls but hides
  brightness; AetherEngine's `dynamicRangeState` reads SDR on a display not eligible for HDR.
- None for Bale: `67d78d71` (iPhone Duo layouts).

#### silo-server (`b121178c303e..82d2a3b42652`, 12 commits, 11 none)

- `165d89ec9` act (same item): the `playback.subtitle_brightness` contract (revision 32, schema
  `subtitle-brightness.json`, conformance cases: content scopes ignored, device object replaces the profile's) and the
  web's controls and dimming.
- None for Bale: 11 commits. Image links now hold one URL for 72 hours with long cache headers on catalog art and
  thumbnails (`79dba1fcb`), Jellyfin-protocol images likewise (`0a2b4f137`), avatar uploads are versioned with a
  week-long private cache (`82d2a3b42`; the profile reference shape is unchanged, so Bale's avatar URLs keep working);
  any URL-keyed image cache in Bale simply hits more often. Artwork storage sweep race (`b55bca0a0`), Identify
  corrections dropping the previous match's artwork, seasons and episodes and keeping the corrected IDs (`9ca3cb995`,
  `cb3274fc8`, `f109193e2`), the Audiobookshelf socket on socket.io v3 and shunpike v0.2.0 (`656dc0177`; Bale's events
  socket is not socket.io), silo-ffmpeg 8.1.3-silo4 (`43ab89ada`), web ChatGPT provider listing (`24f8cd649`) and test
  cleanup (`76be4b251`).

### 2026-12-08

No act items. tvOS sped up and animated Silo Control handoffs (held until Bale builds a Cast/Control receiver), stopped
calling an unreachable server's refresh a lost session (Bale already does that), and kept Watch Party guests in the
room across an episode change. The server added live server-collection allowances for limited profiles, ratings in
history imports and the Silo FFmpeg build for server tone mapping. The contract changes only admin paths, the new
`/api/v2/profiles/{id}/allowed-collections` routes and history-import run fields, none of which Bale generates, so no
bump is needed for this review.

#### silo-apple (`e7a40904c3b0..baef1eab3eb6`, 3 commits, 2 none)

- `ba75d26e` later (held): Silo Control. The tvOS standby screen and player overlay show animated loading and
  switching feedback until the first frame, and launches skip the approval round trip when the phone acts as the TV's
  own server and profile (fenced by server, profile and launch generation), with cached endpoints, a LAN
  `handoff_approved` poll wakeup and immediate state pushes. Take these rules if Bale builds the receiver (Cast
  standby waits for the player).
- None for Bale: `feb21351` (a refresh that can't reach the server now surfaces a network error instead of "Session
  expired"; Bale's `SiloClient.RejectsRefresh` already expires the session only on 400/401/403, as Android's
  `AuthInterceptorImpl.kt`), `baef1eab` (Watch Party covers keyed so guests stay in the room; Bale has no Watch Party).

#### silo-server (`6df59a66e30c..b121178c303e`, 6 commits, 6 none)

None for Bale: 6 commits. Server collections can be allowed live for a limited profile, smart members included
(`ed843611f`; admin and web, plus profile `allowed-collections` routes no TV app uses; what a profile may see reaches
Bale through the catalog as it is). History imports bring the source account's ratings from Plex (`eaf3aef79`) and
Jellyfin (`c7109911b`). Server transcodes use the Silo FFmpeg build for tone mapping, GPU text-subtitle burn-in and
Dolby Vision scaling (`7d7e0b0ce`); Bale's v3 transcodes get it as it is. Chapter and marker thumbnails no longer
time out on a two-thread decoder cap (`b121178c3`). Test suite cleanup (`4a74788ae`).

### 2026-12-07

No act items. Only silo-server moved: server-side transcode and tone-map fixes, admin quotas and screens, and
database, worker and cache footprint work. The contract changes only admin direct-connection paths Bale doesn't
generate, so no bump is needed for this review.

#### silo-server (`835131fe1305..6df59a66e30c`, 12 commits, 12 none)

None for Bale: 12 commits. Server-side only, reaching Bale without client work: hardware tone mapping probed on the
render node GPU detection verified instead of always the first one (`db0fd9478`), and tonemapx without a redundant
zscale, a pinned CUDA peak and HDR scaled before subtitle burn-in, with Intel Dolby Vision text subtitles scaled after
the RPU reshape (`6df59a66e`); Bale's v3 transcodes get these as they are. Server admins are never capped by a request
quota (`bb9db04f1`; Bale reads the server's request state and only words a `quota_exceeded` refusal). Paths Bale
doesn't use: Jellyfin-protocol transcodes on the configured `hw_device` (`28093570c`), the admin Direct connections
screen's offered addresses and paged, searchable peers (`a6aeeb8e9`, admin routes only), MDBList Custom Order in the
web collection editor (`42f1d3b02`). Server internals: artwork GC prefixes (`92cd9bd27`), PostgreSQL, pool and
Meilisearch defaults (`ea2b80bc9`), bounded FFmpeg threads for chapter thumbnails, silence and subtitle sync
(`77cc29e2e`), catalog facet and frame-poster queries (`a4272eacf`), worker polling (`b40a59038`) and Redis pub/sub
(`8fa5057c0`).

### 2026-12-06

One act item: multi-episode files. The server now folds a file holding several episodes into its first episode's row
(`episode_number_end`, `spanned_episodes`), and Android TV, tvOS and Roku show the range code, an episode count,
per-episode description tabs and range-wide Play labels, and route a folded episode to its row. The rest is startup
latency work on every client and the server, server-side intro-marker, calendar and collection-paging fixes, and
admin paths Bale doesn't generate. The contract adds the multi-episode fields, admin per-profile catalog, collection
and avatar routes, named allowance refusals and declared 409s on collection item and sync operations.

#### silo-android (`ecd342310d9a..c568e0df7620`, 2 commits)

- `ad1e17c33` act: multi-episode rows on the TV season rail and hero (range code, first episode's title, "N episodes"
  tag, description tabs below the synopsis that focus selects, Play/Resume naming the range, a folded entry episode
  resolved to its row on every next-up refresh and kept through a stale season list) (server `ff0effd07`).
- `c568e0df7` later (check): player startup. Capabilities and the account are cached 10 min on a monotonic clock
  and dropped on any refused start; the active profile (track preferences) is read fresh beside `/watch` at every
  start, the cached copy only on failure; a settings scope not yet refreshed in this process is awaited before the
  start; media origins are prewarmed per origin; On Deck loads after the first frame. Check that Bale's start reads
  preferences and settings fresh, so a change on another client applies to the next start.
- `c568e0df7` consider: a server transcode starts on a 1.5 s buffer cushion (direct play and remux keep 500 ms),
  since a fresh transcode runs only a little ahead of real time (Media3 load control).

#### silo-apple (`d06d51e58b2a..e7a40904c3b0`, 3 commits)

- `45978a13` act (with Android `ad1e17c33`): tvOS's port. The hero's episode tabs scroll sideways and keep the
  selected tab in view, focus returning to them lands on the selected tab, an untitled later tab reads "Episode 5";
  Up Next and the return from the player find the row that plays a folded episode, so playback started on E16
  advances to E17; the More menu and player Up Next card name the range.
- `e7a40904` later (with Android `c568e0df7`): settings are reused at start only after a complete refresh of the
  same scope within 5 minutes (stamp retired when a refresh starts; overlapping refreshes share one answer);
  seek-bar previews and catalog detail deferred to the first frame. AetherEngine pinned to its main `db3125af`.
- `e7a40904` consider: a 4 MiB / 2 s demux probe for network Matroska and MP4 sources taken from a v3 plan (MPEG-TS
  and M2TS keep the engine default, since their stream parameters are only in packets); compare with Bale's FFmpeg
  probe settings if start time matters.
- `af40a03d` consider: smoother Detail navigation on older Apple TVs (one scroll choreography for movie and series
  pages, focus bookkeeping kept out of page bodies, hero laid out in fixed slots). Performance and motion on tvOS;
  Bale's spec decides its Detail layout.

#### silo-server (`cdf344f9d238..835131fe1305`, 21 commits, 20 none)

- `ff0effd07` act (with Android `ad1e17c33`): `listSeasonEpisodes` and `listCatalogItemEpisodes` fold a
  multi-episode file's episodes into the first one's row (`episode_number_end`, `spanned_episodes` with
  `SpannedEpisode`), counting only files the viewer may play; marking the row marks the folded episodes. Regenerate
  and check with the pending bump.

None for Bale: 20 commits. Server-side only, reaching Bale without client work: stream startup latency for direct
play, remux and transcode (`835131fe1`; fast-start encoder threading, a one-segment lead for hardware encodes, two
for CPU encodes, gzip playlists by the shared rules), a direct-play ETag that survives inode churn and chmod
(`697c1333f`; Bale's range reads send no `If-Range`, so nothing changes for it), a default-order series' episodes
under one numbering in the Calendar (`97f88b6b3`), collection pages that continue from the last title the viewer
was shown (`4ad553ada`), and intro markers from chapters named for the intro or a numbered Opening (`538bd5295`,
`e37508b21`, `af473c2ef`, `037b843fe`). Paths Bale doesn't use: admin management of another account's profiles,
catalog, collections, avatars, allowances and home cards (`d55d6ea3b`, `5a595f686`, `36dc76dfc`, `30470148e`),
named allowance refusals (`b6516b89f`), declared 409s on collection item and sync operations (`b21744ba9`; Bale
doesn't edit collections), plugin secrets and sign-in group membership (`0bd936292`, `580cc9005`) and the admin
issue UI (`5f8e7576c`).

#### silo-roku (`cbdaf130ac9a..be84365bd9e0`, 5 commits, 3 none)

- `4a3b767` act (with Android `ad1e17c33`): Roku's port; More on a folded episode opened directly marks that
  episode, not its row, and later tabs carry the machine-translation flag.
- `be84365` later (with Android `c568e0df7`): profile preferences cached 5 min by wall clock and dropped after a
  Settings change, kept when a refresh fails; preview and next-episode reads deferred past startup.

None for Bale: 3 commits: Roku's own audio track list (selecting the plan's track on an original by language,
ISO 639-2 aliases, Dolby Digital format names; `d683b00`, `f865f45`, `88d675f`). Bale plays the planned track by
stream index.

### 2026-12-05

One act item: the server is now the authority for the default edition and version order, and all four clients
dropped their own ranking. `playback_variants[0]` is the recommended edition (an explicitly scoped file, then the
viewer's remembered edition, then standard before theatrical before other cuts, then first-part quality), and
`versions` comes in server preference order (resolution, HDR, size, first parts first). Clients keep only their
local quality cap. Bale still ranks editions by name class and quality (`formatting::opening_edition`) and re-sorts
versions (`server_order`). The contract changes in this batch are descriptions on generated schemas plus paths Bale
doesn't generate or write (`listed_ids` on profile sections, issue-tracker messages, AI usage, history import).

#### silo-android (`b15d2be29393..ecd342310d9a`, 2 commits, 1 none)

- `ecd342310` act: trust server edition and version order. `selectPlaybackVersion` (direct starts: Continue
  Watching, Up Next) takes `lastFileId` when listed, else the first file of the first edition in
  `playback_variants` (else `versions`) that fits the quality cap, else the closest known resolution above it;
  `DetailVersionSelector` loses its name classes and re-sort (server `94a3690f1`).

None for Bale: 1 commit: a Media3 direct-passthrough AudioTrack wrapper against post-seek stalls on Android TV
(`a167f0b02`, androidx/media#3407; Bale has no Media3).

#### silo-apple (`2f34274e0be2..d06d51e58b2a`, 2 commits, 1 none)

- `d06d51e5` act (with Android `ecd342310`): tvOS's port. Editions group in `playback_variants` order (merged
  presentations keep `versions` order), Auto in an edition is the first first-part file in server order that fits
  the cap; `openingFile`, `editionPreference` and `serverOrder` are gone. Also: `/playback/start` sends an audio
  ordinal only for an explicit pick (or an unsettled local one), never the echoed `effective_audio_track_index`, so
  the server can refine to an unconverted same-language track. Bale already omits audio for Auto
  (`PlaybackSelection.AudioIndex` is null; `PlaybackStartBuilder`).

None for Bale: 1 commit: iPhone foldable layouts (`4cb600af`).

#### silo-server (`a55887d319d5..cdf344f9d238`, 33 commits, 32 none)

- `94a3690f1` act (with Android `ecd342310`): the server orders `playback_variants` and `versions` and documents it
  in the contract (descriptions only); `default_file_id` is the recommended file; omitting both audio fields means
  "resolve for me", omitting both subtitle fields means Off. Regenerate with the pending bump.

None for Bale: 32 commits. Server-side only, reaching Bale without client work: credits starting on a nearby chapter
boundary and intro edges snapped to chapter edges (`e653b7375`, `9d9f6154f`), one collection order for every client
with hidden-rating sorts skipped (`887d77475`), faster Recently Added TV and episode smart collections (`f7086e4c8`,
`ef0b8564d`), damaged-file detection (`b95e521c7`), seek-preview samples past a bad H.264 packet (`c1e5ec05b`),
chapter thumbnails, metadata, backup and shutdown fixes (`33d4f2349`, `749c8a597`, `272fdfd7d`, `06109eef7`).
Paths Bale doesn't use: scoped profile section saves with `listed_ids` (`5fa38f19b`; Bale's Home layout is device
local and never writes `profile/sections`), issue-tracker message relay (`8fb1a6b17`), request-router season data
(`a88bccee6`), AI usage insights (`cdf344f9d`), history import mappings (`de31f9ec4`, `3d5acfd10`). The other 15
are web UI fixes (CJK ASS in the web player, hero logos, RTL truncation, Cinema Dark, settings pages).

#### silo-roku (`8e8628ed9c14..cbdaf130ac9a`, 1 commit)

- `cbdaf13` act (with Android `ecd342310`): Roku's port; its choice and intent code take the server's first edition
  and version.

### 2026-12-04

No act items. Android TV and the web player now draw Arabic letters in text subtitles (SRT, WebVTT) in a bundled
face that follows Font family (Noto Naskh Arabic for Serif, Noto Sans Arabic for Sans-serif and Monospace), where
the system generics have no Arabic. Bale's libass path names Arial, Times New Roman and Courier New, which carry
Arabic on desktop Windows; whether the console's copies do, and differ per family, is a console check. Neither
contract change touches a path Bale generates.

#### silo-android (`801955b20d55..b15d2be29393`, 1 commit)

- `b15d2be29` later: a text-cue group with Arabic letters draws in a bundled Noto Arabic face for the Font family
  choice (Naskh for Serif, Sans otherwise; Arabic has no monospace style); other cues keep the system generic and
  its line height; the settings previews follow (`ArabicSubtitleTypeface.kt`, `SubtitleManager.kt`; OFL notice
  shipped). Reason given: Media3's generics carry no Arabic, so every choice drew the device's own fallback, the same
  face for all three and a different one per device. Bale maps the families to Arial / Times New Roman / Courier
  New for libass (`SubtitleTextStyle.FontNameOf`); the libass probe's Arabic case (`ass/probe.rs`) only tries
  Arial. Check on the console that Arabic cues render and change face between Sans-serif and Serif before
  bundling anything.

#### silo-apple (`7bb5181b16fb..2f34274e0be2`, 3 commits, 3 none)

None for Bale: 3 commits: CarPlay audiobooks (`470637fc`), a source/version picker in the series download sheet
(`b81e02ff`) and account/profile scope checks on download lookups (`2f34274e`). Bale has no downloads or audiobooks.

#### silo-server (`e3047ba465c5..a55887d319d5`, 6 commits, 5 none)

- `d6303632e` later (with Android `b15d2be29`): the web player's port of the Arabic subtitle faces.

None for Bale: 5 commits: an encoded transcode tells a parallel prefetch (Roku keeps up to five segment requests
open, up to two out of order) from a seek instead of restarting FFmpeg (`fc871288e`; Bale's Rust HLS reader fetches
one segment at a time, in order), the keyframe-group container split ahead of MPEG-TS copy groups (`79057b267`,
fMP4 unchanged), batch download version tie-breaks (`83a3738ed`), access groups from sign-in provider groups
(`a55887d31`; its contract change is admin paths and schemas only) and the Audiobookshelf 2.38 API (`f898069be`; its
contract change is the node worker protocol only). capabilities_v3, HLS, audio, subtitles, auth, profiles and
progress are otherwise unchanged.

### 2026-12-03

One act item: titles should open in the library they were picked from. With the server's "Show versions from all
libraries" setting off (`catalog.scope_versions_to_library`), a detail read sent with `library_id` lists only that
library's versions; all three TV apps now also send it from a Home row whose section names one library (server
`library_id` on `Section`), and Bale sends it nowhere. The server also lets a client narrow its DV8 base-layer claim to
the compatibility IDs it has shown to work. The contract adds `Section.library_id` on a generated path: regenerate
and check.

#### silo-android (`9a443da16dc3..801955b20d55`, 2 commits, 1 none)

- `801955b20` act: Home rows whose section carries `library_id` (e.g. "Recently Added in Movies 4K") open their
  movie, series, episode and Continue Watching cards in that library, as a library page does; rows over several
  libraries or none open as before; Play, card menus and Explore all unchanged (server `9756c9cdd`). Bale's
  `DetailFeed.LoadAsync` never sends `library_id`, from Home or a library page.

None for Bale: 1 commit: a Ruby dependency bump (`50bb20e0e`).

#### silo-apple (`199deab110b6..7bb5181b16fb`, 4 commits, 2 none)

- `5afe0e71` act: tvOS's port of the same single-library Home row change (with Android `801955b20`).
- `7bb5181b` act (with the item above): when versions are scoped to the opening library, the Edition/Version menus
  list the catalog read's files with `/watch`'s fields for each, not every file `/watch` returns; a catalog read
  with no versions (an episode with no file in that library) still lists all of `/watch`'s. A saved position on a
  cut the page doesn't list no longer carries to the listed cut (`ItemDetailViewModel.swift`,
  `DetailVersionSelection.swift`). Bale has to do the same once it sends `library_id`.

None for Bale: 2 commits: the iOS/macOS active-server mirror at launch (`e676684c`) and a Ruby dependency bump
(`ed03b31b`).

#### silo-server (`cf67b46d5d50..e3047ba465c5`, 40 commits, 38 none)

- `9756c9cdd` act: a section whose filter names exactly one library the viewer can open carries it as
  `library_id` (Home sections, layout, section items and library section reads); send it as `library_id` when
  opening that section's cards so `catalog.scope_versions_to_library` applies (docs/catalog-api.md, "Library-scoped
  version lists"). Regenerate and check: `Section.library_id` is new in the contract.
- `33d2291f2` later: `client_dv8_base_layer_fallback_v1` may name the base-layer IDs its executor presents in
  `dv8_base_layer_compatibility_ids` (only when the server advertises `dv8_base_layer_compatibility_ids_v1`; an
  older server refuses the unknown field); absent keeps all of 1/2/4. Roku keeps the claim off until it can narrow
  it to ID 1. Bale's `tone_map.rs` takes 1 (PQ), 2 (SDR) and 4 (HLG), so nothing to narrow today; name the list if
  HLG base layers on an HDR display stay unverified.

None for Bale: 38 commits: admin-announced direct-connection endpoints and the outside-reachability readiness row
(`7eb36f303`, `e3047ba46`; Bale has no direct connections), CORS on the native API for pages on other origins
(`20cdf41f8`), NVENC frames-context changes and transcode node logs inside the server (`7f1acaeed`, `ea6791d56`;
their contract change adds source dimensions to admin transcode schemas), markers sharing and detectors, search sync,
catalog/sections/themesong performance, webhook sync, Jellyfin compatibility, the API bench, the credits tail pass
and web UI fixes. capabilities_v3 otherwise, HLS, audio, subtitles, auth, profiles and progress are unchanged.

#### silo-roku (`1b1e31f8e848..8e8628ed9c14`, 6 commits, 3 none)

- `1c47941` act (with the item above): Roku's port of the single-library Home row change.
- `bc1f5b9` act (with the item above): a library row's Explore all page carries the section's own library (not the
  page's, since a collection section can mix libraries) and opens its cards with it; Home's row page sends none.
- `bb51356` later: contract fixtures from server `33d2291f2`; Roku already sends the DV8 ID list and waits for the
  advertised feature.

None for Bale: 3 commits: Roku's late join on a growing copy-remux playlist (`4561dc1`; Roku treats the EVENT playlist
as live; Bale's Rust HLS reader starts where asked, and already names the Auto subtitle at start), test-media docs
(`49a9f88`) and CI (`8e8628e`).

### 2026-12-02

No act items. Android TV now shrinks ASS scripts above the player controls instead of letting them clip, and tvOS
replaces the On Deck "Up Next" after a finale or movie with a "You've finished" screen; both noted for later. The
server lets an account that may not transcode play another version instead of refusing. Only admin paths changed in
the contract.

#### silo-android (`be26d2e2e5f0..9a443da16dc3`, 3 commits, 2 none)

- `c6add66c0` later: while the controls or the subtitle quick picker are up, the libass layer keeps its full frame
  and is scaled evenly about its top centre until it ends above the controls, so the whole script shrinks in
  proportion (dialogue no longer clipped, Top/Lower Third no longer squashed); the quick picker hides the caption
  layer as the settings HUD does (`TvPlayerScreen.kt`, `LibassBridge.java`). Bale moves the whole subtitle layer
  up 190 px instead (`PlayerPage.Controls.cs` `UpdateSubtitleLift`), so ASS dialogue stays readable but a sign at
  the top can move off screen; console check with a top-placed ASS sign before copying the scale.

None for Bale: 2 commits: Library Browse grid prefetch and locale caching (`cf81afafd`, Compose-only) and playback
speed with Media3 passthrough or tunnelled audio (`9a443da16`; Bale has no speed control and claims no passthrough).

#### silo-apple (`b4da090b80b9..199deab110b6`, 1 commit)

- `199deab1` later: with nothing after the item that ended, the Up Next screen no longer puts the first On Deck
  title in its hero slot as "Up Next" with Play Next Up and "Auto-play is On"; it reads Finished and "You've
  finished <series or movie>", only once the end credits (where the server counts it watched) or the end of the
  file is reached, never for a stream that stops short; On Deck stays in its own row (`PlayerView.swift`,
  `PlayerViewModel.swift`). Bale's Up Next (`PlayerPage.UpNext.cs`) shows only a next episode and never offers On
  Deck, so it has nothing to unlearn; a finished screen waits for Android TV.

#### silo-server (`a292b73f7e1c..cf67b46d5d50`, 16 commits, 15 none)

- `cf67b46d5` later: with transcoding off for the server or the account, a version that needs a video transcode
  (and a Dolby Vision source whose metadata can't be stripped) is refused as `transcoding_disabled`, which now starts
  the alternate-version fallback when another version plays as it is. Server-side; Bale omits
  `allow_alternate_versions` except on its client-managed range claim (`PlaybackStartBuilder`), so it gets the
  fallback by default. Console check with a transcode-off account when one is set up.

None for Bale: 15 commits: transcode deinterlacing on NVENC/QSV/VAAPI (`b61570ff0`) and GPU burn-in of bitmap
subtitles with its CPU fallback (`510059fb2`, `24d2e5851`), all inside the server's transcode graphs; chapter
thumbnail tone mapping, the Edit Metadata redesign and its admin listing API, catalog seeding, scoped series sync,
section preview errors, Connect Apps, telemetry, Jellyfin compatibility, the API bench, tests and web dependencies.
capabilities_v3, HLS, audio, auth, profiles and session contracts are unchanged. The contract changes add only
`/api/v2/admin/metadata/items` and admin image-lock fields, which Bale doesn't generate, so no bump.

#### silo-roku

No new commits.

### 2026-12-01

One act item, from both sides: a session the server lost or ended other than by an administrator now answers 404
everywhere (progress, replan, and since today every media request), and Android TV renews it from the current
position, keeping a pause; Bale shows "Playback failed" or keeps ticking. Android TV also merged its port of the
timed Skip Recap / Skip Credits pills (existing open item). No contract changes.

#### silo-android (`cb588a39f6e9..be26d2e2e5f0`, 9 commits, 7 none)

- `64b73d366` act: sequenced progress now checks for a missing session before counting failed ticks: a 404
  `playback_session_not_found` (or a v2 `not_found` with a code; an empty-code proxy 404 is ignored) after a server
  restart or eviction renews the session from the current position, and a renewal keeps the player paused when the
  viewer was paused (#1106). The same change journals the exit position straight into the sequenced stop during an
  outage and makes replan retries interruptible. Bale's `PlaybackProgressReporter.RunAsync` stores a 404 as
  `LastProgressError` and keeps ticking, so a server restart mid-film leaves progress unsaved until the next start;
  its stop already journals the final position before sending.
- `bf1c795d7` act (existing item): Android TV's port of the timed Skip Recap / Skip Credits pills has merged (10 s
  for every skip pill, the returned untimed pill reachable by Up from the scrubber, a timed-out pill dropped when
  playback moves to another range). Updates the 2026-11-27 open item: build from Android's `IntroAutoSkipController`
  now, not only Apple's table.

None for Bale: 7 commits. Checked and none: `be26d2e2e` (episode poster cards lead with the series name and
caption "S01E02 • Title" on one line; Bale's `BrowseFeed.ToCard` already does), `27ac60e8d` (subtitle sync
without a video reload, in-place subtitle adoption when a legacy `original_http` token rotates; Bale has no
subtitle sync control and draws subtitles apart from the video), `1c287a679` (Media3 4K/DV buffer sizing), `010e67f78` (Media3 DV7 transformer and per-mount
decoder state), `536a14f36` (Media3 retry of mid-body TLS/HTTP2 drops, which Bale's Rust readers already retry within
their outage budget), `5cf6a9ba7` (Android audio-route debounce for `output_route_changed`, which Bale never sends) and
`b14d66be1` (the Android libass bridge).

#### silo-apple

No new commits.

#### silo-server (`bc17dc056d58..a292b73f7e1c`, 56 commits, 51 none)

- `60ee5122` act: media requests (stream, HLS manifest and segments, subtitle sidecars, fonts) for an ended session
  now answer as progress and replan do: 410 `playback_session_ended` only after an administrator's or the paused
  timeout's end, 404 for any other end (idle expiry, the client's own stop, an abort), a retryable 503 when the server
  can't read how it ended. A proxy node and an `st`-only request still answer 410 for every end, so clients confirm a
  media 404 or 410 with a replan or progress post before leaving; a 404 means "start a new attempt at the saved
  position". Bale's Rust reader retries a media 404 as transient (`range_stream.rs` `retryable_status`), the single
  failure replan then gets a 404 and shows "Playback failed", and the heartbeat ignores a progress 404. The 410 leave
  path is in place (`PlaybackServerEnd.cs`). Same item as Android `64b73d366`.
- `9a969017` later: a `track_change` that only switches a client-drawn subtitle over `original_http` keeps the
  playing `stream.url` and `expires_at`, a proxy URL with its token in the path included. Bale already swaps only the
  overlay when the URL path is unchanged (`PlaybackReplan.KeepsTransport`), so proxy-node direct play now takes that
  path too; console check on a proxy node when one is available.
- `4a58598c` later: a movie leaves the watchlist when a heartbeat or `POST /sync/progress` marks it watched, not only
  on stop. Server-side; a Home watchlist row may be stale until Bale's next refresh.
- `8fcf75f8` later: `GET /catalog/filters` lists resolutions highest first (4320p … 480p) instead of text order. Bale
  shows the server's order (`LibraryFacet.Resolution`); console check of the filter.
- `a4c93f3d` later: favorites and watchlist cards title an untitled episode "Episode N" instead of an empty string.
  Server-side; Bale's Detail has the same fallback.

None for Bale: 51 commits: web admin UI, accessibility and translations, Jellyfin compatibility, webhook sync,
backup, task manager, logging and telemetry, chapter thumbnails, intro markers, node pool health, plugins, the
downloads preparation queue, metadata matching, auth refusal logging, the events-socket recheck timing (`2ec1c4d9`;
Bale has no events socket) and a movie subtitle search 500 (`bb7dff8a`; Bale has no subtitle search).
capabilities_v3, transcode/remux decisions, HLS, audio, auth, profiles and session contracts are unchanged. No commit
touches `contracts/`, so the pinned OpenAPI needs no bump.

#### silo-roku

No new commits.

### 2026-11-30

No act items. Android TV's Detail hero row now remembers the last focused action, as Apple TV and Bale already
do, so Bale's deliberate deviation there is now plain parity. The server adds per-series and per-library
episode orders (a provider's DVD, absolute or alternate order, one absolute season, or seasons arranged by hand)
that renumber stored episodes while keeping their content IDs; season and episode payloads keep their shape,
and only an optional `episode_order` label lands on a series' detail. It also adds viewer issue reports
(`/issues`, web only so far). Nothing changed in playback planning, HLS, subtitles, sign-in or progress.

#### silo-android (`b7c0412af6b4..cb588a39f6e9`, 1 commit, 0 none)

- `cb588a39f` deviation (now converged): Up from the body or a season chip, and entry into the hero row, return
  to the hero action last focused (Start Over, Edition, Version, Audio, Subtitles, Watchlist, More), else Play,
  "matching tvOS"; Android's old selectorFocus (always Version) is gone. Bale's `DetailHeroFocus` already does
  this from Apple `067e6cee`, so the AGENTS.md "Detail hero row memory" deviation can be reworded as parity. One
  small difference: a remembered Edition that is hidden for a moment falls back to Version on Android, to Play
  in Bale (Apple falls back to Play); keep Bale's.

#### silo-apple

No new commits.

#### silo-server (`5d0006f6b26a..bc17dc056d58`, 146 commits, 141 none)

- `7ef5a25e5` later: a series can take its own episode order (a TVDB season type or TMDB episode group), a
  layout (`seasons`, `absolute`, `custom`) and a file order, and a TV library can follow one provider's order
  (`d576e85fd`, `f26400b4e`). A metadata refresh then renumbers the stored episodes (`aa5e959a1`). Client
  payloads keep their shape: seasons and episodes still carry `season_number` / `episode_number`, now in the
  shown order, and the season episode list is still unpaged. `absolute` puts every regular episode in one
  season numbered 1…N, with specials apart, so a long series arrives as one season of several hundred
  episodes. Bale reads the numbers from the payload and `EpisodeCode.Format` keeps every digit (`S01E1045`).
  Worth a console check of the Detail episode rail (load time, memory, focus restore) on such a series once
  a server has one.
- `850041cda` later: `CatalogItemDetail` gains an optional `episode_order` (`SeriesEpisodeOrder`: `provider`,
  `order_id`, `order_name`, `layout`, `file_order`, `custom_arrangement`), present only on a series' own
  detail while an admin chose an order, so a client can label it ("TVDB DVD Order · Absolute"). Only the web
  admin dialog reads it so far, and Bale shows no such label. Regenerate and check at the next pin move
  (additive on `/catalog/items/{id}`); show a label only if the TV apps do.
- `4d020f91d` later: an admin can arrange a series' seasons by hand (`custom` layout): regular seasons are
  numbered 1 to N without gaps, 0 holds specials, each with its own title, description and uploaded poster.
  Bale draws season titles and posters from the seasons payload, so nothing changes; the admin paths are
  ungenerated.
- `ed9919d0b` later: people can report a problem with a movie, series, season or episode from its menu or the
  player. New profile-scoped `/issues/status` (the feature switch: `state`, `allowed`, `categories`,
  `comments_supported`), `/issues`, `/issues/{id}` and `/issues/{id}/{comments,reopen,resolve}`. A create
  takes a client `submission_id`, a target, a category, and optionally `media_file_id`, `position_ms`,
  `playback_session_id` and `client_observations` (`decode_engine`, `dropped_frames`, `subtitle_delay_ms`).
  Web only so far; Bale has no report action. Take it when the TV apps add one; Bale already holds the
  session id, file id, position and engine drops such a report wants.
- `4945e050d` later: `/issues/status` gains `shared_with_tracker` (say so where people report), and while
  reporting is off every reporter operation answers 409 `capability_disabled`, reads included, so a client
  hides the whole feature. Part of the same future work.

None for Bale: 141 commits. Checked and none: `5d21f712a`, `a02162aff` and `c904fdb54` (an episode keeps its
content ID through a renumber, so the numbers inside `episode-<anchor>-<s>-<e>` can differ from the shown
ones and must never be parsed; Bale never parses a content ID, and watch state, favorites and progress stay
on the episode), `8b5f670ac` and `cd3d3dcb1` (a completed multi-episode file marks the later episodes by the
numbers its name gives, and season counts follow; server-side, same payloads), `76b20f417` (intro marker
lookups and scrobbles send the provider's default numbers; Bale reads markers by file id), `743b68c4a` and
`7f908f517` (intros placed from an episode whose intro is known, re-analysis when chapters change; same marker
payloads), `4f0d8a97a` (Next Up keeps treating renumbered episodes as released), `ac56af9e1` and `dbe6b2c4b`
(watch history matched by provider numbers), `93cbd0733` and `dafd6e8d4` (admin subtitle search by provider
numbers), `859d2c839` (trickplay admin), `23c5338b7` (422 `reordered_series` on admin saves and child resets),
`b5468732b` (an unused admin preview endpoint removed before release), and `bc17dc056` (Jellyfin
compatibility: media-source ids on stream routes). No commit touches playback planning, capabilities_v3, HLS,
transcode or remux, sign-in, profiles (beyond purging a deleted profile's reports) or progress. The rest are
the episode-order metadata work (renumber, bridge, relink, NFO merge, placeholders, refresh locking), the web
Arrange series dialog and translations, the Issues queue, tracker sync and plugin-settings masking, backup,
docs, tests and refactors.

Contract changes on generated paths: additive only (optional `episode_order` on `CatalogItemDetail`, above).
New and ungenerated: `/issues`, `/issues/status`, `/issues/{id}`, `/issues/{id}/{comments,reopen,resolve}`;
admin `/admin/issues…`, `/admin/issue-trackers…`, `/admin/issue-settings`, and
`/admin/items/{id}/{episode-order,custom-seasons,custom-seasons/posters}`. Also ungenerated: `Library` and
`LibraryUpdate` gain `episode_order_provider`, and `LibraryCapabilities` a required `episode_ordering`
(`/libraries…`, `/user/libraries/capabilities`).

#### silo-roku

No new commits.

### 2026-11-29

No act items. The server adds an opt-in direct UDP media path for native clients (`media_transport` on start,
replan and the plan; Bale doesn't enroll, so it keeps `regular`), converts TrueHD to AAC in the progressive
remux instead of failing, keeps the playback session when a local transcode crashes, and starts a resume past
the last video keyframe at that keyframe. Apple's commits are Watch Party and iOS only.

#### silo-android

No new commits.

#### silo-apple (`4d661fe17de0..b4da090b80b9`, 3 commits, 1 none)

- `8e2d5399` later: in the tvOS Watch Party picker, a series opens with its episode browser's placeholder
  keeping focus until episodes load, then the rail claims the resume episode and re-asserts it for about a
  second (cancelled once the viewer moves to the season row); the series page's anchored rail is unchanged.
  Bale has no Watch Party.
- `b4da090b` later: going back to the Watch Party title picker keeps its shelves and the focused card,
  reloading only when the picker read itself failed or no full load landed. For a future Watch Party.

None for Bale: `dfa6e492` (iOS profile menu loses its Customize items).

#### silo-server (`0a631fb9cba8..5d0006f6b26a`, 54 commits, 50 none)

- `73a6b7d9a` later: direct UDP path for native clients, off unless the server enables it. New
  `/capabilities/direct-connections` and `/direct-connections/{enrollment,netmap,registration,signal}`; an
  optional `media_transport` (`regular` / `direct`) on `PlaybackStartBody`, `PlaybackReplanBody` and the
  bandwidth probe, and a required `media_transport` on every `PlaybackPlan`; an enrolled device must send
  `connection_receipt` with probe results. Bale never enrolls, so an omitted field plans as `regular`.
  Regenerate and check at the next pin move (additive on `/playback/start` and `/playback/{session_id}/replan`).
  Take the direct path only if the TV apps adopt it; it needs a client UDP engine.
- `255894331` later: the progressive MP4 remux converts TrueHD to AAC (5.1 when the client claims TrueHD
  decode on that delivery, else stereo) instead of copying it, which made FFmpeg's muxer fail. Bale leaves
  TrueHD out of `PlaybackProgressive.AudioCodecs`, so it never hit the failure; claiming it there would give
  5.1 AAC, but older servers would still copy and fail, so hold until the server floor moves. DTS and PCM are
  still copied; Bale's exclusion stays.
- `8885f0dbc` later: an encoded transcode starting or reanchoring within 60 s of the stored end, past the last
  video keyframe, starts at the segment holding that keyframe, so `timeline.source_start_seconds` can be
  earlier than asked. Bale reads the plan's timeline and ends an empty tail; worth a console check that a
  resume or seek into such a tail settles (`PlaybackReplanSeek.StartsAt`, 1 s tolerance) and ends cleanly.
- `fe5886bfe` later: a crashed local FFmpeg closes only the transcode; the session stays, so a replan no
  longer answers 404 "Playback session not found". Server-side gain for Bale's single failure replan on HLS.

None for Bale: 50 commits. Checked and none: `1dde5f2f2` (the singular `credits` marker now names the end
credits; Bale's `FinalCreditsStart` already takes the last range), `2b6f5d165` (favorite/watchlist/collection
episode cards gain series and episode numbers; `BrowseFeed.ToCard` already prefers `SeriesTitle`),
`48a1a2537` (an unrelated `library_id` no longer 404s an item read; Bale doesn't send it there), `509ea908b`
and `dca7034fc` (web player), `f6c7de835`, `b789b2343`, `a2748a34d` (a completed play sharing a second with a
partial one), `fb6718e47`, `ea49d3ac7` (better intro/credits detection, same payloads), `d279c0a92` and the
episode-row query planning (`5852763ab`, `6a0f257bb`, `254d4adff`). The rest are web UI, Jellyfin
compatibility, notifications, plugins, scanners, MDBList collection sync, backup, downloads and admin.

Contract changes on generated paths: additive only (`media_transport` above). New and ungenerated: the
direct-connections paths, MDBList list paths (`/admin/collections/mdblist/lists`,
`/collections/import/mdblist/mine`) and an admin `stereo` intro-marker flag.

#### silo-roku

No new commits.

### 2026-11-27

Two act items, both from Apple TV (one also on Roku): Skip Recap and Skip Credits become timed one-press
pills on Skip Intro's rules with every skip pill shown 10 s instead of 5, and the buffering prompt and
Restore quality pill stay up 10 s instead of 15. Neither has reached Android TV or silo-server main yet.
The server adds a demo sign-in (Roku offers "Try the demo"; neither TV app Bale copies does) and nothing
on Bale's generated contract paths changed.

#### silo-android

No new commits.

#### silo-apple (`198a3e90f6ba..4d661fe17de0`, 7 commits, 2 none)

- `69925d9f` act: Skip Recap and Skip Credits run on the intro pill's `ask` state machine whatever the intro
  mode. The pill shows with a timer and takes focus as it appears; Select on the pill, or at the player root
  while the timed pill shows, skips in one press; Menu/Back dismisses the timed pill and consumes only that
  press; a run-out timer hides it without deciding the range. Pause freezes the timer, seeking out hides the
  pill, seeking back into an undecided range starts a full timer; an automatic skip, a select or a dismissal
  decides the range. One pill at a time: recap/credits waits behind the intro pill and Next Up. Every skip
  pill's timer goes from 5 to 10 s (`INTRO_PROMPT_SECONDS`, Watch Intro included). A pill whose timer ran out
  comes back untimed while the controls are up (no fill, no focus on appear, root Select and Back leave it
  alone, hidden during a scrub) and still holds the buffering pill back. Credits that run to the file's end
  keep the Next Up path. Bale: `IntroSkipPrompt.PromptMs` is 5 s and an expired offer never returns;
  `PlaybackSkipMarkers` draws the recap/credits pill untimed for the whole range, never focused, and Back
  passes it by. Android TV's port and the server's amended spec are on branches only. See the Open item.
- `058a8eb7` act: the "Playback keeps buffering" prompt and the "Restore quality" undo pill stay up 10 s, not
  15 (`PROMPT_SECONDS`), with the conformance vectors re-vendored from the server (server `eeb9283b`, not on
  silo-server main yet). Bale's `BufferingQualityController.PromptSeconds`, Rust `buffering.rs`
  `PROMPT_SECONDS` and the vendored vectors fixture all say 15. See the Open item. Also later: tvOS draws a
  smaller buffering card (one-line title, 54 pt buttons); Bale follows `TvPlayerNoticeOverlay.kt`, hold until
  Android TV changes.
- `8b41df2e` later: a Sleep Timer row in the player menu's Video tab (Off, 5, 15, 30, 45, 60, 120 min; shows
  the time left). On expiry it pauses as a Pause press does (a load with no transport holds the pause, a
  reconnecting replan resumes paused) and cancels Up Next's automatic advance. Bale has no sleep timer
  (parity-backlog, Player › Options › Video); take these rules when building it.
- `8b41df2e` deviation: Down with the controls hidden opens the player menu on Info. Bale's D-pad brings up
  the controls (player controller map). The menu reopening the tab last shown is for Bale's Options panel
  when its tab memory is checked.
- `3839762f` later: tvOS playback errors show in a centred card (warning icon, "Can't play this title", the
  message, Retry and Go Back; focus on Retry when offered). Bale follows Android's `TvErrorScreen`; hold
  until Android TV changes.
- `4d661fe1` later: Up Next's buttons read "Play Next Up" and "Exit Playback"; pills grow to fit labels; in
  a shuffle Pick Another gets its own row. Bale's card follows Android TV ("Play Now", Hide); the shared
  catalog key now reads "Play Next Up" (Roku `c4f2ddb`), so rename when Android TV's catalog sync lands.

None for Bale: `dbd679d3` (iPad series-detail layout loop), `5c7179c8` (app icon logo size).

#### silo-server (`0ad67a01e233..0a631fb9cba8`, 32 commits, 24 none)

- `dfe6da931`, `5196d0af4`, `f1e03a03b` later: demo sign-in for a server run as a public demo.
  `GET /api/v2/auth/demo/capability` answers `available` / `not_configured` / `disabled`, and
  `POST /api/v2/auth/demo` (empty object, the usual device headers) answers the login `TokenPair`; elsewhere
  409 `capability_disabled` / `capability_not_configured`. The session is the shared account's ordinary one.
  Roku offers it ("Try the demo", `c4f2ddb`); Android TV and tvOS don't, nor does Bale, which generates
  neither path.
- `0a631fb9c` later: promoting an account to admin now signs it out everywhere, as a password or `enabled`
  change does. Bale returns to sign-in on a refused refresh; not re-checked in this review.
- `72d7f9a46` later: on a demo server a visitor's session list shows other sessions as id + `current` only.
  For a future signed-in sessions screen (Bale has none).
- `89be4eccb` later: a CPU H.264 transcode restarted after a seek encodes at superfast with a 10-frame
  lookahead (first 10 s after a seek 1.46 s instead of 1.89 s on the server's bench). No client change;
  Bale's `seek_reanchor` on HLS transcodes gets video back sooner, so seek timings on that route aren't
  comparable across this commit.
- `8def07756` later: a series' `last_air_date` no longer counts specials unless no regular episode aired
  (with a recompute migration). `CardYears` reads it, so a special after the finale no longer moves the end
  year on cards; no change.
- `088678bf1` later: the effective subtitle-appearance route reports `device_id` only with a device override.
  Bale doesn't call that route.

None for Bale: 24 commits, web UI and translations, admin metrics and Insights docs, stream telemetry, node
metrics, backup and restore, history import (`c59798116`), metadata matching, audiobooks, Jellyfin
compatibility (`93d2e51ca`), image memory (`88db53ae5`), the accounts list before passwords are turned off
(`bb749d718`) and transcode-node balancing by job kind (`18fd4f26d`, `078265d87`).

Contract changes on generated paths: none (every `scripts/generate-api.sh` path and its schemas compared,
descriptions included). New and ungenerated: `/api/v2/auth/demo`, `/api/v2/auth/demo/capability`, an admin
sign-in accounts list; the rest is admin (`cpu_pct`, `egress`) and reworded session-list descriptions.

#### silo-roku (`3ae62aa5c260..1b1e31f8e848`, 4 commits, 2 none)

- `9b1bccc` act: the Roku side of Apple `69925d9f`: Skip Recap and Skip Credits are timed one-press pills on
  Skip Intro's `ask` rules, every skip pill shows 10 s, an expired pill returns untimed while the controls
  show (Up from the scrubber reaches it), auto-skip and Skip Credits opening Up Next resolve their range, Up
  Next hides every pill with its timer held, a press arriving as the timer runs out still acts, and a skip
  pill holds the buffering card back. One shared `skipOffer` reducer serves all three pills, the shape
  Bale's port should take. Same Open item.
- `c4f2ddb` later: onboarding leads with on-device entry: server setup opens on the address field with phone
  pairing in the background; up to two verified LAN servers show above the field without taking focus (an
  HTTP one asks for consent and confirms `server_id`); "Try the demo" (`POST /api/v2/auth/demo`); sign-in
  leads with the password form, the code loop running behind it; Back cancels a connect. Bale keeps Android
  TV's `TvLoginScreen.kt` order (code first) and already has LAN discovery and cancellable connect.
  Small-device ideas: mDNS queries at 0/1/3/7 s then every 15 s, at most 16 datagrams per wake, a
  local-address check every 5 s, providers and device-capability reads in parallel. Its strings rename
  `upNext.playNow` to "Play Next Up".

None for Bale: `96027cc` (translation sync), `1b1e31f` (Roku certification rule for the sign-in email).

### 2026-11-26

Two act items, both from the server: sports episodes labelled by air date are now in silo-server's
contract (Android and Apple already show them), and the contract pin is due a bump to pick that up. Also:
a replan's new HLS transport can be marked so the old player's late segment requests can't restart it
(opt-in, no official TV app claims it yet), the scanner now reads the hearing-impaired flag (Bale's SDH
labels start working after a rescan), and ASS font bundles put the named fonts first.

#### silo-android

No new commits.

#### silo-apple (`3289bedbdd01..198a3e90f6ba`, 2 commits, 2 none)

None for Bale: `198a3e90` (a fast run of Up on Home could reach the top bar while tvOS's LazyVStack had
not loaded the first row; the shell now hands focus back to the first row; a SwiftUI lazy-loading fix,
Bale's rows are Rails in one page and Up from row two lands on row one), `5cdcf4a5` (README screenshots).

#### silo-server (`3f7985e7e44a..0ad67a01e233`, 49 commits, 37 none)

- `08af5257d` act: `episode_labels=air_date` on series, cards, item and watch detail, and `air_date` on
  episode cards; the air date replaces the episode code. Bale prints `EpisodeCode.Format` everywhere and
  reads neither field. See the Open item; regenerate and check.
- `e898a72df` later: with `hls_transport_marker_v1` in `deliveries.hls.features`, HLS URLs carry
  `silo_transport` (echoed into segment URIs) and a superseded transport's requests get 404
  `playback_transport_superseded` instead of seek-restarting the replacement. Opt-in; no official TV app
  claims it yet. If Bale does, `PlaybackMediaUrl.IsPlanQuery` must accept `silo_transport` (it rejects it
  today), an old reader's late 404 must not count as a failure, and the problem type joins
  `PlaybackProblemLog`. The Rust HLS reader already keeps playlist queries on segment URIs.
- `10d3734c6` later: a credits tail with no video frame is stored as sparse; adds `video_frames` to the
  markers schema. Check on the contract bump.
- `4ea5679d9` later: the effective subtitle-appearance route reads the canonical
  `playback.subtitle_appearance` rows; the device PUT answers 422 on invalid values. Bale already uses
  the canonical settings values routes.
- `23b0d9b72` later: an ASS font bundle (32 fonts / 32 MiB cap) puts the fonts the script names first.
  Bale fetches the bundle as given; re-test a release with many attached fonts on the console.
- `01bfa90f1` later: the scanner reads the hearing-impaired flag from the stream disposition (before, every
  embedded track was stored as not hearing-impaired). Bale's SDH labels and subtitle carry-over use the
  flag and start working after a rescan; no change.
- `37df90198` later: trickplay marks a file damaged only after four failures in a row (seek previews more
  often available); no contract change.
- `0cb91f267` later: a device signed in by code sees other sessions as id + `current` only and may revoke
  only itself. For a future signed-in sessions screen (Bale has none).
- `f4dc5480b`, `c24e4b2ac` later: admin password policy (`GET /api/v2/auth/password-policy`) and field-error
  codes naming the broken rule. Only once Bale sets passwords.
- `e0630b776` later: demo visitors can't change accounts or sessions; `revoke_other_sessions` and `can_link`
  capabilities. Bale uses neither.
- `abbf8e0ad` later: a pause or resume confirmed over the native control socket shows in the admin views
  at once. Bale has no control socket; admins see its pause at the next progress report.

None for Bale: 37 commits, web UI, admin Insights and dashboards, backup, database, search indexing,
collections, work metrics, audiobook progress (`b1b23adcd`), Jellyfin compatibility (`498641093`), FreeBSD
(`281034fe8`) and the account-change lock order (`8f42f0b90`).

Contract changes on generated paths: `episode_labels` / `air_date` on catalog card and detail schemas
(`08af5257d`), `video_frames` on markers (`10d3734c6`), the one-line subtitle-appearance change; HLS
stream paths gain `silo_transport` but aren't generated. The rest is admin Insights.

#### silo-roku

No new commits.

### 2026-11-25

One act item, from Roku, which catches up with Android TV and tvOS: a track picked in the player is
saved as the series or movie's track preference; Bale's player never writes it. Also: Apple shows the
collections a title is in and labels sports episodes by air date (the server side of `episode_labels`
is still not on silo-server's main branch), and adds Home section customization (in Settings on tvOS).
No contract change on generated paths.

#### silo-android

No new commits.

#### silo-apple (`d9bbdc77c102..3289bedbdd01`, 6 commits, 2 none)

- `fd83eb46` later: movie and series pages read `listCatalogItemCollections` when `item_collections` is
  advertised (one collection: up to six other titles plus Explore all; several: an "Also in" row), its
  titles opened without a library scope, tvOS focus returning to the card left. Same feature as Android
  `cb2c32d8a`, already in the parity backlog (ticked); check Bale opens a collection's titles unscoped.
- `5495cdfc` later: Apple's version of Android `b7c0412af` (sports episodes named by air date when the
  series says `episode_labels=air_date`, one `EpisodeLabel` helper for every code style). The server
  field is still not on silo-server's main branch or in the contract; the parity-backlog line waits.
- `c24cb682` later: in-place Home and library section customization and collection pinning; on tvOS it
  stays in Settings only. Hold until Android TV ships a TV Home editor (server `f18678f` baseline
  route already noted).

None for Bale also: `d721eaf0` (tvOS Play pill has a fixed 340 pt width and now scales/truncates a long
title; Bale's Play button has no fixed width and grows, as on Android), `72c5b416` (iOS tab bar),
`3289bedb` (iPhone/iPad detail card Go back).

#### silo-server (`64f9ee20ecee..3f7985e7e44a`, 8 commits, 8 none)

None for Bale: `d5026eb93` (card badge ranking speed; winner unchanged), `c81518c86` (jellycompat mixed
episode browse), `fcfdbc20d` (admin posters through the artwork route), `90ec5a5f9` (a locked sign-in
name stays open from addresses its account used), `f49287099` (OAuth sign-in starts rate limited, 429;
Bale signs in by password and device code), `704dffbb2`, `b024fdacc` (web), `3f7985e7e` (admin playback
Insights and history).

Contract changes on generated paths: none. The OpenAPI file was reordered and gained admin Insights
schemas; no included path changed (`PlaybackSession` changes are admin-side).

#### silo-roku (`6389fccb8ead..3ae62aa5c260`, 1 commit)

- `3ae62aa` act: a track picked in the player (Options, phone, `*` overlay) is saved to the server's
  track preferences for the series or movie once a plan plays it, built from the plan's inventory entry
  (embedded by stream index, external by position among externals), and Detail re-reads its choices
  after the player. Android TV and tvOS already do this; Bale does not. See the Open item. The readout
  naming the audio Auto plays (TrueHD swapped for E-AC-3/AC-3) and refused-subtitle memory are
  Roku-specific.


### 2026-11-24

One act item, raised by all four projects: the server now ends a session left paused for 15 minutes
(default) and answers progress and replans with 410; the official apps advertise `paused_timeout_v1` and
leave the player with a "paused for too long" notice, and Bale handles no 410 there at all. Also: Android
labels sports episodes by air date (server side not merged yet), Apple adds star ratings on the title page,
and transcode playlists may now end in empty segments.

#### silo-android (`bbbfdeeb57f9..b7c0412af6b4`, 3 commits, 1 none)

- `56e23561a` act: a 410 `playback_session_paused_timeout` (the server ended a session left paused past an
  admin limit) on progress, failure-recovery or staged replans, seek reanchor or seek fallback leaves the
  player like an administrator's 410 `playback_session_ended`, with `player.notice.pausedTimeout` instead
  of the admin wording; video starts advertise `paused_timeout_v1`, repeated on every replan of the
  attempt (`PlaybackSessionLifecycle.playbackServerEnd`). Bale handles neither 410: the progress loop
  only stores `LastProgressError` (`PlaybackProgressReporter.RunAsync`) and the player stays.
- `b7c0412af` later: a series the server marks `episode_labels=air_date` (Sportarr leagues numbered
  S<year>E<n>) shows the episode's air date ("Nov 20, 2026") wherever the episode code went: Continue
  Watching and Home episode cards, the hero marquee, the season rail's metadata line, play labels, the
  player eyebrow and Info pane, Up Next; undated episodes keep their code, sorting keeps the numbers.
  The player reads the labels from `/api/v2/watch` only. Bale always prints `S01E01` (`EpisodeCode`). The
  server side (`episode_labels`, `air_date` on cards, detail and watch) is not on silo-server's main branch
  or in its contract yet; build it once it lands.

None for Bale also: `137fca310` (downloads: an offline stop in the end credits queues the full duration).

#### silo-apple (`07c4c0d4843b..d9bbdc77c102`, 4 commits, 2 none)

- `80ae9437` act: the same paused-timeout exit and `paused_timeout_v1` advertisement as Android
  `56e23561a`.
- `c4cbdeb4` later: movie and series pages get a star rating button between Watchlist and More (tvOS:
  Select opens a half-star editing pill, Left/Right change it, Select saves, Back cancels, holding Select
  removes; `PUT`/`DELETE /api/v2/ratings/{item_id}`, `user_rating` on detail). Apple-only; hold until
  Android TV follows, as with the More menu redesign.

None for Bale also: `82b9bfab` (the player's own watched checks count the end credits; Bale has no local
90% check and refreshes from the server), `d9bbdc77` (iPad/iPhone sidebar).

#### silo-server (`3b2b321688ac..64f9ee20ecee`, 46 commits, 42 none)

- `dde5ed2` act: the server ends a native session left paused longer than
  `playback.paused_session_timeout_minutes` (default 15, 0 off) while the client still reports. Progress
  and replan then answer 410 `playback_session_paused_timeout` when the start listed the attempt-sticky
  client feature `paused_timeout_v1`, else 410 `playback_session_ended`; the client leaves the player and
  starts nothing. On by default and Bale reports every 10 s while paused, so a Bale session paused 15
  minutes is ended while the player stays open. See the Open item.
- `4bee8f8` later: an encoded transcode's synthetic VOD playlist can list segments past the media's real
  end; once FFmpeg has read to the end they answer 200 with a segment holding no media (MPEG-TS PAT/PMT,
  or fMP4 `moof` with an empty `mdat`) instead of 404/500, and the stored duration is lowered. Console
  check that Bale's Rust HLS reader and FFmpeg step over such segments and end playback cleanly.
- `1da5b75` later: audio-only remuxes are written in 2-second fragments instead of one at the end; matters
  once Bale plays audio-only files (no audiobook player yet).
- `abef9b3` later: an admin message receipt reads `acknowledged` when the player answers on the control
  socket within 3 s. For Bale's control socket when it is built: answer a message frame on receipt.

None for Bale also: `6480841` (CPU decode fallback for WMV 7/8, MS-MPEG-4 and AV1 transcodes without a GPU
decoder), `708d199` (keyframe-planned copy handles open-GOP files), `835e488`, `97ace34` (transcode nodes),
`ebd0adf`, `d858c3c` (panics answer the `internal_error` problem), `c8d4d41`, `1c33d53`, `a62176b` (SVG
logos cached at full size), `fdb187a` (web hides format-only audio titles), `bbde112` (web player leaves when
the session ends while minimized), and jellycompat, recommendations, plugins, metadata, watchsync, blobstore,
task-manager, test, web and admin fixes.

Contract changes on generated paths: none. The OpenAPI diff touches only admin and node schemas
(`acknowledged` on `AdminPlaybackCommandReceipt.delivery`, `stream_end_seconds` / `stream_planned_seconds` on
the transcode-node session report); the new 410 problem type is documented in the protocol docs only.

#### silo-roku (`5778e4765def..6389fccb8ead`, 1 commit)

- `6389fcc` act: the same paused-timeout exit on Roku: every start and replan sends `paused_timeout_v1`,
  the 410 drops the queued stop job (the server already ended the session) and the notice draws over the
  screen the player returns to.

### 2026-11-23

No act items. The batch is quiet for Bale: all three projects raise the default cellular quality to Auto up
to 10 Mbps with a 2 Mbps Data Saver / Low Data Mode cap (settings manifest revision 30; Bale is never
metered), Apple redesigns its tvOS More menu, and the server marks an item watched at its end credits,
stops forcing a transcode for multi-PPS H.264 and lets a web player give up on a progressive remux that
keeps dropping at the same point. No contract change on a path Bale generates.

#### silo-android (`e8071640afc1..bbbfdeeb57f9`, 1 commit, 1 none)

- `bbbfdeeb5` none: cellular quality defaults to Auto up to 10 Mbps, Data Saver caps at 2 Mbps; the TV
  player only renames its unmetered quality pair (`PlaybackNetworkTier.UNMETERED`).

#### silo-apple (`3709c5fbefd1..07c4c0d4843b`, 2 commits, 1 none)

- `131efb8c` later: the tvOS detail More menu is redesigned: episode watched toggle, submenus, a
  popover anchored at the side, the episode rail's long-press menu aligned with it (no Play, no Watch
  Party; remote Play/Pause plays the focused episode), the Version selector focusable with a single
  version, and focus returning straight to the popover trigger. Apple-only; hold until Android TV
  follows, as with Not interested.

#### silo-server (`c90e406db71e..3b2b321688ac`, 23 commits, 19 none)

- `47a85e4` later: reaching the played file's end-credits marker now finishes the item (whichever comes
  first of the credits and the watched threshold), also below the resume floor, only for the file the
  session actually streams. Server-side; Bale's stop report is unchanged. Console check that a title
  stopped in its credits leaves Continue Watching on Bale's return refresh.
- `7a74859` later: the planner no longer skips stream-copy routes for multi-PPS H.264; a strict decoder
  fails the copy and the ordinary recovery walk ends at the encode. Bale's hardware H.264 route may now
  get a copy where it got a transcode; a decode failure takes Bale's single replan.
- `41ea93e` later: protocol §6 reconnect exception: when a reopened progressive remux drops again within
  30 s, with no seek, less than 1 s past where it dropped before, the client sends `failure_recovery`
  with `failure.classification: "progressive_drop_repeated"` instead of another reconnect cycle (web
  player; Chromium's media cache re-asking for dropped bytes). Bale reads the remux forward-only and
  already caps reconnects (3 per 120 s, then the network failure replan, `PlayerPage.Media.cs`); adopt
  the classification if the console ever shows a same-point drop loop.
- `6a13f8a` later: the library Collections tab and `GET /api/v2/library/{id}/user-collections` list a
  profile's own collections in its saved order, then shared ones by creator (was by name). Bale shows
  the server's order; console check when the tab's personal group is checked.

None for Bale also: `cf64c37` (MKV bitrates no longer count attached fonts, with a one-off backfill;
fansub releases may now direct-play where they transcoded), `113c97c` (cellular defaults, settings
revision 30), `b2bab50` (admin history subtitle order), `4d5040e`, the web, jellycompat, admin, reader,
metadata, task-manager and CI fixes.

Contract changes on generated paths: none. The OpenAPI diff is two summary lines on the library
collections routes (shared collections from other profiles on the same login).

### 2026-11-22

Three act items. All three official apps now send `observed_rebuffer` with a lowering only when there is
measured slow-transfer evidence (the server's design now says the same). Android TV opens Up Next at
the playback setting's point before the end of the file instead of at the credits marker, and shows
the collections a title is in on its page. The rest of the server batch (82 commits) is web UI,
right-to-left, notification, backup and node work, with no contract change on a path Bale generates.

#### silo-android (`c6dfd52a631c..e8071640afc1`, 7 commits, 3 none)

- `878c972c4` act: a stall's Auto lowering still goes out on every counted stall, but carries
  `bandwidth_estimate_source: observed_rebuffer` (and `observed_throughput_kbps`) only when the
  playback throughput meter shows the plan's media arrived below its delivered bitrate (transfer
  timed from each request's first byte, requests under 1 s ignored); otherwise the estimate goes
  unsourced, which the server plans under but never learns (24 h). A stall from a slow encoder,
  burn-in or a node starting no longer caps later playback on the connection. The source is also
  dropped when the meter has no reading at send time (network change). Bale's Rust controller
  (`buffering.rs` `send_replan`) attaches `observed_rebuffer` to every Auto lowering with an estimate,
  as Android did before.
- `e580e1811` act: Up Next opens `playback.next_up_prompt_seconds` before the end of the file
  (shared `NextUpPrompt.kt`, crossing only, so a resume or seek past it doesn't open it), or only at
  the stream's end for "At end" (0); credits markers drive only Skip Credits, and skipping credits
  that run to the end ends the stream. The TV settings default is now 30 s, as the server's. The
  series-page return still records the closing-credits crossing on its own, and a hand-opened Up
  Next isn't turned into a countdown at the prompt point. Bale's `PlayerPage.UpNext.cs` still raises
  the card at the version's `Credits.Start` and doesn't read the setting (follows server `7019d69`,
  tracked as later on 2026-11-20).
- `cb2c32d8a` act: the title page shows the collections a movie or series is in, read from
  `listCatalogItemCollections` only when the search capabilities advertise `item_collections`: one
  collection gives up to six of its other titles under its name plus Explore all; several give an
  "Also in" row of collection posters. Nothing while loading, empty or on a first-read failure; a
  failed refresh keeps the row. TV leaves out books and collections of libraries TV doesn't show;
  Back from a card it opened returns to that card, Up from a first-rail row returns to the hero.
  Bale's Detail has no such row and doesn't generate the item collections route (server `faa406d`).
- `c89bdf34b` later: a sidecar subtitle pick the server answers with burn-in (an ASS track on an HLS
  transcode) is now adopted and remounts at the current position, standing for the picked row
  (menu check, saved choice). Bale's `PlaybackReplan.TransportChange` already remounts on a burn-in
  answer; console check that the menu checks the picked row and an Auto burn-in isn't saved.
- `03972d479` none for Bale: the TV menu no longer lists an embedded track twice (server row plus
  Media3's own track); Bale lists only the server's rows.

#### silo-apple (`71a3beb9c0c4..3709c5fbefd1`, 2 commits, 1 none)

- `3709c5fb` act: the same slow-link rule as Android `878c972c4`, also for the Lower prompt pick; on
  server HLS the evidence is now the relay's own segment timing (first to last byte, segments under
  1 s left out, overlaps counted once), not AVPlayer's loopback access log, which counted encode time
  as transfer. Bale has no throughput reading on HLS (`PlanThroughput`).

#### silo-server (`a84b2551b236..c90e406db71e`, 82 commits, 77 none)

- `f503d7e` act: the buffering-quality design gains a "Slow-link evidence" rule, the server side of
  Android `878c972c4` / Apple `3709c5fb`: an Auto lowering carries `observed_rebuffer` and
  `observed_throughput_kbps` only when the playing plan's measured throughput (first body byte to last,
  at least 1 s receiving, at least 100 kbps, no network change while it played) is below its delivered
  bitrate, before and after the first frame; without evidence the estimate goes with no source. The
  server also declines to learn a limit when its transcode had no lead over the client (new node route
  `GET /transcode/{session_id}/output-bound`; unknown learns nothing). Bale requires evidence only
  before the attempt has played (`buffering.rs` `evaluate_trigger` / `send_replan`). The conformance
  vectors are unchanged; the spec asks each client to test a lowering without evidence itself.
- `3e11909` later: keyword search ranks episodes after movies and series with the same title (search
  index schema 5, servers rebuild their index). Bale shows the server's order; console check.
- `b1d07ad` later: the Date Viewed sort dates a series by its latest finished episode (before, a TV
  library fell back to title order). Bale offers the sort (`CatalogSort.cs`); console check of a TV
  library.
- `2972dc6` later: burned-in PGS is fitted to the video frame (aspect kept, centred), so subtitles on
  cropped encodes stay inside the picture. Server-side only.
- `b3d25aa` later: the scanner reads a file's edition from filename tags before folder names, and only
  from the item's own folder. Edition labels and keys can change after a rescan; Bale groups by key
  (`formatting.rs`), console check of the label.

Contract changes on generated paths: none. The contract diff (admin direct-connections routes, the
email unsubscribe link route, backup restore items and settings, `AdminPluginInstallation`, the
VideoToolbox node override value, the node-listener `output-bound` route) is on paths Bale doesn't
generate.

### 2026-11-21

No act items. The server batch (243 commits) is almost entirely web admin UI, accessibility,
right-to-left and translation fixes, backup, deployment configuration and CI; the only change on a
path Bale generates is one optional admin-only field. The TV apps dropped the older phones'
match-word footnote from device sign-in, which Bale never showed.

#### silo-android (`1b4732d90beb..c6dfd52a631c`, 2 commits, 1 none)

- `c6dfd52a6` later: the Home hero backdrop no longer bands on dark art: the art draws whole and the
  wash is painted over it through the corner fade in one draw, dithered before rounding (Android 9's
  GPU path doesn't dither gradients). The look is unchanged; Bale masks the art with
  `Assets/ArtMask.png` over its tint (`MaskedArt.cs`, `AmbientTint.cs`): console check for banding
  on dark art.
- `63c898084` none for Bale: device sign-in approval copy is device-neutral and the "Older phones
  show ..." match-word note is gone from `TvPairingPanel.kt`; Bale's sign-in never showed match
  words.

#### silo-apple (`f70e16aeba15..71a3beb9c0c4`, 1 commit, 1 none)

The same pairing change (`71a3beb9`): match-word note removed, a generic approval title when the
device name is unknown.

#### silo-server (`975bbf41b33c..a84b2551b236`, 243 commits, 240 none)

- `6633874` later: admin request reads return `poster_url`, a server path that fetches the TMDB
  poster (capability `request_posters` on the admin request capabilities); the field sits on the
  shared `MediaRequest` schema but is filled on admin reads only. Request create now keeps
  `poster_path` / `backdrop_path` only when they are plain TMDB image paths and drops any other
  shape without failing. Bale's create (`RequestsFeed.cs`) passes the detail read's paths through
  unchanged, so nothing changes.
- `28dd148` later: a request's `download.estimated_completion_at` is left out when the estimate is
  zero. Bale doesn't read the download estimate (`RequestPresentation.cs`).
- `f18678f` later: a profile section baseline route (per-profile tokens for the server rows a page
  shows, for the web's Home layout export/import) and `home_layout_baseline` on the profile section
  flags; the section settings read lists a page's default rows. Bale keeps its row layout locally
  (`HomeSectionLayout.cs`); for a future Home row editor.

Contract changes on generated paths, additive (regenerate and check at the next `SILO_REF` bump):
`MediaRequest.poster_url` (optional, admin reads only). The rest of the contract diff (the two new
routes, `home_layout_baseline`, `AdminRequestCounts.requests_enabled`, deployment-managed node and
AI provider fields, backup restore change lists, refresh-task samples) is on paths Bale doesn't
generate.

#### silo-roku (`c1841aeb896e..5778e4765def`, 1 commit, 1 none)

The same pairing change (`5778e47`): the companion code card loses the match-word line.

### 2026-11-20

Two act items: Home should follow watch-state changes from other devices (Apple and Roku joined
Android on the `user_state` events channel, and the server now announces every stop), and the
top-bar menu timing moved to 120 ms / immediate. The server batch touches no path Bale generates
except two optional fields.

#### silo-android (`e158795142f8..1b4732d90beb`, 5 commits, 2 none)

- `5d90cf32f` act: top-bar menus open 120 ms after focus reaches a tab (was 180) and swap at once
  between neighbouring menu tabs (was 80); Down after Back closed a menu opens it every time.
  Bale's `TopMenuPreviewTiming` keeps 180/80 ms (Open items, top-bar menu timing).
- `1b4732d90` act: Home re-reads when it returns (not on a new ViewModel's first load) and retries a
  transient section hydration failure up to three times with 1/2/4 s backoff. Bale refreshes once on
  return with no retry (Open items, Home watch state).
- `2ee32f414` later: subtitle search (Find more / Search online) only when
  `subtitles/providers/status` reports a provider; Bale has no subtitle search yet.

#### silo-apple (`9dabb6213812..f70e16aeba15`, 4 commits, 3 none)

- `0414ff74` act: Home subscribes to the `user_state` channel (`HomeWatchStateRealtime.swift`) and
  re-reads on `user_state.changed` for the active profile and on each subscribe. Bale has no events
  socket (Open items, Home watch state).

#### silo-server (`bd40bd9ebfa4..975bbf41b33c`, 50 commits, 34 none)

- `165ab2b` act: a stop that writes progress, history or watched state publishes
  `user_state.changed` with `playback_stopped: true` (`content_id`, `series_id`); stop finalisation
  survives the player dropping its connection (Open items, Home watch state).
- `f31842a` later: v2 sockets close with 4001 `access_changed` / 4003 `lifetime_ended` (new ticket,
  reconnect), 4002 `credential_invalid` (final), 4004 `authority_unavailable` (back off); an
  uncheckable ticket mint answers 503. For Bale's events socket and the future control socket.
- `9a180df` later: control-socket commands carry the administrator's reason as top-level `reason`.
- `d203b9f` later: `server_remux_hls` converts a surround track to E-AC-3 (else AC-3) 5.1 when the
  sink attests `layout_aware_passthrough` but can't bitstream the source
  (`surround_bitstream_conversion_v1`). Bale sends that feature only with passthrough entries
  (`PlaybackRequests.cs`) and claims none, so it never triggers.
- `4eb4d4a` later: `parallel_range_origin_v1` and `stream.parallel_range_url` (original_http,
  self-authorising); absent under `header_authenticated_media_v1`, which Bale sends.
- `0e9cf1f` later: spellings of one named edition (durations within 5 s) share an `edition_key`; files
  keep their `edition_raw`. Bale groups by key (`formatting.rs`); console check of the label.
- `faa406d` later: `GET /api/v2/catalog/items/{id}/collections` (capability `item_collections`); only
  the web shows it so far.
- `7019d69` later: the web opens Next Up `playback.next_up_prompt_seconds` before the file end;
  Android TV and Bale still use credits start.
- `d22e55f` later: the web keeps a seek made during a replan (with `4a73f48`, still to check).
- `40c093c` later: the web plays buffered HLS through a server outage and reconnects only when needed.
- `9c2ec94` later: `library_id` is a string in catalog events.
- `36640d6` later: video and episode rows list the same titles as their See All page; console check.
- `c7c1559`, `6415237`, `9df62cd`, `5a748e2` later: live session rows rename `content_id` →
  `media_item_id` and `series_name` → `series_title` and drop `episode_name` (breaking, on household
  sessions); session rows and history gain `subtitle`; admin history `end_position_seconds`; signed
  admin poster route. None on a path Bale generates.

Contract changes on generated paths, additive (regenerate and check at the next `SILO_REF` bump):
`StreamV3.parallel_range_url`, `CatalogSearchCapabilities.item_collections`. The breaking renames,
new routes and admin/plugin/download fields are on paths Bale doesn't generate.

#### silo-roku (`3e7ee3a566c1..c1841aeb896e`, 1 commit, 0 none)

- `c1841ae` act: Home follows `user_state` changes over the events socket, with a 120 s poll as
  fallback (`HomeWatchState.bs`, `HomeEventsTask.bs`) (Open items, Home watch state).

### 2026-11-19

One act item, on every client at once: the opening edition is chosen by name before quality. The
server batch is web, plugins, admin environment settings and nodes, with no change to a path Bale
generates.

#### silo-android (`db87f835ff90..e158795142f8`, 2 commits, 0 none)

- `e15879514` act: with no history the detail page opens the unnamed or standard edition, then
  theatrical, then any other cut; quality (fit, resolution, HDR, server order) competes only inside
  that best name class (`DetailVersionSelector.openingEdition`). Bale ranks quality first (Open
  items, opening edition).
- `bb59172f8` later: Media3 direct play gets a fresh retry window after sustained progress (enough
  bytes over a recovery interval, at a new file offset), so a later outage in a long film isn't
  counted against the first one's window; failures log Media3 codes and exception class names, never
  messages. Android-only player; playback follows Apple, but check Bale's original_http reconnect
  budget the same way if long films give up after an early outage.

#### silo-apple (`648091a7d9b7..9dabb6213812`, 2 commits, 0 none)

- `b54fefb1` act: the same opening-edition rule as Android (`DetailVersionSelection.swift`).
- `9dabb621` later: the tvOS Home/library corner wash drops the top-right colour beneath wide
  artwork (the art fades into the other three corners); framed covers keep all four with a glow.
  Extends the 2026-11-18 corner-wash later item; Bale keeps Android's single-colour `AmbientTint`.

#### silo-server (`651e55a32253..bd40bd9ebfa4`, 27 commits, 24 none)

- `66105aa` act: the web's opening-edition change, the source of the client commits above.
- `e78f889` later: Recently Released rows order by release date (a series' premiere when it has
  none), exactly as their See All page. Server-side; Bale shows the server's order, so rows and See
  all should now agree.
- `4a73f48` later: the web keeps a seek made before a direct-played original loads while a quality
  change is queued. Check Bale's quality-change replan keeps a pending seek target the same way.

Contract changes (admin settings `managed_by_env_vars`, node `env_managed` and job-cap refusals,
plugin schedules and notification destinations) are on paths Bale doesn't generate.

#### silo-roku (`d240f47964d9..3e7ee3a566c1`, 1 commit, 0 none)

- `3e7ee3a` act: the same opening-edition rule; a last played edition still wins.

### 2026-11-18

No new act items. Android TV took rows of collections (already built from it), Apple TV added Not
interested and a richer Home backdrop wash; the server batch is mostly jellycompat, web and admin.

#### silo-android (`0867eacb14b5..db87f835ff90`, 1 commit, 0 none)

- `db87f835f` act, done 2026-11-18: Home and library rows of collections on Android TV. Bale's
  version already follows this commit (Open items, Rows of collections).

#### silo-apple (`6eea7cf74eef..648091a7d9b7`, 5 commits, 2 none)

- `29c0dd43` later: Not interested on movie and series cards and title pages
  (`PUT`/`DELETE /api/v2/not-interested/{id}`, shown only when the server sends
  `user_state.not_interested`); Home and For You drop a marked title at once, and tvOS keeps focus
  when its card or row leaves. Android TV has no Not interested yet; hold until it does. Bale
  generates `CatalogItemUserState.NotInterested` but not the path.
- `c5453eae`, `648091a7` later: the tvOS Home/library page wash takes one colour per screen
  corner from the matching quarter of the art (kept dark, grey art stays grey) and crossfades
  over 0.7 s while the art still swaps in 0.24 s. Bale ports Android's single-colour
  `AmbientBackdropTint` (`AmbientTint`); take it if Android TV follows.

#### silo-server (`217ff25abc5b..651e55a32253`, 38 commits, 31 none)

- `e17bfa1` regenerate and check: personal ratings go from 1–5 to 1–10 (five stars with half
  stars); field names unchanged, `getPersonalRatingCapabilities` reports the scale. Bale generates
  only `CatalogItemDetail.user_rating` (range and description change) and shows no personal
  rating; a future rating UI must use 1–10. The other contract changes (admin catalog
  `include_file_paths`, ws-ticket 410/503, HEAD on the HLS master) are on paths Bale doesn't
  generate, so bumping `SILO_REF` should give no functional diff.
- `92763e4` later: with `copy_keyframe_playlist` on, a resumed copy-remux HLS session gets a
  complete VOD playlist starting at the resume keyframe; the stream origin is unchanged. Extends
  the 2026-11-10 later item: check the Rust HLS reader on resume and `seek_reanchor` if the setting
  is turned on.
- `4564351`, `a1c17ef` later: minting a control ws-ticket answers 410 `playback_session_ended`
  for a stopped session and 503 with `Retry-After: 5` while it is rebuilt (404 stays for unknown);
  the web backs off its retries to 30 s. For Bale's control socket when it is built.
- `951a018` later: the v2 HLS master playlist answers HEAD (for DLNA renderers). Bale sends GET.
- `651e55a` later: keyword search results are cut at the first weaker match, so searches can
  return far fewer results; no contract change. Search's short and empty result states should
  still look right.
- `75f7712` later: renaming an account also renames its primary profile while it still has the
  old username. Server-side; Bale shows what the profile list returns.

### 2026-11-17

One cross-client feature: Home and library rows of collections (server, Apple TV, Roku). Android
TV has not taken it yet.

#### silo-android (`f66681ed81e1..0867eacb14b5`, 1 commit, 1 none)

No TV or shared changes (the phone bottom bar collapses on scroll).

#### silo-apple (`dce56e3c5f0a..6eea7cf74eef`, 1 commit, 0 none)

- `6eea7cf7` act: a section of type `collection_posters` brings its cards in `collections`
  (no `items`); Apple TV draws them as collection poster cards in a Skyline row with title-row
  focus, the marquee previews the focused collection and fills the hero with its backdrop
  (thumbhash first, neighbours warmed); a card that can't be opened is dropped. A server
  collection opens in its library (keeping a library page's Movies/Shows filter), a personal one
  opens its own page; another profile's shared collection reads "by Name". No See all / Explore
  all, never the hero row. Bale drops the row: it has no items (BrowseFeed).

#### silo-server (`92ee051878c2..217ff25abc5b`, 11 commits, 7 none)

- `4a0ab33b`, `217ff25a` regenerate and check: section type `collection_posters` with optional
  `collections` (`SectionCollectionCard`: id, title, poster, collage flag, `item_count`,
  `library_id`, `creator_profile_id`, and `backdrop_url`/`backdrop_thumbhash` on server
  collections), `collection_count`, and `getHomeCapabilities.collection_rows`. A client that
  doesn't show collections leaves the row out, as Bale does today. act: see Apple `6eea7cf7`.
- `03489137` regenerate and check (breaking): `notify_favorites`, `notify_watchlist`,
  `notify_continue_watching` and the `reason` filter of `GET /api/v2/notifications/series` are
  removed; only the Next Up episode and watchlist arrivals notify. Bale uses none of them.
- `1bdea6eb` regenerate and check: accounts and profiles may create scoped API keys (admin
  switch, off by default; no playback scope). Nothing for Bale.

#### silo-roku (`e09a5e0a3efe..d240f47964d9`, 2 commits, 0 none)

- `8183af8`, `d240f47` act: the same rows of collections (Apple `6eea7cf7`): Collections-grid
  cards, every card the server sends with no Explore all, a card opens the collection page (on a
  library page, that library's view), never the hero; the focused card's backdrop fills the
  hero. An empty collection opened from a row says Back, not Back to collections.

### 2026-11-16

The TV apps (and Roku) shipped a batch of cross-client owner decisions: Edition-scoped Auto,
Specials first, the web's card overlays and sort list, and the count-based profile row. Each
**act** was checked against Bale's source.

#### silo-android (`48015d4ee3ba..f66681ed81e1`, 53 commits, 17 none)

- `8b9b3f017` act: the profile row follows the account: Switch Profile with several profiles,
  Add Profile with one and room for more (`max_profiles`), no row at a limit of one. Order is
  History, Requests, Watch Party, divider, Settings, profile row, Change Account, Sign Out,
  focus on History. Bale shows Switch Profile first and always, and Switch Server (ShellPage).
- `84ea05a6b` act: menu header reads server first, then role/username; no divider under it;
  Sign Out is destructive red at rest. Bale has subtitle then host, a divider and a plain
  Sign Out (ShellPage).
- `ce24a6b5c` act: with two or more saved accounts and Profile Selection asking, launch and
  return-from-background open Change Account. Part of the several-accounts task.
- `2d3620d50`, `cc4fd6662` act: poster overlays match the web: watch status top-right (check,
  or episodes left), badges in three corners plus two edge rails, seven presets, uploaded badge
  images, no 0.86 calibration on badge text. Bale draws the fixed Classic stack and a watched
  check (BrowseViews, BrowseFeed).
- `f65fe6917` act: watch progress is a keyline capsule (4dp, inset 10/8, black 55% outlined
  track, `#EDEDED` fill) on media, episode and shelf cards. Bale has the flush white-20% track
  (`SkylineProgressTrack`).
- `466c31968` act: Edition picks the cut and Version Auto stays inside it; the page opens on
  `last_edition_key`, then `last_file_id`; an Edition pick keeps Version on Auto. Bale's Edition
  pick pins a file (PlaybackSelection, PlaybackEditions). deviation: display resolution
  matching stays as the ranking inside the edition.
- `4686d6dd8` act: the Version selector icon is Material VideoLibrary. Bale draws the clapper.
- `a60dac2d0` act: sort lists mirror the web (up to 17 fields by library type, ratings split by
  source, Rotten Tomatoes gated by `GET /api/v2/capabilities/ratings`), the Sort panel scrolls.
  Bale has seven fixed options (LibraryBrowseModels).
- `3632eda4e`, `5613b278e`, `064b8d0b7`, `c1371178b` act: the Show tab leaves the season row;
  More › Show Series Info (after Shuffle) returns the hero to the series. Bale still has the
  Show tab (DetailViews).
- `69e39ad45` act: Specials first as season zero; the default season still prefers numbered
  seasons. Bale sorts Specials last (DetailFeed).
- `d1c36e7be` act: no Explore all on a Continue Watching / In Progress / Next Up row that holds
  its whole list (`total_count` ≤ cards, fewer cards than min(20, `item_limit`)). Bale offers it
  on every non-featured row with cards (BrowseModels).
- `62dc95035` act: detail draws the opened card's title, facts and art on the first frame; Play
  reads Loading until the fetch. Bale shows the skeleton.
- `98d077170` act: the requests capability is re-probed on foreground, and open Requests screens
  close when requests are off. Bale probes on shell load and menu open only.
- `34cef244f` act: Who's watching names wrap to two lines (one in Manage). Bale trims to one.
- `b2b0fb565` act: title counts group thousands. Bale prints them ungrouped (PersonModels).
- `b7cc29ec8` check: after the player stops, the series page re-reads seasons as well as
  episodes. Bale re-reads detail and episodes, not the season list.
- `3afd7006f` check: simultaneous text cues stack. libass should already; confirm on the console.
- Already matched: `40d34e6d9` server resume point after stop, `a4045779b` no local resume for
  streams, `fe3d9c8af` `pcm_*` claimed, `d902e961b` season zero labelled Specials.
- later: `69e142cd6` still-watching count resets on pause/seek (phase 5); `cc35bac84`
  Left/Right seek on a focused skip pill; `d9983125f`, `c24555c70` every marker band above the
  played fill in the TheIntroDB palette (phase 3); `e8c10f1db` end time ticks while paused,
  `a09cd3e66` Space toggles pause; `a9c8fa4cf`, `73e55b96b` invitation claim; `376446317`,
  `f66681ed8` audiobooks; `f410d220b` 13 more languages.

#### silo-apple (`e792abdcb523..dce56e3c5f0a`, 83 commits, 39 none)

Most tvOS changes have an Android TV twin, given in brackets. `6091fb9e6` and `df3b26177`
exist only on unmerged Android branches.

- `94a6095f`, `197b5c18` act: Edition-scoped Auto (Android `466c31968`); Auto ranks first parts
  by resolution, HDR, then size, no bitrate. Bale's `select_version` (bale-core formatting)
  takes `last_file_id` first and ranks across cuts by resolution, bitrate, size. deviation:
  display matching stays inside the edition.
- `c466777f` act: Specials first; the last special continues into S1E1 (Android `69e39ad45`).
- `8655b06b` act: no Explore all on a whole Continue Watching row (Android `d1c36e7be`; tvOS
  keeps it on Next Up, Android and Roku drop it there too).
- `55da563c` act: the web's sort list with the ratings capability, scrolling Sort panel
  (Android `a60dac2d0`). Bale doesn't call the endpoint yet.
- `fe7aa020`, `4be5334f` act: web overlay layout from `user_state.watched_count` /
  `unplayed_count`, Plate and Edge band presets, one overlay scale clamped 1.0–1.35 (Android
  `2d3620d50`).
- `1531620d` act: keyline progress bar, 4 pt on TV (Android `f65fe6917`).
- `3abeaf4f` act: profile row by profile count and the new menu order (Android `8b9b3f017`).
- `8d9b2395` act: Change Account wherever a profile choice is required with two or more
  accounts (Android `ce24a6b5c`).
- `7bb8fe3d` act: Back on the picker opened by Switch Profile reopens the same profile without
  its PIN on the same page; the launch picker still exits (Android `6091fb9e6`, unmerged).
  Bale's `Session.ShowProfilePicker` clears the profile and back stack, and the parity backlog
  ticks "Back from Switch Profile exits". Hold until Android merges.
- `d0e87752` act: two-line profile names (Android `34cef244f`).
- `710169c9` act: grouped library, collection and person counts (Android `b2b0fb565`).
- `a82ff603` act: Calendar DIGITAL/PHYSICAL badges (Android `64ae5f08c`, already open).
- check: `9718f17b` series cards show "2019 – 2023" / "2021 – Present" (no Android match; Bale
  shows one year); `b5c73e3a` profile list read without `X-Profile-Id`, 404 on Home after the
  active profile is deleted returns to Who's watching; `2d7a4011` cancellable connect, Back
  reads Cancel; `417508d9`, `e3a38bae` a subtitle pick follows to the new file's matching track
  on a Version/Edition change (Bale and Android reset to Auto); `b9446d5d` the 45 s start budget
  covers source opening (confirm a mount that never opens reaches the single replan);
  `3d4d7d1f` stacked text cues (Android `3afd7006f`); `933381d6` top-bar menus open after
  120 ms, Bale uses 180/80 ms (Android `df3b26177`, unmerged); `dce56e3c` focus after removing a
  Continue Watching card.
- Already matched: `4b2470ca` end time on the play bar, `1ed93647` "Version" and "Audio"
  labels, `9df69eda` Sort opens on the current sort.
- not doing: `026ac351` box sets in Search.
- later: phase 5 `1fb21c50` still-watching prompt (`player.passout_threshold`, default 3),
  `fc86b201` Up Next pill closes the player, `08ff656f` an early-stopping stream is not marked
  watched and Keep Watching remounts where it stopped; phase 3 `e11c5aa8`, `feb2682f`,
  `9ff49dca`, `5569b192`, `0de9be23`, `034d173e` skip pills, marker bands, scrub end; phase 4
  `b4f69c11` badges follow the selected audio and replanned file, `d5098c2b` stats grouped as
  Playback / Stream / Engine; `93488d3e` unplaced text subtitles in Fill; `1d4b6248`
  translation polling; `9b8b3528` remote-control profile hand-over; `c85526df`, `8ba9c514`,
  `e0337595` audiobooks.

#### silo-server (`5159df6dcf52..92ee051878c2`, 347 commits, 318 none)

The v3 capability rules Bale relies on (platform-attested entries, `progressive_range_refusal_v1`,
`embedded_bitmap`, `client_managed_dynamic_range_v1`, `client_dv7_to_hdr10`,
`client_video_transformations_v1`, `seek_reanchor`) are unchanged: the planner was only split
into files (`1ba89ab3`, `19088564`, `2e142f0f`), and the public playback routes changed in
descriptions only. No act items.

- `91611b42` regenerate and check: profiles gain `requests_allowed`, `listProfiles` gains
  `requests_allowed_supported`; a blocked profile gets `allowed: false` and 403 from discovery.
  Bale already gates Requests on `Allowed`. later: the editor toggle.
- `2c757832`, `ceaa1bc4` regenerate and check: cards, detail and seasons gain `availability`
  and `authors` (the poster badge is web-only so far).
- `8aae0261` regenerate and check: `VideoTrack.frame_color_range`. Not used by Bale's tone
  mapping.
- `4a0aba61` regenerate and check: title keys on Discover rows and recipe presets (later).
- `7bb66f9a` check: `/api/v1` answers 410 `client_upgrade_required` except health/ready, which
  is Bale's only v1 call.
- `4ac66bd6`, `a4e2ed2a` check on the console: file paths and names go only to admins and
  curators; other viewers get external subtitles labelled by title or numbered language.
- `85d1c166` check: `versions` now come in `sortFileVersions` order; Bale keeps server order.
- `0b579aa6`, `d8fe8eea`, `a672677a`, `588d0497`, `29445555`, `47b52e84` check on the console:
  episodes above a profile's quality ceiling are hidden from season lists and Home rows; Next
  Up stays full after dismissals; smart collection rows keep their limit; Because You Watched
  is per library.
- `7115ee70`, `3864d627`, `e12193d6` check: embedded subtitle windows wait at most 10 s for the
  index; demuxes are capped at four, a refusal answers 503 with `Retry-After`. Bale's fetches
  retry 503.
- `8dae40e6` check: a paused session frees its stream slot after two minutes without progress.
  Bale reports every 10 s while paused.
- `aa827602` check: the web player reanchors a dropped progressive remux, as Bale already does.
- later: `playback.copy_keyframe_playlist` (experimental, off) serves copy-remux fMP4 HLS as one
  VOD playlist from Matroska Cues (`186c24a2`, `0387303d`, `ac54052c`, `6bd11d96`; check Bale's
  HLS seek windows if it is turned on); plan `st` authorizes media for Cast (`6e78f5f1`); a
  replan keeps a stored subtitle by ID (`5d57326b`); font bundles serve what fits 32 MiB
  (`8f2611d3`); single-field validation errors name the field (`d7d6d970`).

#### silo-roku (`4b9b36f64601..e09a5e0a3efe`, 22 commits, 11 none)

Roku is not a reference for Bale's look, but its docs record cross-client owner decisions.

- `7bb02a9` act: Edition selector, Version Auto stays within the edition (the cross-client
  rule; Android `466c31968`).
- `a41d106` act: Specials first as season zero, owner decision 2026-11-15 for every client
  (Android `69e39ad45`).
- `cfda7be` act: no Explore all on a Continue Watching / Next Up row that shows its whole list,
  owner request 2026-11-13 for every client (Android `d1c36e7be`).
- `431c1f1` act: Switch Profile / Add Profile by profile count, saved with the profile list
  (Android `8b9b3f017`).
- `4a22785` act: Change Account at launch with several accounts (Android `ce24a6b5c`).
- Already matched or covered: `3e0a7d6` Version / Audio labels, `b5fe42b` Show Series Info
  (Android `3632eda4e`), `fdcd5db` inset progress capsule (Android `f65fe6917`),
  `d4303e5` web sort list (Android `a60dac2d0`), `ed824d3` grouped counts (Android `b2b0fb565`).
- later: `f5078a0` an early end (more than 8 s and 1.5% short of `source.duration_seconds`)
  resumes where the stream stopped instead of replaying the end (phase 5, as Apple
  `08ff656f`); `53aaa78` Up Next Back pill leaves the player (Apple `fc86b201`); `42249ca`
  marker bands in the shared palette (phase 3).
- Idea for constrained devices: `fdcd5db` draws the capsule from 9-patch art at two
  resolutions instead of per-card shapes.

### 2026-11-10: backlog since each clone

First review, covering everything since the clones were made. Commits tagged **none** are
counted, not listed. Each **act** was checked against Bale's source.

#### silo-android (`e15865529bb8..48015d4ee3ba`, 78 commits, 28 none)

- `6b832ca73` act: the remember-profile offer gains a message, "Ask Every Time" / "Remember" side
  by side, focus on Remember, Back = Ask Every Time. Bale still has "Yes" / "Not now"
  (ProfilesPage).
- `136de70ad` act: the profile menu drops Watchlist and Favorites; order is Switch Profile,
  History, Requests, Watch Party, Settings, Switch Server, Sign Out. Bale still has both rows
  (ShellPage).
- `51d4f9013` act: one card focus style (1.05 lift, 2dp white outline at 70%, black drop
  shadow, no glow), also for the current item. Bale has per-card scales and a white glow
  (CardRailMetrics, Skyline styles).
- `bd6ade492` act: sign-in sends the device's name. Bale sends the hardware model
  (DeviceIdentity).
- `e57fbf3f6` act: the hero holds the text title 700 ms while the logo loads, at once on
  failure. Bale waits 350 ms (BrowsePage).
- `64ae5f08c` act: Calendar badges add DIGITAL and PHYSICAL release types (CalendarFeed). Badges
  only; the Calendar focus deviation is untouched.
- `548e3cb77` act: Search gets a clear (X) button while text is present; Right reaches it,
  Select clears and refocuses the field (SearchPage).
- `238134a1b` act: More Like This chain: first pick pushes, later picks replace, Back returns to
  the chain start, re-picking the shown title is ignored. Bale always pushes.
- `969c0a812` act: the remote Stop key leaves the player on key-down. Bale doesn't handle
  `VirtualKey.Stop`.
- `4600d910c` act: remove failed requests (`DELETE /api/v2/requests/{id}`,
  `remove_failed_supported`). Needs the contract bump.
- `67e6e224a` not doing: box sets (page, search results, row on movie pages). The developer
  called them a mistake and reversed the decision. `6f3e36820`: library grids refuse
  `group=box_set` with 422 (Bale never sends it).
- `461240c6d` act: subtitle rows flagged `unplayable` (or embedded with no codec) are neither
  offered nor auto-picked (PlaybackTrackChoices, track Auto).
- `e727c9af5` act/later: back from the player, the series page selects the episode that was on
  screen, or the next one if it reached credits or the end. Bale keeps the same episode; the
  Up Next and shuffle parts wait for player phase 5.
- `623bb3513` act: several accounts per server with a Change Account screen. Large.
- `65664d7ce` act: `password_change_required` at sign-in. Bale has no handling; read the TV
  behaviour before building.
- `45a869871`, `1c9f4bfd1` check: Continue Watching / Next Up cards are keyed by series id so
  focus follows a show when its episode advances. Bale restores focus by card identity.
- `d9dc3f3de` check: the episode rail opens centred on next-up and retries when the season
  arrives late.
- `0548b9255` act: declined device-code body "Show a new code to try again." and wrapping
  buttons.
- `0a387afa0` check: Change Server forgets a server that was never signed in to.
- Already matched: `9c7d4ca26` sign-out dialog, `e9657ee7d`/`77e316ff5` address validation,
  `3b1a79293` password errors, `4c0a2178c` Requests row, `a6453471b` local resume copy.
- later: `d4ff20673` embedded PGS on direct play, `hls_remux_subtitle_renditions_v1`, in-place
  subtitle switching, sidecar retry (HUD phase 4); `76dee90ad` subtitles stay off when Auto
  resolves to none (confirm MediaPlayer never shows a default-flagged embedded track);
  `8102d0302` `marker_segments` (intro skip, Up Next); `7e4580db1` HUD audio output mode;
  `7e30f42b3` AI subtitle jobs carry `session_id`; `670f5ba0a` combined
  `resolution_hdr_audio` badge; `864cd1d6f`, `8fff98ba3` Search "Available to request";
  phone pairing (`ad92e00e9`, `585111f08`, `588a62ba4`, `c03110468`, `25ebeef18`, `d7f8e4e65`,
  `2b2af2794`); `b72e75058` offline Favorites/Watchlist dialog; `50b94f3a7` "Translating
  description…"; audiobooks (`e9861fa66`, `ee178d887`); app language (`a57894556`,
  `59f15e534`, `edfa7681b`, `c0fd4ff85`).
- Note: `43f05529e` adds an AGPL platform-library exception to Android's licence.

#### silo-apple (`148d5d70f8b8..e792abdcb523`, 67 commits, 44 none)

The tvOS app made most of the same changes as Android TV; the Android commit is given where it
matches.

- `fd40ce61` act: More Like This chain in two Backs (Android `238134a1b`).
- `d1837b92` act: an error outlines the field it is about. Bale always marks the address on a
  port error (MainPage.Setup); a bad Port value should outline Port and open Advanced options.
- `538e2e9a` act: the declined device-code state gets its own lead and drops "on your phone".
  Bale keeps the "Scan the code…" lead with no code shown (Android `0548b9255`).
- `9e94e24e` act: one card focus style and an outline on the current episode in the Series row
  (Android `51d4f9013`). Bale's Explore-all card lifts 1.10, the episode ring is 3 px at 90%,
  and there is no current-episode outline.
- `ddebb9fa` act: profile menu without Watchlist and Favorites, "Change Account" instead of
  "Switch Server" (Android `136de70ad`). The parity backlog's profile-menu line is out of date.
- `04807485` act: temporary password: 403 `password_change_required` everywhere except account
  read, password change and sign-out; the TV points to phone or web and offers Sign out
  (Android `65664d7ce`).
- `54cf0f34` act: several accounts per server, Change Account, Settings › Accounts; an
  account's only PIN-less profile opens directly; a server with no account is removed (Android
  `623bb3513`).
- `df891d2e` act: remove failed requests from the card's context menu with confirmation; 204
  and 404 read as removed, 409 re-reads and says not removed; not retried (Android
  `4600d910c`).
- `067e6cee` check: Up from season pills or a rail returns to the last focused hero action,
  else Play. Bale only remembers it while a selector restores focus. No Android TV match found,
  and the parity backlog records "Up from season tabs lands on Version" as matching Android, so
  check the current APK first.
- Already matched: `88498ec7` fixed top bar and Requests in the profile menu (drop the
  "top-menu controls" entry from the deferred Settings list), `9723df00` `group=box_set` 422,
  `55841508` Requests keeps the top bar.
- not doing: `08c28c8e` box sets (see Open items). later: `cc87791c` embedded text subtitles from the stream instead of a
  whole-file extract, with `hls_remux_subtitle_renditions_v1`, `hls_subtitle_renditions_all_v1`,
  `hls_rendition`, `subtitle_track_changed` replans and stream indices (HUD phase 4);
  `3bd75734` Up Next autoplays only the next episode or a shuffle pick (phase 5); `1a7cceea`
  buffered line from the engine, hidden until a seek lands, `c9fb59be` a `seek_reanchor`
  commit resumes unless paused, `1f10c72d` resume during a scrub cancels it (phase 3
  scrubber); `7baff3ef` combined badge and HDR10+ suffix; `2a9a1b32` app language;
  `05753bf4` phone pairing of several servers and accounts; `fd258d7d` audiobook Favorite and
  Finished; `5ac5267b` the "TrueHD Atmos and DTS:X" setting is hidden: don't copy it into the
  Playback pane.

#### silo-server (`e3af98b06af2..5159df6dcf52`, 180 commits, 157 none)

The v3 capability rules Bale relies on (platform-attested entries, no level lists, null
bitrate, no Dolby Vision, progressive off) are unchanged.

- `df9f5501` act: the primary profile (or an account's first) can't have a library limit;
  create/PATCH with one fails validation. Bale's profile editor (ProfileForm,
  ProfileAccessLimits) still offers it. Check what the official TV editor does.
- `451cba6c` act: `listProfiles` returns `max_profiles`. Bale still shows Add at the limit and
  gets a 409.
- `6685aab9` regenerate and check: nullable request enums list `null`, including
  `ProfileUpdate.max_playback_quality`; check Bale's explicit-null PATCH still works.
- `73b7f651` regenerate and check: sign-in operations declare the `X-Silo-Device-*` headers; a
  device id over 128 characters gets 422. Bale's id is well under that.
- `759ffda3` regenerate and check: optional device sign-in `binding` / `binding_secret`;
  unbound requests are unchanged. Use it when phone pairing is built.
- `37aa92a8` regenerate and check: subtitle rows gain `stored_subtitle_id`; `subtitle_ready`
  goes out on the playback socket (Bale has none yet).
- `3d114b11` regenerate and check: catalog cards carry `imdb_id`/`tmdb_id`/`tvdb_id`.
- `f3259cd0`, `4e3020a2`, `c649a1c2`, `3b1eb304` check on the console: empty Home sections are
  left out, curated rows are cut to `item_limit`, the separate Continue Watching row has one
  card per series, web-only heroes go only to the web client family.
- later: section `title_key`/`title_args` and `section_title_keys` (`191dbc5a`, `002ee3d3`,
  `c9074d9b`, `30a6abd1`); `ui.app_language` (`78620091`); Watch Party guest control policy
  (`d7ed5a0c`); `server_dv7_to_dv81` DV 7 → 8.1 over fMP4 HLS (`6eea70e7`, only if Bale ever
  claims DV); HEVC one-level-up tolerance for exact evidence (`1688ca0c`, not used:
  Bale sends platform-attested); progressive remux `progressive_range_refusal_v1` and aborted
  responses on source failure (`ea6e6641`, `df5f496a`, when progressive is enabled: treat a
  short body as a transport failure); titles allowed above a profile's rating limit
  (`8af01b27`); diagnostics manifest additions (`14800fd2`).

#### silo-roku (`4b9b36f64601`, 0 commits)

Cloned today; nothing to review.
