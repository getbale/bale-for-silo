# UI decision log

Why the spec says what it says: who decided, when, which renders were compared and what was rejected. The rules
themselves live only in `ui-spec.md` and `behavior-spec.md`; this file never overrides them. Render names refer to
generator outputs (not in Git). Newest decisions are added under their area.

## Foundation (ui-spec Part A)

- **Font** (owner 12-02): Inter. Compared on real pages and rejected: Figtree (no Greek, Cyrillic or Vietnamese,
  9 % smaller lowercase), Manrope (harder to read), plus 15 other open fonts checked for coverage.
- **Badge font** (owner 12-03): Plus Jakarta Sans, the web client's badge font, for badge text on artwork only.
- **Edge fade** (owner 12-02, made symmetric and seamless 12-03). Rejected: hard cut at the screen edge (chops
  titles), cut at the safe line (no hint), and the first build's per-card 50 % → 0 fade starting at the safe line
  (left side vanished, a visible line mid-scroll).
- **Card badges** (owner 12-03: "no reason the badges should deviate from what I see on the Web"): drawn exactly as
  the server's card-overlays settings and the web client say. The live picks of 12-03 (5 epx, 1 epx gap, Pill 0.3 em)
  were made against Bale's non-matching rendering and were superseded by that rule; wide cards use the reference
  size (owner 12-03 picked the same live). Caps centring fixed in the app 12-04 (0f4d214a) and in the renders 12-04
  (09e07dde), after the renders were found still drawing the old badge.
- **Small text** (12-01, concern 1): tvOS sizes over Microsoft's minimum (D10).

## Hero and rows (ui-spec B.1)

- **12-02:** Home's button band stays empty (option A: hero identical to Detail, nothing moves). Posters 8 across
  (at 9 the badges cover too much); this lifts the first-row line to 314.5 so the hero synopsis is 2 lines (every
  synopsis opens in full) and the logo slot stays 66 tall (render v10-p8-pages). Labels stay in mixed case.
- **Details line** (owner 12-02): one plain line replaces the VERSION/AUDIO/SUBTITLES strip and the TMDB pill.
- **Rating boxes** (owner 12-08): scores in small boxes in each source's true colours with a contrast outline, so
  sources stay distinguishable without the TMDB pill's width. Rejected: coloured star or number only (B, C; ambiguous with
  several sources), short names in brand boxes (E; too close to the brands' logos, which Silo avoids).
- **Text on artwork shadow** (owner 12-08): 25 % (compared 0–55 %); one shared token for all text on artwork or video.
- **Resume progress** (owner 12-03, "Tint"): replaces the progress bar band under the button.
- **Detail action row** (owner 12-06, option C): fully labelled buttons (A) overflowed in long languages (Ukrainian
  labels ~74 % wider than English, Inter measured; the row ran into the art and pushed "…" off screen). B (every
  button collapsed like the nav bar) hid Resume's time left and progress once focus moved; C keeps Play/Resume
  labelled and collapses the rest. An adaptive variant (labels when they fit) was offered and not taken: the page
  would look different per language. Checked on a series page in English and Ukrainian before approval.
  Worst case over all 44 upstream languages (Bulgarian, Start Over focused: 640 of 852 epx, the row reaching about
  three-quarters of the screen, collapsed circles over the backdrop) rendered and accepted by the owner 12-06.

## Pages (ui-spec B.2)

- **Leave confirmation** (owner 12-08, render o-leave): Back on Home asks "Leave Bale?" (Stay / Leave, Stay
  first, Back = Stay). A deliberate deviation: no official app confirms; stray Backs from a remote or a gamepad
  closed the app too easily. Rejected: "Press Back again" notice (two quick Backs still quit).
- **Top bar** everywhere the landing's bar, so it never moves between pages (12-04).
- **Grid pages** (owner 12-04, option G1, render g1-aligned): replaces the bottom-anchored grid (v12-grids).
  Fade under the header instead of content behind it: owner-approved direction 12-04.
- **Empty states** centred on the screen, not in the box under the header (owner 12-04).
- **A–Z**: no side strip at rest, so grids keep the rail size; "Jump to letter" control (v12). Chooser as a
  right-edge column (owner 12-04, with input from people using the other clients: keep it on the right). Concepts
  compared 12-04: A edge column, B letter row in the header, C side sheet, D letter wheel, E column in the last grid
  slot; picked A+D "magnified column" (render x-library-az); final OK 12-04 after the re-render on the cleaned spec
  (chosen letter in derived accent text, bold). Rejected: a large preview letter beside the column (busier), top
  letter row (B), side sheet (C), wheel (D: 7 letters visible, no overview), the last grid slot (E). Header above
  the scrim with "Jump to letter" selected: proposed with the re-render, taken with the OK.
  All as the grid glyph (owner 12-04, after the console check): the word in the one-letter chip "doesn't line up,
  it's not clean". Compared: All at 8u in the same chip, the glyph, All as a fixed pill above #–Z. Glyph picked; a
  6u size floor for the glyph (and for #) rejected: with the highlight away from the top, today's sizes read cleanest.
  All takes the accent when no letter is set (owner 12-05: All is the default, and the accent marks the current
  position); the console had marked only a chosen letter.
- **Calendar** (owner 12-02, option A, render v14-calendar-A): agenda. Rejected: day tiles (v12), stretched tiles
  with thumbnails (v13), one poster row (v14-B). Owner 12-04 kept it over the hero/aligned options C1/C2.
- **Calendar header and day strip** (owner 12-05, renders in the 12-05 session: t-closed, e-open, the worst-case
  sheets p-bg / p-cs / p-ar / x-sheet, picker levels r-sheet2). Path:
  - Day pills: weekday over number (two lines, 52 × 36) after measuring all 39 languages. Rejected: "Wed 30" on one
    line (CLDR Vietnamese "Thứ 4, ngày 30" made the strip 858.5 epx, wider than the content), numbers only (the
    weekday is the useful part), narrow pills sized for English. Indicator options A/B/C compared; the release dot
    gave way to accent numbers (below).
  - Week arrows (bold chevrons, 12-05 morning) and the "This Week" title replaced by a sliding strip (owner idea):
    the selected day stays in the middle, outer pills fade. It removed the chevrons, which is what let the Bulgarian
    filter keep its label + ▾ (side space 168 → 204 epx). Weeks no longer page Monday–Sunday: a deviation.
  - Caption under the strip ("Calendar · This Week · December 2026", then relative words) dropped: the tab, the
    first row's heading and the month button say it all. The header block is centred between the bar and the rows.
  - Today pill beside the month button rejected: it doesn't fit in other languages; Today lives in the picker only.
  - Month button: month only, the shorter of CLDR LLL/MMM, the year only outside the current year; numbers ("12/26")
    not chosen (the owner preferred the name). Worst case in the shortest form: Arabic "أغسطس" 42.5 epx; Vietnamese gets "thg 10".
  - Picker: only the weeks the month needs (owner: it's a popup, resizing is fine) instead of a fixed 6 rows; title
    as a pill with a white label (reads pressable); Today with a white label; months and years levels with unlimited
    paging (bound 1900–2100). Marks: first drafts showed today, the selected day and the current year at once (the
    owner asked why two years were highlighted) → one mark per meaning: today on the days level, a faint "came
    from" band on the months and years levels.
  - Release days: the dot became accent-coloured numbers (owner 12-05), a named exception to "no accent labels on
    pills", because the rows carry the same information without colour.
  - Data: one request per calendar month (server window ≤ 31 days); about three months in memory.
  - Filter: one menu pill with upstream strings (Following, Trending, All); icon fallback not needed.
  - Reaching the month button and filter from the sliding strip: shortcuts (View/Menu), a "grab" mode on the strip
    and bumpers were considered; the owner chose two header lines (buttons above the strip, 12.5 epx gaps, render
    f-full with the safe lines; rows unchanged), so Up from the strip reaches them.
  - Selectable days: first only release days and today; then every day (owner 12-05, later: the strip slides
    through every day, so each one loads, and an empty day shows the empty state). Empty state: centred icon + line
    (option B) over a single line where the cards start (A, read as a failed load).
    Text: the web's per-day line "Nothing scheduled for {date}." for every filter (owner 12-05), over per-filter
    lines (Android's say "this week"; two would have been new Bale strings); the web's filter buttons left out.
  - Week jump on LB/RB, gamepad only: TV remotes have no bumpers (owner 12-05).
  - Rows: the agenda (selected day, then the following days, as the official apps list a week) gave way to a day
    view (owner 12-05, renders e-busy / e-few): only the selected day's releases as a top-anchored grid, no day
    heading, a white today bar in the strip. Bottom-anchored grids (d-head-busy, d-nohead-busy) left the header
    floating. Kept as **provisional** while the page shape is compared with the first-party apps (they show one week per page).
    A 12-05 note that the Android phone app lacks the All filter was wrong: it came from the demo account; the
    calendar works the same on Android mobile.
  - Day grid cards (owner 12-05): 4 per row, the standard wide card (renders w4-busy, g-grid). Compared: 5 per
    row (the agenda's 72u card; left a blank band once the day heading went), 7 per row for three full rows
    (r3-7: cut-off titles, tiny art), titles grouped by exact time (t-rails: sparse rows, most titles have no
    time) and by quarters of the day with rows of 5 (g-quarters: needs five new strings; on most days only
    Evening + no time). The grid already reads in time order (server order). Checked afterwards on the owner's
    server (Oct–Nov 2026): almost every title has a time (14 of 610 without), a median day has 10 titles (max 25)
    across 3–4 quarters, but 479 times are wall-clock only and can't be placed in the viewer's zone. Owner kept the
    grid (12-05): 10 titles fit about one screen of the grid, quarter rows would be sparse, and quarters can't be
    placed reliably without the zone.
  - Month button: month and year always (owner 12-05), CLDR yMMM; before, the year showed only outside the current
    year (the shorter of LLL/MMM otherwise).
  - No library filter (owner 12-05): the web client can narrow the calendar to one library (the server takes
    `library_id`); the Android apps can't. Bale keeps the single Following / Trending / All menu, which is cleaner.
  - RTL checked for size only (mirroring changes no sizes); the app-wide RTL pass is later.
- **Person** (owner 12-02, option 2, render v15-person-options): plain background, no title backdrop.
- **Search** (12-04): single header line; the People rail is a lead-in that scrolls away; result rows then rest on
  the grid pages' lines.

## Overlays (ui-spec B.3)

- Render v16-overlays. Long lists capped with a half-row hint (owner 12-02, render v18-long-list); two-line rows with
  details (owner 12-03, option C). Card menu "Details" entry (owner 12-02, concern 16).

## Components and memory (ui-spec B.4, B.5)

- Loading state, caption scroll (as tvOS) and decoded artwork in menus: owner 12-03. Top-bar menu settled and
  console-checked 0.2.878 (tvOS dropdowns).
- **Icon top bar** (owner 12-05): text pills gave way to Lucide icons in circles, the focused tab expanding into a
  labelled pill, Search first, the group centred. Text tabs at equal widths failed in 7 languages; natural widths
  fitted (Russian 51.5 spare) but crowded the bar once Search moved in. Current-page marks compared: accent bar,
  accent icon, accent dot; the bar chosen, under the icon and moving under the label on focus. This replaces the
  12-04 "no accent in the bar" rule. Icon set: Lucide (ISC), compared at stroke 1.5 / 2 / 2.5 → 2.
- **Back bar** (owner 12-05): pushed pages had no bar, so Back was only the controller key. For consistency they
  now keep the wordmark and get a Back button in the profile button's place, built like a top-bar tab. Icons
  compared: arrow-left, chevron-left, undo-2, corner-up-left, corner-down-left (reads as Enter), reply,
  circle-arrow-left, arrow-left-to-line → `undo-2`; then undo-2 at stroke 1.5 / 2 / 2.5 and sizes 16 / 18 / 20 →
  the top bar's own 8u and stroke 2, for consistency (stroke 2.5 looked heavier than the label).
- **Calendar card fallbacks** (owner 12-05): after the still and the wide art, a title's logo over its own blurred
  poster (owner: "works SO well", the direction to take), then the logo alone on the card fill, then the whole
  poster over its own edge colours (variant D), then the empty card. Compared first: the cropped poster (cut titles
  off), the whole poster over a blurred copy, blur strengths A–D, the logo on the art (rows of uneven text), the
  logo on a plain fill vs over its poster (hybrid chosen).
- **Wide card art elsewhere** (owner 12-06): the Calendar order replaces the cropped portrait poster on Home's
  progress rows (the crop kept a zoomed middle strip and lost the title). For episodes without a still the series'
  wide art alone was rejected: it repeats the page's own backdrop and reads like a real still; the series' logo
  over that art, blurred and dimmed, reads as "no picture" and matches the Calendar's logo cards.
- **Accent override** (owner 12-05): after the Calendar numbers and the accent bar, a study of server accents that
  read badly (grey, white, navy, purple, pastels, muted; sheets acc-sheet2, acc3/new-s). Explored and not chosen:
  a chroma fallback to the default blue (per colour mixed two accents on one screen; whole-accent broke "match the
  server"), OKLCH lightening instead of mixing toward white (navy and purple still washed out), a saturation floor.
  Chosen: keep the server accent as is and add a per-profile override in Settings (owner: "the easiest way
  forward"). Xbox colour filters cover colour blindness; a games-style colour-blind preset was not needed.

- **Season tabs** (owner 12-06): the "8 episodes" caption after the tabs existed only in the generator (never in
  the app or the spec) and scrolled out of sight on long series. Compared: a counter pinned to the row's right end
  ("10 episodes" / "2 / 10"), the count in the focused episode's caption, a position bar under the rail, and the
  focused tab expanding with its count; the owner chose the expanding tab, with "left" for a started season and the
  total otherwise. For progress the owner rejected a light fill on watched parts (finished seasons looked selected),
  a line inside every pill (row of underlines) and a check mark on finished seasons; chose a darker shade on the
  unwatched part of a started season only. Checked over five backdrops: the row sits under the backdrop's bottom
  scrim, so art barely shows behind it.

- **Loading look** (owner 12-07). The console showed the platform's old dot ring in six hand-set sizes and
  colours. From nine ideas (arc, breathing arc, dots, bale bands, card trace, level bars, player start screen, page
  skeleton, app start) the owner chose: page skeletons for pages, the player start screen, the app start screen, and
  the bale bands as the one symbol for everything else. Rejected: rings and dots (generic), card trace (owner
  preferred the bands). Renders: `ui-layout-loading.py` (home, detail, grid, player, start, marks).
  Approved 12-07 after animated renders of each use. A lone mark under a heading looked sparse, so a section whose
  shape is known (Person works) uses a skeleton too (owner). Player buffering left as is until the owner reviews it.
  Console 0.2.980: the start screen waited for the spinner's 500 ms show delay (from Android TV's
  PlayerSpinnerVisibility), so starts opened on black first. Owner 12-07: drop the delay for the start screen only;
  buffering keeps it.
  The start screen keeps the title art (owner 12-07): removing it was tried, but the second logo seen on the console
  was the Detail page fading out, not the backdrop.

## Open items and ideas

Keep this list current: add an item when it comes up, remove it when it is decided (the decision goes above, the
rule into the spec).

**Pending decisions**

- Accent (draft in ui-spec §2.2, owner 12-04 "not final but for now yes"; maintainer 12-04: "Accent color's should
  just be based on whatever the server/user has set"). Focus and the primary button stay white for now. Where the
  first-party apps use the server accent: web primary buttons, focus ring, sidebar, progress bars, the player's
  timeline and selected row; tvOS and Android TV only the sign-in/profile backdrop tint; Roku none. Still to decide,
  ideas that no first-party app has: (1) selected-but-unfocused pills and tabs in accent tint + accent text (decided
  12-04: no, B.4 Pills), (2) Settings toggles and picker on-states, (3) loading indicators (decided 12-07: accent bands in the Bale mark, B.4 Loading),
  (4) the current top-bar tab while focus is in the page (decided 12-04: no accent; superseded 12-05 by the
  accent bar, Components below). Render: accent sheet (four
  accents).
  Owner 12-04: no non-neutral colour behind text (a server may pick an accent that breaks readability), so accent
  fills under labels (tint, accent primary button) are out; accent may be text, a line, a dot, an outline or a glow
  on neutral fills. Owner 12-04 (later): no accent-coloured labels on tabs and pills either; accent text stays
  where it marks a single item, such as the chosen A–Z letter. Bar under the label dropped (owner 12-04). Remaining
  Filter pills decided 12-04 (ui-spec B.4 Pills): the top bar's language on the page: white 10 % pills with 60 %
  labels, selected or active = 20 % pill + white label, focus = white outline cursor; no fill, bold or accent.
  Renders: Favorites, Calendar day pills (the release dot keeps its accent in every state, where the white fill
  forced it dark), grid header with A–Z open. Owner: "for consistency"; to be reviewed again on the console.
  Top bar decided 12-04 (ui-spec B.4 Top bar), after renders over the Moana backdrop, a pale sky, busy bright
  posters, flat mid-grey and the Movies grid: see-through pills, current page = firmer pill (45 % / 90 % vs
  35 % / 70 %) and white label (others 35 % at rest), focus = white outline cursor; no fill, no bold, no accent.
  Path and why: white focus fill clashed with white artwork (owner); grey focus fills (#B4B8C0 with dark text,
  #8A8F98 / #7C818A with white text) were either hard to read or close to the resting pills, and "something about
  the fill" still didn't work (owner) → outline cursor; bold current label rejected (owner: "bold doesn't work for
  me"); current label at 45 % vs others 35 % was too small a step → the step moved to the pill. Rejected earlier:
  accent tint, bar, glow, accent outline, dot (vanishes when dimmed), dim text without pills, collapsing the bar to
  the current page, current-page outline (white, then grey).
  First-party comparison (silo-apple TVTopMenuBar.swift, silo-android TvTopMenuBar.kt, silo-roku TopBar, all at
  12-04 heads): clear tabs with 62 % labels, current = white 14 % pill + 10 % hairline, focused = white fill,
  whole bar dimmed to 70 % at rest, no band behind it. Android TV added a shell-owned top scrim on 07-08 after QA
  found the tabs unreadable over posters (21c7a6925) and removed it on 07-13 to match tvOS "without a heavy
  top-edge shadow" (f8003f2ed). Over bright art their unfocused tabs fade into the image; Bale's pills are the
  answer to that QA finding without a band.
- Calendar logo cards (ui-spec B.2 day grid, steps 3–4): a dark logo can vanish on both backgrounds; proposal (not
  decided): skip a logo whose ink is too dark and fall through to the poster.
- Accent override (ui-spec B.2 item 8): list plus Custom decided (owner 12-05); palette = Silo's eight admin
  presets (owner 12-05, replacing the default-blue + Okabe-Ito proposal; found late: the admin picker should have
  been checked before the accent study); Custom = a colour picker (owner 12-05, not hex entry); 12-07, render approved: a 36-swatch panel (12 Tailwind hues × 400/500/600,
  no greys; chosen over all 18 hues with greys), like the preset grid a TV browser shows for the server's `<input type="color">`.
- Settings value rows (behavior-spec PM-Settings-2..5, owner 12-07): on/off flips in place, panels preview inside
  and apply on Select, locked rows dimmed but focusable (all as tvOS). Choice rows: panel (PM-Settings-6),
  picked over inline cycling (renders x-settings-choice-panel / -cycle): long lists, every step would apply,
  Left already returns to the rail.
- Settings categories and rows (ui-pages B.2 item 8, owner 12-07): tvOS panes + Bale v1; Audio split out, General
  becomes Appearance, Diagnostics under About; unbuilt features hidden, not dimmed.
- Settings labels and descriptions (owner 12-07): clear labels over tvOS wording (renames in ui-pages item 8);
  every row gets a description line for the focused row, chosen over an info button (extra press per row, or a
  gamepad-only key). Locked rows 40/55 %, destructive rows red, description on the bottom edge: approved with
  the renders.
- Concerns 2, 3, 5, 6, 14 (table below).

**Known gaps** (spec decided, not done or not checked)

- Grid load-error panel still uses the v1 style (B.2 item 4).
- Not yet checked on the console on v2: History (concern 13), Collection, Home empty state, the series episode gap
  (concern 11).
- Calendar, Settings and overlays not on layout v2 (ui-spec B.6); then the build check for literal XAML sizes.
- Unused `calendar_wide` card tokens kept because Bale.Core and its tests still use them; remove when the Calendar
  is built.
- RTL (ar, iw) app-wide pass (ui-spec B.7).
- Information architecture map (B.7) to fill in.
- §2.5: Microsoft's GDK safe area (50 / 20 epx) vs the UWP 48 / 27 epx Bale uses; confirm which applies.

**Ideas, not planned**

- Y shortcut with an on-screen hint for the card "Details" reader (concern 16).
- Display-resolution matching toggle in Settings (0.2.x).
- Present the v2 layout system to Silo's UI/UX lead once it is final.
- After the first release (owner 12-04): a Rust effect layer over the XAML page, drawn by bale_gpu (D3D11, SM5).
  XAML keeps structure, focus and text and reports item bounds; Rust draws analytic rounded-rect glows with the R2
  dither in one layer above the rows, so cards can glow without row clipping or extra padding. A step towards a
  Rust UI (FerroUI proof of concept). Until then a glow, if chosen, is limited to pills and tabs (it must fade
  within the S gap; rows clip at the focus reach).

- **Neat geometry** (owner 12-05, §1 principle 1): strict geometry gave way to "neat" geometry after the Calendar
  menu triangle: centred on its box it read high, on its flat side low; centred on its centroid (moved down 1/6 of
  its height) it read centred. Optical corrections are named rules, never per-screen numbers.
- **Calendar controls** (owner 12-05): filter as one menu pill "Following ▾" with a larger triangle, optically
  centred. Six-day strip to fit three filter pills rejected (a week must show seven days). Week arrows (bold-line
  chevrons, style 4 of 6 compared) were chosen, then dropped with the sliding strip (Pages above).

## Owner's design concerns (from v1; review)

Add each concern as the owner raises it. Once decided, put the rule in the spec and mark it here.

| # | Date | Screen | Concern | Decision | Moved to |
|---|---|---|---|---|---|
| 1 | 12-01 | All | Small text: tvOS sizes vs Microsoft's minimum (D10) | tvOS sizes | §2 |
| 2 | 12-01 | Home vs Detail | Title case differs between screens (upstream inconsistency) | open | |
| 3 | 12-01 | Settings | "Ghost" focus marker left on General when moving to a profile | open: check tvOS | |
| 4 | 12-01 | Top-bar library menu | Section column's top edge sits lower than the library column's | Match tvOS for now (owner 12-01): tvOS aligns the first section row with the focused library row (`TVCascadeSelector.swift:156-213`), not the panel tops; may revisit (same padding and header size in both panels) | §B.4 Top-bar menu |
| 5 | 12-01 | Sign Out dialog | Third button truncated "Sign Out & Remove Se…" at tvOS's 130 epx buttons (the three-button form looks Android-TV-derived; check tvOS) | open | |
| 6 | 12-01 | Sign-in (password) | Right-hand "Use your phone" panel is a tall mostly empty box | open: compare tvOS | |
| 7 | 12-01 | Profile picker via Switch Profile | Back quits the app; tvOS reopens the previous profile on the page it was on | Fixed ad0065e8, console-checked 0.2.880 (Settings card, profile menu) | behavior-spec |
| 8 | 12-01 | All rails (Calendar first) | Safe zone is a boundary for critical info; rails should rest on a fixed, symmetric slot grid and scroll in whole slots. Measured 0.2.880 Calendar (130 epx cards, 20 gap): start = cards 48..928 epx (6th 16 epx past the right line); focus on card 6 jumps to the end; end = 12..892 (first 36 epx past the left line, last 68 from the edge). 6 cards = 880 epx > 864 epx between the 48 lines (tvOS fits at its 40 inset) | Done c624644c, console-checked 0.2.881; replaced by the v2 tokens | §1, §2 |
| 9 | 12-01 | Detail (owner reference screenshots, demo title) | Top area is an empty void: no wordmark, top bar or avatar | Owner 12-02: no bar; superseded by the v2 hero (B.1) | B.1 |
| 10 | 12-01 | Landing marquee vs Detail hero | Title block looks different per page | Superseded by the shared v2 info box (B.1) | B.1 |
| 11 | 12-01 | Detail rails | Rails start on the 48 line and end off-grid; series episode Detail shows a tall empty gap | v2 rows (B.1, §2.3); check the episode gap on the console | |
| 12 | 12-02 | Search | When the results are scrolled, the People header and photo draw over the top bar (console 0.2.885) | Fixed by the grid mask's header stop (B.2, 12-04) | B.2 |
| 13 | 12-02 | History | "YOUR LIBRARY / Watch History" header sits lower than other pushed-page titles | G1 header (B.2, 12-04); check History on the console | |
| 14 | 12-02 | Detail cast rail (movie) | At rest the cast rail's role line falls below the bottom safe line | open: check on v2 | |
| 15 | 12-02 | Parity process | D8 copied a tvOS removal that upstream made only as a side fix for touch-remote stray Up (silo-apple 89c015ca) | Rule: read the upstream commit before copying a removal (ui-spec §0) | §0 |
| 16 | 12-02 | Home and library cards | No way to read a title's full details without opening its page | Owner 12-02: "Details" entry in the card menu opening the synopsis reader. A Y shortcut is a possible later step | B.3 |
| 17 | 12-07 | Library Collections (console 0.2.988) | No page header, tvOS's six larger posters, and the first card's focus ring cut off at the left edge | Owner 12-07 chose option A of renders x-collections-a/b: grid-page rules with the header "<library> · N collections" | B.2 |
| 18 | 12-08 | Library Collections shelves (console 0.2.1007) | Shelf headings vanished into the top fade, unshelved collections continued on the last shelf's row, and headings on their own line broke the two-full-rows grid rule | Owner 12-08 chose render (d): Browse grid rules, the focused shelf's name right-aligned on the title line in Inter eyebrow style, other shelves dimmed | B.2 |
