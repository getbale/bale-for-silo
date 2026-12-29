# Design review (planned)

> **Record.** The items were decided and built up to 2026-12. The names of C# files, classes, XAML styles and debug switches in it are those of the app that Bale was
> until 2026-12-28; its code is deleted. The `layout` previews that some items name are gone too.

Status (2026-11-30): planned, to start after the debug-code review. Bale copies the official Silo TV apps by
default (AGENTS.md). The official apps are still in development, and the owner disagrees with some of their design
decisions, so this review collects those in one place, decides each one, and records every accepted change as a
deliberate deviation in AGENTS.md, as the existing ones are.

## How it runs

1. **Collect.** The owner lists what they'd change: screen, what bothers them, what they'd rather see. Screenshots
   help (`scripts/xbox-screenshot.sh`). Items go in the table below.
2. **Look up.** For each item, note what Android TV and tvOS do (file and line), whether the official apps differ from
   each other, and what Microsoft's Xbox guidance says.
3. **Decide.** Per item: keep official, change, or report upstream (and keep official until upstream answers). Note
   the cost: how many screens and shared styles it touches.
4. **Mock up** the bigger ones before building: a console screenshot with the change, or a side-by-side.
5. **Build in batches** grouped by shared style (margins first, since they touch every screen), each verified on the
   console with before/after screenshots, then recorded in AGENTS.md and `docs/parity-backlog.md`.

## Items

| # | Screen | Concern | Official does | Proposal | Decision |
|---|---|---|---|---|---|
| 1 | All | Previous side insets varied by screen, with several closer to the screen edge than Xbox’s 48 epx title-safe line | Apple TV screenshots show 40 epx for Home rows, 50 for Detail, 80 for player controls and 8 for the library grid | Use 48 epx throughout, preserve right-edge bleed where intentional, and keep landing offset at 0 | Owner approved 2026-12-01. Implemented. Console check pending. |
| 2 | Search, Calendar | Search box, filters, results and people portraits and Calendar filters, day controls and shelves used 40 epx | Android TV `Spacing.safeArea` is 40 dp | Align with item 1 | Owner approved 2026-12-01. Both now use 48 epx. Console check pending. |
| 3 | Search results | The sixth column runs past the right safe line, almost to the screen edge (`SearchPage.xaml` `Results` right padding 8) | tvOS `SearchView.swift:59–64,345–350` gives both sides the same 110 pt safe padding around a centred column of at most 1600 pt; `TVCatalogGrid.swift:50–61` shows up to six columns of fixed 220 pt cards, as many as fit. Android `TvSearchScreen.kt:659–666` uses adaptive cells (132 dp minimum, 14 dp apart, each card filling its cell: `TvCatalogGrid.kt:231,330`) between 40 dp start and 24 dp end padding: six 137.7 dp columns (`TvArtworkLayout.kt:35–36`, 138 dp, "the widest catalog grid cell"). Both show six columns at 1080p. | Match the left inset already used by this page; keep the app-wide margin decision separate | Six columns confirmed on 0.2.853 at 40 epx sides. Superseded by D5 (owner 2026-12-01: match tvOS) in Stage 4 (ui-structure-audit.md): tvOS's 110 × 165 epx cards with 20 / 30 epx gaps on the shared MediaGrid. Inside the 48 epx sides tvOS's fitting rule gives six columns; each card is centred in its 127 epx column, so the first art starts at 56.5 epx and, with 2 epx of whole-slot spare, the sixth ends 58.5 epx from the right. Results padding is 48 left and 28 right, and the final container adds 20 epx. The People section cancels the grid padding and the portraits have their own 48 epx insets. The full-screen layout is a follow-up. Xbox check pending. |
| 4 | Series Detail | With an episode card focused, its title and air date sit in the bottom 27 epx | Both apps pin the series page's first screen at the hero, so moves between the hero, season tabs and episodes never scroll (tvOS `TVSeriesDetailView.swift:42–72,974–1001`; Android's fixed first viewport, `TvItemDetailScreen.kt:1259–1293`). tvOS sizes the hero so the first rail (still, both caption lines and 12 pt vertical padding: `TVEpisodeRail.swift:424–428`) ends just above the safe area (`TVDetailHero.swift:12–14`). Where the caption would run past that first screen, the series hero gives up top inset and the rest moves up with it: tvOS `seriesHeroLift` (`TVDetailHero.swift:20–25`, applied at `TVSeriesDetailView.swift:441–442`), Android `seriesLift` (`TvDetailHero.kt:99–106,165,559–560`; `compactSeries = isSeriesDetail` at `TvItemDetailScreen.kt:1088`): 16 epx, only at the Large card size. At the default size the caption ends in the bottom 27 epx, as in Bale. Supporting sections: Android anchors their top 18 % down on entry (`TvItemDetailScreen.kt:3261–3306`); tvOS centres complete poster-rail sections (`TVDetailFocusScroll.swift:76–82`). | Reveal the complete focused rail above Xbox's bottom 27 epx | implemented 2026-12-01; console check pending. The official series lift, sized for Xbox's bottom title-safe line instead of the screen edge: a series page's hero top inset is 33 epx, not 58 (`SkylineDetailSeriesHeroInset`, set by the `SeriesBody` state). By the XAML's sizes the air date, the caption's last line, now ends at 506.7 epx (531.7 before) and the rail with its 6 epx bottom inset at 512.7; the hero's top stays 6 epx below the top line. The first screen stays pinned: nothing scrolls on episode entry, the page never moves between the hero, season tabs and episodes, and Rail/RailScrollState and the Detail return entries are unchanged. Cast, Collections, Trailers, More Like This and Details keep the 18 % entry anchor and move up only when a section that fits the title-safe band would cross 513 epx (`DetailFocusScroll`); a taller one keeps its heading at the anchor. Follows tvOS and Android, which share the mechanism; the 25 epx lift at Bale's only card size goes into AGENTS.md as a deviation once the console confirms it. |
| 5 | Settings | The version text at the bottom of the rail is just below the bottom safe line (non-critical text) | tvOS `TVSettingsView.swift:175–177,201–208` adds 24 pt below the rail inside its outer safe padding. Android `TvSettingsScreen.kt:517–522,676–681` has 40 dp outer bottom padding and no additional rail-bottom inset. | Lift it with the rail's bottom inset | implemented 2026-12-01; console check pending. tvOS's 24 pt as a 12 epx rail bottom padding (`SkylineSettingsRailStyle`) lifts Sign Out and the version together; the 40 epx outer bottom padding stays. By the XAML's sizes the version's line box now ends at 488 epx; it ended at 500 before, already above 513, so the console check should confirm what the overlay showed. Follows tvOS where the apps differ. |
| … | | Owner's concerns to add | | | |

Title-safe findings come from the 2026-11-30 pass on 0.2.838 (screenshots with a 5 % overlay, 96 × 54 px at 1080p).
Already inside the safe area: the player's controls and Options panel, Detail's hero, Settings' content, the
profile menu and Who's Watching.

Items 3–5 were checked against the local official sources at silo-apple `b4da090b` and silo-android `cb588a39f`. The
layout guards (`SearchLayoutTests`, `DetailSeriesLayoutTests`, `DetailFocusScrollTests`, `SettingsChromeTests`) cover
the constants, the layout arithmetic and the scroll targets; they do not render UWP. Console validation must check:
Search, six columns with the first poster starting 48 epx (96 px at 1080p) from the left and the sixth at rest
ending 50 epx (100 px) from the right, with its focus lift and glow unclipped; series Detail, the episode title and air-date
lines above y = 513 epx (1026 px) with the hero still below y = 27 epx (54 px), and no page movement between the
season tabs and the episodes, also after Back from the player; supporting rail captions on entry and return; and the
Settings version above y = 513 epx.

Console check (0.2.853, 2026-12-01, screenshots with the 5 % overlay): Search shows six columns with the sixth poster ending 40 epx from the right edge, matching the left; series Detail with an episode focused has its title and air date at about 1002 px, above the 1026 px line, hero top inside; Settings' version text at about 960 px. This confirmed items 3–5 at the previous side margins.

## tvOS comparison

The maintainer recommends the tvOS app as the UI reference (2026-11-30). A first, unverified comparison is in [tvos-ui-comparison.md](tvos-ui-comparison.md); the repo's App Store screenshots (silo-apple `project-images/app-store/apple-tv/`, 2026-11-25) show Home, both Detail pages and Who's Watching and look close to Bale. Screenshots of the top-bar menus, the player, its playback menu, Next Up and the A–Z rail are to be asked of the maintainer.

## Apple TV screenshots (2026-12-01)

Six real 1920×1080 screenshots from an Apple TV (kept outside the repo: they show a personal library): series
Detail with an episode focused, a Movies library grid, the Next Up page, the player Info panel, the player
controls, and Home with the For You menu open. Measured (px at 1080p; epx = px / 2):

- Side edges differ per screen: Home rows 80 px (40 epx); Detail 100 px (50); player controls 160 px (80);
  Next Up page 180 px (90); the library grid and its Sort / Filter / Shuffle toolbar start at 16 px (8 epx), and
  the A–Z rail touches the right edge. tvOS has no single margin, and its grid ignores the TV safe area.
- Home's "Continue Watching" header sits at 604–635 px; Bale's at about 630–655 px. tvOS rows are not lower than
  Bale's, so the 28 epx landing offset read from the code doesn't show as rows sitting lower on screen.
- Series Detail: the focused episode's air date ends at 1044 px, below the 1026 px title-safe line (Bale now keeps
  it above, design-review #4).
- Confirmed from the screenshots: unfocused card captions dimmed and the focused one bright; Home metadata with
  "40m left"; the For You menu opens with no page darkening, a spaced uppercase "FOR YOU" header and icons, in the
  order Watchlist, Favorites, Recommendations; a rating (star) button on Detail; the player's right-hand buttons
  are Next Up, Playback Menu and Close, with coloured intro and credits bands on the progress bar; the Next Up page
  shows the video shrunk at the left, Play Next Up with a countdown, Keep Watching, Exit Playback, "Auto-play is
  On" and an On Deck row; the player's Info panel has Info / Stats / Video / Audio / Subtitles tabs.

The owner chose a consistent 48 epx Xbox title-safe side inset and 0 epx landing offset on 2026-12-01.
The common side edge preserves title-safe alignment and the landing layout keeps the next row heading in view.
The player’s controls and Options panel also align to the 27 epx vertical title-safe line (previously 26).
For before/after captures, the debug `layout margin=tvos` setting restores the previous Bale side values on
next launch. Use `layout margin=48` for the new default or `layout reset` to reset both comparisons.

### Library and For You dropdowns

- The menus float over the page with their own shadow. Both directions use a 120 ms ease-out fade and
  scale between 0.96 and 1 around the tab anchor. The Xbox animations setting can suppress the motion.
  See `TVMainTabView.swift:744-748,805-824,870-882` and `SiloTheme.swift:242-247`.
- The headers use an uppercase mono face, 0.26 em tracking and 38% white (D9) at 7 epx (D10, matching
  tvOS's 14 pt `TVSkylinePanelHeader`). The panels clamp to Xbox's 48 epx
  side inset and omit the controller hint footers. See `TVTopMenuBar.swift:978-994,1220-1241`,
  `TVCascadeSelector.swift:217-230,369-384` and `SiloTheme.swift:227-234,270`.
- Level 1 shows an Xbox equivalent of the tvOS film, television, music note, book or mixed library stack
  symbol. With multiple libraries, level 2 is visible from preview on the current library. It aligns its
  first section to the anchored row and follows focus after 150 ms. Right enters the focused library's
  sections immediately and Left returns to its library row. Up from the first row closes to the tab.
  Down past the last row closes to the page's normal focus target. Bale still filters Collections by
  availability. See `TVTopMenuBar.swift:109-118`, `TVCascadeSelector.swift:141-181,203-212,255-265,431-447,467-526`
  and `SiloTheme.swift:272-274`.
- For You shows Watchlist, Favorites, Recommendations with a filled bookmark, filled heart and sparkles.
  Down enters on Watchlist. See `TVTopMenuBar.swift:1190-1201,1220-1257`.

#### Xbox console checks

- [ ] Launch to Home. Dwell on For You and on a library tab. Capture the menu and confirm the page stays
  at the same brightness, the header and icons read at rest and on focus, and the menu fits the 48 epx sides.
- [ ] Sweep across tabs before the dwell, then switch tabs with a preview open. Open, close, and reopen
  quickly with Down and Back. Both menus should fade and scale without a flash or a stale focus target.
- [ ] In For You, verify the three rows and select each with A. Verify Up on Watchlist and Back return to
  For You, and Down from Recommendations closes to the visible page's content.
- [ ] In a multi-library tab, confirm both columns appear before Right. Move Up/Down quickly in level 1
  and verify the flyout follows on rest. Press Right before the follow finishes, select a section with A,
  and confirm it belongs to the newly focused library. Check Left, Up at the first row and Down at the last
  row in both columns. Try a scrolled library list with a saved scope below the first visible rows.
- [ ] In a single-library tab, confirm only the section column appears and its vertical exits work.
  Return from Detail to a scrolled Home rail and check that the remembered card and offsets restore.
  Play and leave an item to check the normal return path.

Console check (0.2.878, 2026-12-01): passed, no crash. For You opens with no page darkening, the spaced
"FOR YOU" header, icons, Watchlist, Favorites, Recommendations; each row opens its page with A; Up on Watchlist and
Back return to For You; Down from Recommendations goes to the page's content. Movies (two libraries) shows both
columns at once; Right then A picks a section of the newly focused library; Up at the first library returns to the
tab, Down at the last leaves to the content; Down reopens on the saved library. Home after Detail and after a short
playback restores the scrolled rail's fourth card. Not checked: a single-library tab (none on the test server) and a
scrolled library list.

## UI structure (modular layout)

[ui-structure-audit.md](ui-structure-audit.md) (2026-12-01, judged against tvOS) inventories every rail, grid, header, page frame and dialog, proposes shared components and tvOS layout tokens in 7 stages, and lists owner decisions 1–12. The row-by-row check of the Gemini comparison is [tvos-ui-comparison-verified.md](tvos-ui-comparison-verified.md).

## Detail top band (owner 2026-12-01)

On movie Detail, series Detail and Request Detail, the top band above the hero title (58 epx on movie/request, 37 epx on series) sits over a full-screen page with no top bar; the default `614 × 378` top-right `ArtBox` with its linear left fade leaves the top-left as a dark slab.

- **Debug preview switch (default unchanged):**
  - `scripts/bale-debug.sh layout detail-scrim=art` (applied on next launch): expands `SkylineDetailArtBoxStyle` to `960 × 540` and switches `MaskedArt` (`detail: true`) to an R2-dithered elliptical mask (`GradientBitmap.Mode.RadialMask`, `bale_ui_gradient_render` mode 3) anchored behind the hero text block, multiplied by the existing bottom fade into the rails.
  - `scripts/bale-debug.sh layout detail-scrim=default` or `scripts/bale-debug.sh layout reset` restores the default on next launch.
  - Person page and the Requests hub marquee are unaffected.
- **What to compare on console screenshots:**
  - Bright-sky and dark backdrops on movie Detail, series Detail and Request Detail: artwork visible edge-to-edge across the top band and upper right without a hard oval edge or 8-bit banding.
  - Text legibility behind every hero line (2-line title/logo, metadata, 3-line synopsis, credit line, `VERSION` / `AUDIO` / `SUBTITLES`, action buttons) and solid tinted `Wash` behind rail headers.

## Detail first screen (owner 2026-12-02)

Use `scripts/bale-debug.sh layout detail-layout=compact` and relaunch. `detail-layout=default` or
`layout reset` restores the default geometry on next launch. A 240 ms opacity fade replaces the
landing bar and rows with the Detail actions and rows; nothing slides. Episode routes that resolve to
their parent series use the series layout and retain the requested episode selection.

**Rule** (`DetailFirstScreenLayout`, values from Skyline's tokens through `DetailPreviewLayout`). A 2 epx
unit; the first screen ends two units inside the Xbox title-safe band, at y=509. One info box, identical on
landing pages and every Detail page type, so opening Detail moves nothing: the title or logo slot starts one
section gap under the landing bar (`SkylineBarTop` + `SkylineBarHeight` + 8 = y=68), then [title] · 8 ·
[metadata, synopsis, credit] · 8 · [video details strip], and on Detail · 8 · [actions]. Every section gap
is four units (8 epx) on every page type. Metadata, synopsis and credit sit one unit apart. The full title
slot is 440 × 79 epx: two title lines at the Detail title size (one, then the subtitle line, for a title
with a subtitle), or the logo up to that height. The synopsis keeps three lines at 390 epx. Credit follows
the actual synopsis by one unit, or the metadata when there is none; the strip and the actions never move.

Below the info box each page family has one heading line, the lowest that lets its tallest row kind that
can come first (heading, header gap, rail padding, art, both caption lines and focus clearance) end at
y=509. Every first row hangs from that line, so headings and art tops align and shorter kinds leave their
spare space at the bottom; only bottoms differ by kind. Landing pages (Home, library landings, For You)
share the landing line. Detail shares one line for every page type: a movie or other leaf page opens on
cast if it has any, else trailers; series Detail, and an episode routed to it, opens on its episodes,
whose heading is the season band (no "Episodes" text): the band's top sits on the line and the art follows
the band by the same 10 epx (header gap and rail padding) that follows a heading. Collections and More
Like This (posters) come after them, then the Details facts. Whatever space is left is one flexible gap
above the line. An empty season keeps the band and the rail's footprint with its message inside, as
`TvItemDetailScreen.kt` does. Every thumbnail row uses the landing shelves' four 196 × 109 epx slots
(`RailSlotLayout.HomeLandscape`), Detail's episodes and trailers included; every poster row uses the
eight 88 × 132 epx slots.

The Detail line never comes closer than a unit to the actions: a page type whose row then cannot end on
y=509 runs past it, and the preview logs how far (`Compact Detail runs past y=509`; owner 2026-12-02:
report it, keep the sizes). Landing rows must fit, or the preview is not published. Posters never hang
from the Detail line. A leaf page with neither cast nor trailers opens on its poster row, risen toward
y=509 but no closer than a unit to the actions. With the 79 epx title slot that is y=310, so the row ends
9 epx past y=509: its last caption line ends at y=512, inside the title-safe line, and only its focus
clearance and rail padding cross it.

| Runs past y=509 (epx) | tvOS text sizes | Text floor |
|---|---:|---:|
| Landing pages | 0 | 0 |
| Movie or other leaf page opening on cast or trailers | 0 | 0 |
| Series Detail and an episode routed to it | 0 | 5 |
| Leaf page opening on posters (no cast, no trailers) | 9 | 14.5 |

With the text floor the series row would put the line at y=305, 3 epx into the actions, so the line stays
at y=310 and the episodes' second caption line ends at 508 with their padding at 514.

| Info box element (resting y in epx) | Landing and every Detail page |
|---|---:|
| Title or logo slot | 68–147 |
| Metadata | 155–170.5 |
| Synopsis, one / two / three lines | 172.5–187.5 / 202.5 / 217.5 |
| Credit after no / one / two / three synopsis lines | 172.5 / 189.5 / 204.5 / 219.5, 12.5 tall (three: 219.5–232) |
| Video details strip | 240–262 |
| Actions (Detail) | 270–308 |
| Landing rows' viewport | 264–540 |

| Page line (default / text floor) | Heading y | Art top y | Set by |
|---|---:|---:|---|
| Landing | 290 / 284.5 | 329 / 323.5 | posters with two caption lines |
| Detail | 315 / 310 | 347 / 342 (series: 359 / 354) | the series' band and episodes (text floor: the actions) |

| Detail first row (default / text floor) | Flexible gap | Resting art y | Last caption bottom | Bottom with focus and padding |
|---|---:|---:|---:|---:|
| Cast, eight 88 × 88 photos | 7 / 2 | 347–435 / 342–430 | 476 / 471 | 482 / 477 |
| Trailers, four 196 × 109 stills | 7 / 2 | 347–456 / 342–451 | 491.5 / 496.5 | 497.5 / 502.5 |
| Series: season band, then four 196 × 109 episode stills | 7 / 2 | band 315–349 / 310–344, art 359–468 / 354–463 | 503 / 508 | 509 / 514 |
| Posters, eight 88 × 132 (no cast or trailers) | 2 / 2 | 342–474 / 342–474 | 512 / 517.5 | 518 / 523.5 |

| Landing row, two / one caption lines (default) | Heading y | Resting art y | Bottom with focus and padding |
|---|---:|---:|---:|
| Posters, eight 88 × 132 covers | 290 | 329–461 | 509 / 496 |
| Landscape, four 196 × 109 thumbs | 290 | 329–438 | 482 / 469 |
| Square, eight 88 × 88 covers | 290 | 329–417 | 465 / 452 |

With the text floor the landing line is y=284.5: rows with two caption lines end where they do by
default and rows with one end 2.5 epx higher (posters 509 / 493.5). The gap below every landing row
is 88 epx (90.5 with the text floor), the smallest that keeps the next heading below the canvas when
the shortest row (a square cover without a year) is pinned; the first row's lead gap is 26 epx (20.5),
so the band between the info box and the first heading is 28 epx (22.5). Up/Down, a quiet refresh and
Home's return pin every row on the landing line and restore the selected card and whole-slot offset.
The gap after Detail's first row clears the canvas using the row's resting height and keeps at least
the normal section gap. Cast leaves 58 epx below the row (63 with the text floor), so the next heading
starts at y=540. Trailer and poster calculations allow for a missing second caption, and the series
calculation uses the reserved episode band even for an empty season.
Cast photos decode at 176 px wide on a 1080p canvas. Every full rail rests at x=58..902 epx and section
headings start at x=48 epx.

**Shared hero layer.** The backdrop, `TitleBlock` and `VideoDetailsStrip` live in one
`CompactHeroLayer` in the root `PageFrame` (`HeroLayerHost`, under both page slots), outside the
fading pages. Opening the card the landing hero shows (`LandingDetailEntry`) hands the layer to Detail
(`HeroLayerHandoff.CanReuse`): the backdrop and logo stay decoded, changed metadata, synopsis and credit
update in place, and only the strip switches from badges to VERSION, AUDIO and SUBTITLES. Back to the
same landing page hands it back with the landing card. Detail opened from anywhere else (Search,
Calendar, Person, a grid, a deep link, another Detail) or a different card builds a new layer that fades
in. Playback retires the layer at the end of the outgoing fade, before the player allocates its decoders,
and Back from the player builds it again from the current route. Home still rebuilds its rails and cards
when its shell returns; slot-rail departure and restore, `DetailHeroFocus` and Back are unchanged. Debug
`scripts/bale-debug.sh mem` counts `hero-layer-reuse` (each handoff either way) and `hero-layer-rebuild`
(each new item's art in the layer: a fresh layer or a new landing marquee item).

**Metadata line.** The outlined rating badge leads, then year, runtime or season count, the teal TMDB
mark and score, the type and up to two genres, dimmed dots between them; only the last token trims. An
episode shows its air date and runtime, TMDB, "TV Show" and up to two series genres, never its season
or episode number; the series rating and TMDB score replace the episode's once the parent loads. The
episode title leads the synopsis. Episode codes stay on the cards and the Play action.

### Console check list

- [ ] Enable compact and relaunch. On Home, the title or logo should start 8 epx below the bar (y=68,
  136 px at 1080p) in a 79 epx slot, with 8 epx between title, metadata, strip and, on Detail, actions.
  Open movies with tall logos, two-line titles and titles with a subtitle, and compare no, one, two and
  three synopsis lines: the credit follows the text, the strip and actions stay put.
- [ ] Movie Detail: the first row is cast, else trailers, with its heading at y=315 and art at y=347,
  7 epx under the actions; cast ends at 482 and trailers at 497.5, inside y=513 with the focus ring.
  Collections and More Like This come after them. A movie with neither cast nor trailers opens on its
  poster row at y=310: check how its captions (to 512) and focus ring sit against the bottom safe line.
  The second heading starts at or below y=540. Down still reveals and anchors it.
- [ ] Series Detail and an episode opened through its parent: no "Episodes" heading; the season band at
  y=315–349 (tabs 319–345), then four 196 epx episode cards from y=359 with both caption lines ending at
  y=503 and the focus ring inside y=513. Open an empty season: the band and the rail's footprint stay,
  with the message inside. Move between actions, tabs and episodes and change seasons both ways; the
  page must not move.
- [ ] On Home, a library landing and For You, every row's heading should settle on y=290 with Down/Up
  through posters, Continue Watching and a row without years, and no part of the next heading on
  screen. Repeat after Home → Detail → Back and check the reopened card and rail offset.
- [ ] Let a Home or library marquee settle, then sample `scripts/bale-debug.sh mem` before opening its
  card, after Detail settles and after Back settles. Expect `hero-layer-reuse` to rise by one per
  handoff and `hero-layer-rebuild` and `backdrop-show` to stay flat for that hero; neither logo nor
  backdrop may flash, the bar fades without moving and the strip changes in place. Check logo and text
  titles. Compare `bitmap-fill` and `card-art-new` together, since Detail's cards and Home's rebuilt rows
  add bitmap fills.
- [ ] Open Detail from Search, Calendar, Person or a Watchlist grid, and open a different card before
  its marquee settles: expect the new hero to fade in and `hero-layer-rebuild` to rise. Play and go Back:
  the hero retires with the menus and comes back after the player.
- [ ] Episode metadata on landing and Detail: rating badge, air date, runtime, TMDB, TV Show and up to
  two genres, no season or episode label.
- [ ] Repeat with `layout text=floor`: landing headings at y=284.5, the Detail line at y=310 (2 epx under
  the actions) and the log line `Compact Detail runs past y=509: series 5 epx, poster-first movie 14.5 epx`.
  Check `layout detail-layout=default` and `layout reset` on relaunch, and press Up from the actions to
  confirm the synopsis takes focus (any non-empty one, cut off or not).

## Layout v2 preview

Historical: since 0.2.988 (12-07) v1 and the `v2=` and `detail-layout=` switches are gone; v2 is the only layout.

Save with `scripts/bale-debug.sh layout v2=on` and relaunch. The status command
`layout` shows the active and next-launch values. Use `layout v2=off` to return to
the selected v1 layout or `layout reset` to clear all saved layout previews. V2
takes precedence over `detail-layout=compact` while active.

On Xbox in 0.2.903, Home, movie Detail, and series Detail matched the renders' hero and first-row
placement. Series Detail showed the season tabs and four episode slots. The shared hero stayed in
place on entry and Back, `hero-layer-reuse` reached 1 and then 2, and the handoff logged no errors.

The follow-up reserves the rest of the first screen after the first Detail rail, including the
series episode band, so the next section starts at y=540 epx or later. The hero shows plain audio
language and channels, subtitle language or `Subtitles off`, and HD or 4K where known. Cast, trailers,
and cast and trailers headings show a body-size count when the row exceeds its visible slots. More Like
This requests twelve titles with no total, so it shows no count.
Button labels sit on their optical centre (ui-spec §B.1), on the same line as their 12 epx icons.
When Resume shows progress, the button keeps the standard 40 epx height; the watched share is a #C9CCD2 tint
inside the white fill, from the left edge (docs/ui/ui-spec.md §B.1, "Resume progress"). Verified on the console in 0.2.913.

- Run `scripts/bale-debug.sh layout-check` on resting Home, a Recommended library landing, movie Detail
  and series Detail (after `wait loaded`). It must end `result: PASS`; report any `FAIL`/`MISS` line with
  the page. It covers the numbers below except the ring offset, fades, scrolling and overlays.
- Generate the reference pages with `uv run python -I docs/ui/ui-layout-gen.py xbox peek`.
  Measure screenshots in 960×540 effective pixels (halve the coordinates on a 1080p capture).
  On Home, Recommended library landings and movie/series Detail, check x=54–906.
  Check the hero logo slot at y=72.5–138.5, metadata y=154.5, the two-line 426-wide
  synopsis at y=178.5–210.5, and the details line at y=218.5. The button band at
  y=250.5–290.5 is reserved on all four surfaces and populated on Detail.
- Verify the first heading at y=314.5 and art at y=350.5. Check eight 92.5×138.5
  posters or four 201×113 thumbnails, with one caption line. Movie cast uses eight
  92.5-wide slots with a round 92×92 photo, name and role. On all poster slots with
  overlay data, inspect the badge text on its dark ground at 8 epx or larger.
- Focus the first and last full slot. The poster or wide card stays at its resting
  size. Its 2 epx ring is 4 epx away from the artwork and reaches x=48 or x=912.
  Move past a full slot and check that the row advances one 108.5 epx poster pitch
  or one 217 epx wide pitch. The next slot starts at x=922. At the end of the list no hint card remains.
- Edge fade (ui-spec §2.3 rule 4, `Services/EdgeFade.cs`): every row has one fixed mask, opaque from x=48 to x=912
  and linear to 0 at x=0 and x=960. After a scroll the card before the first slot shows in the left margin (to x=38)
  and fades exactly like the hint card on the right. Hold Right along a long Home row, the cast row and the episodes
  row and watch cards cross x=912 and x=48 during the scroll animation: the fade must stay continuous (no line, step,
  flicker or frozen frame) and no row may go blank. The rings of the first and last slot stay fully bright. Check a
  1080p and, if available, a 4K output for a sharpness change at x=48/912 (the margins are drawn from a capture).
- Grids under layout v2 (catalog, Library Browse, Library Collections, a collection, Person, Search, Watchlist): the
  same static ramps on the top and bottom margins. The row in the bottom margin fades from y=513 to 0 at y=540, and
  content scrolled into the top margin fades from y=27 to 0 at y=0. A grid under a fixed header (Watchlist's title)
  has no top ramp: note any page whose content still reaches its top edge (ui-spec §2.3 rule 4, "watch for any").
  `scripts/bale-debug.sh mem` counts up to 2 surfaces per loaded v2 row or grid (`EdgeFade`), released during playback.
- Open Detail by pressing A from the title currently shown in the hero. Verify its
  logo and backdrop stay in place. Compare `scripts/bale-debug.sh mem` before opening,
  on Detail, and after Back. Expect `hero-layer-reuse` to increment for each handoff
  and no new `hero-layer-rebuild` for the same title. Check Home and a library landing.
- Follow the series tabs at y=314.5, height 28, to the four wide episode stills at
  y=358.5. Check the episode number and title, watched check, in-progress bar,
  selection when changing seasons, and focus when returning from an episode.
- Check Detail metadata and plain playback details. With a resumable title, check
  remaining time and the progress bar inside Resume, then try Restart and Trailer.
  Open More and exercise the available playback selectors and existing actions.
  Open and dismiss the synopsis reader from Home, a library landing, and Detail.
- Relaunch with v2 off and confirm the v1 default and compact previews still behave as before.

## Related open decisions

- Text below Microsoft's minimum sizes (`docs/store-readiness.md`, "Decisions for the owner").
- Accessibility work, deferred (same file): high contrast and contrast over artwork fit naturally into this review.

## Official-app inconsistencies to raise with the Silo maintainer (owner, 2026-12-01)

Collected as we find them; a short note for the owner to send later.

- Title text case: Home's marquee shows a title without logo art as written; tvOS Detail upper-cases the same title
  (`TVDetailHero.swift:550`), so the same title reads differently on two screens.
- Side margins differ per screen on tvOS (library grid 8 epx, Home rows 40, Detail 50, player 80, Next Up 90).
- The library grid ignores the TV safe area (posters at the screen edge, A–Z rail touching the right edge).
- The focused episode's air date on series Detail runs into the bottom title-safe margin.
- Empty Watchlist copy "Tap the bookmark icon on any item to add it here" assumes touch, on a TV app.
- Android TV's leftover `tvPageStartPadding = 12.dp` puts History 12 dp from the edge; Home rows 44 left / 40 right.

## Focus router preview (owner 2026-12-02)

The router is part of every build since rail model phase 4 (2026-12-03); the `focus-router` switch and the original
handlers it fell back to are gone (docs/rust-port.md "Rail model (phase 4: all builds)"). Run the landing and Detail
checks with compact layout on, then spot-check the same routes with default layout. Drive real keys
with `press` and `key`. Use `focus` and screenshots to check the focused control, heading and offset.

| Rule | Home, Movies, Series and For You landings | Movie, series and episode Detail |
|---|---|---|
| 1. Vertical steps | From a card past the first slot, Down enters the next rail, then Up returns to the same card. Up from the first row enters the selected tab. Down from the last row stops. | Up from actions enters a cut-off synopsis and stops on the action when the text fits. On a movie, Down enters cast, trailers or posters, whichever comes first. On a series or routed episode, it enters the selected season, then episodes, then the visible supporting rows in their displayed order. |
| 2. Horizontal boundaries | Go Left on the first card and Right on the last, including Explore All where present. Focus stays in that rail. | Check both ends of actions, season tabs and each card rail. Episode boundaries stop. |
| 3. Entry targets | Visit a later rail, move across it, go Up and Down again. Entry selects its remembered card. An untouched rail starts on its first card. | Enter the actions after leaving a secondary action focused. Entry uses that action, or Play on a new page. Enter seasons from actions and episodes from seasons. They use the selected season and the remembered or next-up episode. |
| 4. Empty zones | On empty or failed Home, move Up from the visible action to the bar, then Down. In an empty library, verify Back still goes Home. | Open a title missing cast or trailers, and a series with an empty season. Vertical moves skip empty rails and leave the remaining sections reachable. |
| 5. Stable focus | Keep a card focused across a quiet refresh, then remove a focused Continue Watching card from its menu. Focus follows the surviving card or its neighbor. | Wait on an action while supporting sections load. Switch seasons and move into the old episode list before the replacement arrives. Focus stays on the current control or goes to the surviving episode or its neighbor. |
| 6. Back order | Open a card menu or a bar dropdown and press Back once. It closes and restores the opener. With the router on, Back from a bare tab returns to content, then Back from a library or For You goes Home. Back from Home content leaves the app. Verify the off path still goes to the bar first. | Back from More or a playback selector closes it and returns to its action. Back from a card menu returns to its card. A subsequent Back pops Detail. Hold Back on a menu and check it closes only one layer. |
| 7. Return | Move beyond the first viewport of a rail, open Detail, then Back. The same card, row, whole-slot offset and focus ring return. | From a later supporting card, open a nested Detail or Person page, then Back. Repeat from an episode with playback. Check the same card or action, offset, and focus ring. |
| 8. Scroll ownership | Up/Down pin the row heading. Moving across a viewport boundary advances one whole slot, and bumpers, triggers and Page Up/Down leave focus and scroll in place. | Up/Down anchor supporting sections. Actions, seasons and episodes stay pinned on the first screen. Horizontal motion stays within a rail and paging keys leave scroll in place. |
| 9. Top bar | On a plain tab, Down returns to the remembered content. Dwell on a library or For You tab for 250 ms with the router on, then Down to enter its menu. Check Up/Down within the menu, Left/Right between library columns, and Back to the anchor. Compare the original dwell with the router off. | Up from actions never reveals the bar. Check that menus above the page capture the D-pad until dismissed and restore the action or card that opened them. |

D8 amendment (owner 2026-12-02) restores a reader for every non-empty Detail synopsis as a deviation from tvOS
(0.2.897 limited it to cut-off ones; console-checked 0.2.898: focus, reader, Back, Down to the remembered action).
Run these checks in both Detail layouts with the router on and off.

- [ ] From Play and a secondary action, press Up on long, fitting and empty synopses. Long and fitting
  synopses take focus; an empty one doesn't. Its focus highlight leaves the text and hero in place. Left, Right and Up stop.
  Down returns to the last action, with Play as the default.
- [ ] Press A to open the reader with the item or episode title and full synopsis. Scroll both ways
  with the D-pad and left thumbstick. Back and B each close the reader and restore focus to the synopsis.
  Reopen it and verify it starts at the top.
- [ ] Compare the series overview, a focused episode and Show Series Info. Confirm the reader follows
  the displayed synopsis and focus goes to Play if a focused synopsis becomes empty. The reader's title and Close button are
  centred on the card (a lone button sat 12 epx left before 0.2.899). Verify the
  Home and library synopsis remains outside the focus order.

Console check (0.2.896 = cbb32c56, 2026-12-02 night, compact layout + router on): no crash. Peek fix confirmed: on movie
Detail the next section ("Trailers & More") is no longer visible on the first screen. Detail (movie): Up from actions
stops; Left at Play stops; Right walks the actions (disabled Version skipped); Down → cast (first card), Left at the
first card stops; Down → trailers; Up → cast, Up → the last-used action (Subtitles); Back pops to Home on the same card.
Detail (series): Up from Play stops; Down → the selected season; Left/Right walk seasons (selecting); Down → that
season's first episode; Left at the first episode stops; Down → cast; Up → episodes → season tab → Play (now "Play
S09E01" for the selected season). Home: Up from the first row → Home tab; Up again stops; Down → remembered card; Down
through every row and past the last row stops; rows return to their remembered cards. Not verifiable with injected keys:
Back on Home content with the router on returns "not handled" so the system leaves the app — the debug key isn't a system
Back, so it stays; check with a controller. Not checked: overlays/dropdown Back order, card menus, item removal, return
from Person/playback.

Check Library Browse's partial last grid row and Calendar's Back behavior. Those pages still use their existing handlers.

## Layout v2 overlays

Compare these checks with layout v2 off.
After closing each overlay, run `scripts/bale-debug.sh layout-check` to confirm the page underneath is back at rest.

- Open the Detail synopsis reader and a series reader from a landing card's **Details** action. Check the 62% scrim,
  safe-area centering, 426 epx card, facts, italic tagline when present, left-aligned synopsis and centered Close
  button. Use Up and Down on a long synopsis. When the card reader finishes loading, verify the season count appears.
- Open Sign Out with one and with multiple accounts on the server. Check that Cancel takes focus, the equal-width
  buttons stay inside the card, and the longest action label is readable. Move focus to each destructive button
  and check the two reds. Check safe focus in HTTP consent, server removal and profile deletion.
- Open Detail's **More** and drill into Audio, Subtitles, Quality and Edition when available. Check the 40% scrim,
  content-right alignment, bottom at the opener, 256 epx panel width and accent check. A row with details is 48 epx in
  two lines (the choice in body text over its details in caption size, #C8CCD2 at rest, #555555 focused), a row
  without is one 40 epx line; the focused pill's radius is 24 or 20 epx. Long details end in an ellipsis only past the
  row. Back from a picker should focus its row in More. Back from More should focus the More button.
- Capping with two-line rows (ui-spec §B.3): between the opener (y=290.5) and the safe top a Detail list holds four
  two-line rows, so More with three playback values, Audio with four tracks or Subtitles with Off and four tracks now
  scroll (renders `o-more`, `o-audio`, `o-subs`). Use a list with enough subtitle tracks to cap the panel. Check the
  count, safe top edge, row-by-row scrolling, entry on a selected track off the first screen, and the hints at the
  start, middle and end: each is half of the row it cuts (24 epx for a track, 20 for Off) and fades linearly to 0.
- Open card menus on the left, right and bottom of the content area. Check the M gap, side swap and safe-bottom
  adjustment. On a landing page, check the scrim covers the top bar. Press Back and check the exact card regains
  focus without shifting its rail.
- Check that the page focus ring disappears behind each overlay. Use D-pad, keyboard and both a tap and a hold
  of Back to check that only the top overlay closes and its opener regains focus.
