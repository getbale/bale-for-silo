# Bale UI specification

Status: Bale's own opinionated TV design (owner 2026-12-02), written so a designer, a person or an agent can derive
every layout number instead of tuning it by hand. Committed 2026-12-02; presented to Silo's UI/UX lead when they
are ready (they work per surface: phone, tablet and TV each have their own design language).

The file has two layers:

- **Part A, Foundation (any surface):** platform inputs, tokens and formulas. Nothing in it is TV-specific; a phone or
  tablet spec could reuse it with its own surface rules.
- **Part B, TV surface (Bale):** how Bale's pages use the foundation: hero, rows, focus, overlays and each page.

Code follows this file. When the two disagree, one is a bug: fix the code, or change this file on purpose.

**Status** (updated with every spec change). Approved = the owner signed off; code may follow. Draft = written, not
approved. Pending = waiting on an owner decision. Open questions, known gaps and ideas: `docs/ui/decisions.md`,
"Open items and ideas". Which pages run on layout v2: §B.6.

| Section | Status |
|---|---|
| §0 How to change the UI, §1 Principles | Approved (12-02) |
| §2.1–§2.3 inputs, tokens, formulas | Approved, except §2.2 Accent: Draft (12-04) |
| §2.4 What each surface decides, §2.5 Porting notes | Reference notes; §2.5 has one open check |
| B.1 Hero and rows | Approved, built |
| B.2 items 1, 2, 4, 5 (header, grid pages, empty states, Search) | Approved (12-04), built |
| B.2 item 3 A–Z column | Approved (12-04), built; All as grid glyph built, console-checked 12-05 |
| B.2 item 6 Calendar (day view, sliding strip, month picker) | Approved 12-05 as **provisional** (upstream calendar unsettled); generators updated and renders approved (12-05); built, day dwell TM-14 console-checked 12-07 |
| B.2 item 7 Person | Concept approved (12-02); on v2 behind the preview (12-07) |
| B.2 item 8 Settings | Draft |
| B.3 Overlays | Approved (12-02/12-03); on v2 (12-07) |
| B.4 Components, B.5 State and memory | Approved (12-03); B.4 Pills built, console-checked 12-05 (fade timing not checked) |
| B.4 Top bar (icon bar), B.4 Icons | Approved (12-05, renders); generators updated (12-05); built (replaces the 12-04 text bar) |
| B.4 Back bar | Approved (12-05, renders); generators updated (12-05); built |
| B.1 Detail action row (Play labelled, other actions expand on focus), B.4 Season tabs (scroll, expanding count, progress shade) | Approved (12-06, renders); generators updated (12-06); built, season tab scroll and expand console-checked 12-07 |
| B.4 Wide card art (Home/library progress rows, episode rail) | Approved (12-06, renders); built |
| B.7 Information architecture | Draft |

## 0. How to change the UI (owner rule 2026-12-02)

1. **Spec first.** A UI change starts here: change a token or rule, never a number in XAML.
2. **Render.** Re-render with the generators (`docs/ui/ui-layout-gen.py` for Home, library and Detail,
   `docs/ui/ui-layout-pages.py` for the other pages, `docs/ui/ui-layout-overlays.py` for dialogs and menus, `docs/ui/ui-layout-accent.py` for the accent sheet (`BALE_ACCENT=#rrggbb`);
   `uv run python -I docs/ui/ui-layout-gen.py xbox|tvos|roku [peek]`, with Python 3.12 or later). The generators
   write HTML to the current directory. Set `BALE_MOCK_DATA` to a private JSON file containing the sample
   artwork, titles, captions and other content. Artwork and font paths may be relative to that file.
   Keep the data and renders containing it out of Git. With the variable unset, the scripts draw neutral
   placeholders. The default renders show the row-end fade and put Pill badges (the server-setting look) on every poster.
3. **Approve.** The owner approves the render.
4. **Build.** Code reads every size from `LayoutTokens` (Bale.Core), computed from the platform inputs with
   the same formulas; tests compare it with the generator's numbers.

**Token file.** Change numeric tokens and formulas in `docs/ui/ui-tokens.yaml` and record the design rules and reasons
here. Run `uv run docs/ui/ui-tokens.py all` to refresh the committed platform JSON (`docs/ui/tokens/`), then re-render
the affected pages for approval. The generators read that JSON, and Bale.Core tests (`UiTokensSpecTests`) check that
the corresponding C# values match. `uv run docs/ui/ui-tokens.py --check` verifies that the committed JSON is current;
the pre-push hook runs it when token files change.

Units: epx (effective pixels, 960 × 540 canvas at 1080p). Sources: an owner decision (dated), platform guidance, or
the official Silo apps (silo-apple/silo-android, file:line). Before copying something an official app removed or
restricted, read the upstream commit and note its reason (owner 12-02: platform trade-offs are not binding).

Why each rule is what it is (dates, renders compared, rejected options, the owner's concern list) is in
`docs/ui/decisions.md`. The v1 rules some unmoved code still follows are in `docs/ui/archive/ui-spec-v1.md`; never
take rules from there.

## 1. Principles

1. **Neat geometry, not strict geometry** (owner 12-05). Every number derives from the platform inputs plus named
   tokens (Part A). Where exact geometry looks wrong to the eye, an optical correction applies, but always as a named
   rule that says what it corrects (e.g. a triangle in a pill is centred on its centroid, not its box), never a
   hand-tuned number for one screen. Bale follows its own design; the official apps remain the reference for
   behaviour and features.
2. **The safe area is a boundary** for everything that matters: text, controls and the cards a row is built around,
   including their focus ring. Only art, fades and hints live in the margin.
3. **Nothing moves that doesn't have to.** The hero sits in the same place on Home, library pages and Detail; rows
   start on one shared line.
4. **Designed for everyone, not power users.** Labelled buttons, plain words, details on demand ("…", reader).
5. **One component per job.** A rail is a MediaRail, a grid a MediaGrid, a dialog a SkylineModalDialog; a fix in one
   place fixes every screen.
6. **Playback owns memory.** Menus tear down during playback and rebuild on exit (owner 2026-11-30).
7. **Fit the console.** Every design choice is checked against the measured memory and GPU limits.
8. **Language neutral** (owner 2026-12-05). Every text-bearing element is designed for the worst case across all
   languages the official apps ship (39 today: silo-android `values-*`, silo-apple `Localizable.xcstrings`), not
   for English. Labels, dates and numbers come from upstream strings or CLDR formats, never from English word
   order. A fixed width is sized from the widest string measured across those languages; a width that would only fit
   English is a defect. A rule that relies on a fit cites the measured worst case (language, string, width), and
   the render check covers it. Where a string can't fit, the layout changes (or a named fallback applies), never a
   cut-off label. RTL mirroring is part of this principle (open: §B.7).

# Part A: Foundation (any surface)

## 2. Platform inputs, tokens and formulas

### 2.1 Platform inputs

A platform supplies only its canvas W × H, its safe insets (side, top) and its rounding step (the smallest value
every scale it uses turns into whole pixels). Everything else derives.

| Platform | Canvas | Safe insets | Step |
|---|---|---|---|
| Xbox (Bale) | 960 × 540 epx (×2 at 1080p, ×4 at 4K) | 48 / 27 epx | 0.5 |
| Android TV | 960 × 540 dp | 48 / 27 dp | 0.5 |
| tvOS | 1920 × 1080 pt | 80 / 60 pt | 1 |
| Roku | authored 1920 × 1080 px, shown ×2/3 at 720p | 96 / 54 px (action-safe) | 3 |

Roku's step of 3 makes every position whole at 720p; the generator checks it. Details and sources: §2.5.

### 2.2 Tokens

**Unit:** u = H ÷ 270 (Xbox 2 epx, tvOS and Roku 4). All tokens are multiples of u, snapped down to the step.

| Token | Value | Xbox epx |
|---|---|---|
| Gaps S / M / L | 4u / 8u / 12u | 8 / 16 / 24 |
| Text caption / body / heading / page title / dialog title | 5u / 6u / 8u / 12u / 10u | 10 / 12 / 16 / 24 / 20 |
| Line heights caption, body / heading / page title / dialog title | 8u / 10u / 14u / 12u | 16 / 20 / 28 / 24 |
| Button, menu row | 20u | 40 |
| Button icon box (= body text, so the glyph sits near the cap height) | 6u | 12 |
| Tab, pill, top bar | 14u | 28 |
| Logo slot (max) | 40u | 80 |
| Focus ring | 1u line at 2u offset; reach = line + offset (each snapped), so the ring ends exactly on the safe line | 2 / 4 / 6 |
| Corners: card / poster / dialog and panel | 6u / 3u / 8u; pills = half their height; ring = card corner + offset | 12 / 6 / 16 |
| Card minimum widths: poster / wide / cast / calendar wide | 44u / 96u / 44u / 72u | 88 / 192 / 88 / 144 |
| Card badges | from the server's card-overlays document × card width ÷ 185 (§2.3 rule 5); no Bale tokens | — |
| Menu panel width | 128u | 256 |
| Aspects | posters 2:3, wide cards 16:9, cast photo square | |
| Counts | hero synopsis 2 lines; one text line under every card (cast: name + role) | |

**Font:** Inter (Inter Variable, bundled) for every text style, including text inside buttons (XAML buttons don't
inherit the page font, so each one names it). Card badges alone use Plus Jakarta Sans (§2.3 rule 5). The BALE
wordmark is artwork, not UI text. Mixed-case labels next to icons use the optical centre (§B.1).

**Colours** (fixed values, one table):

| Use | Value |
|---|---|
| Page background | #0C0D10 |
| Text primary / secondary / tertiary (also picker details) / quaternary | #FFFFFF / #D6D6D6 / #C8CCD2 / #8A8E96 |
| Accent | the server's accent, derived per use (below); #2BB3E8 when the server sets none |
| Destructive | #D22F3F on light, #FF6B78 on dark |
| Surfaces: dialog / panel | #1B1D22 / #1C1E23 |
| Floating-surface shadow (dialog card, menu panel; as in the approved renders) | black 50 %, offset 6u down, 20u blur (Xbox 12 / 40 epx) |
| Fills on dark: rest / pill / selected tab | white 6 % / 10 % / 14 %; focused = white with #111 text (buttons; pills and tabs follow B.4 Pills) |
| Pills (B.4) | white 10 %, selected or active 20 %; labels white 60 %, selected, active or focused white; focus = white outline (focus line) inside the pill; no fill, bold or accent |
| Top bar (B.4) | #2A2C31 pills 35 % / 70 % (focus in the page / in the bar), the current page's 45 % / 90 %; icons white, other tabs' 35 % at rest; focus = white outline 1u inside the pill; the current page's accent bar (accent mark) is the bar's only colour |
| Progress tint (watched share inside the white primary button) | #C9CCD2 |
| Scrims: dialog / menu | black 62 % / 40 % |
| Badge ground | the style's own fill; bare-text styles get the edge scrim (black 85 % → 60 % → 0 over 3 badge heights) |
| Edge fade | one fixed mask per row/grid (§2.3 rule 4): opaque inside the safe area, linear to 0 across the margin to every screen edge, the same on all four sides; a capped menu's hint is half of the row it cuts, fading linearly from opaque to 0 |

**Accent** (Draft 12-04, owner: "not final but for now yes"). One rule: the accent marks *what is chosen or done*
(selected, played, on, new); white marks *where you are* (focus). The focus ring, primary buttons, body text,
destructive red and card badges never take the accent.

- Source: the server's `branding.accent_color` from `/api/v2/theme/branding` (admin setting; profiles have no accent
  since Silo settings revision 12) when it is `#rgb` or `#rrggbb`, else #2BB3E8. Read with the branding Bale already
  fetches, cached per server so nothing changes colour after launch (tvOS does the same).
- **Override** (owner 12-05): Settings → Accent colour (B.2 item 8) lets the viewer replace the server's accent with
  one from the palette below. Per profile, stored locally by Bale (Silo profiles carry no accent); "Server" is the
  default and follows the server. The chosen colour is the stored accent for everything below, so the derived
  colours and their checks apply unchanged. This is the remedy for an accent that reads badly (grey, navy, pale);
  Bale does not correct the server's colour on its own (rejected 12-05: decisions.md). Xbox's system colour filters
  already cover colour blindness.
- Derived colours, each mixed from the stored accent toward white in steps of 1/20 until it passes its check against
  every surface it can sit on (page #0C0D10, panel #1C1E23, dialog #1B1D22, the accent tint over each, and for
  accent text also the pill fills it sits in: white 10 % and 20 % over the page and the panel); the web
  client derives its accent text the same way (silo-server `web/src/lib/accentColor.ts`):

| Name | Used for | Check |
|---|---|---|
| accent text | text drawn in the accent (chosen A–Z letter, Calendar release-day numbers) | 4.5:1 (WCAG AA text) |
| accent mark | dots, checks, progress fills, toggle tracks, the player's played timeline | 3:1 (WCAG non-text) |
| accent tint | fill behind a selected, unfocused pill or tab | the stored accent at 20 % |
| accent ink | a label or knob on a solid accent mark (toggle knob) | white or #141417, whichever contrasts more; black when neither reaches 4.5:1 |
| accent backdrop | the sign-in and profile backdrop tint | hue kept, saturation ≤ 0.7, brightness 0.45–0.8 (tvOS/Android TV clamp), then mixed toward the page colour until white text over it reaches 4.5:1 |

- Over video or artwork the accent sits on a panel or scrim, or gets a dark halo (as the web player's timeline).
- Never colour alone: every accent state also has a shape cue (check, fill, dot, weight).
- Xbox high contrast on: system colours replace the accent.
- Uses: selection check, card and episode progress, the player's played timeline and selected panel row, the
  sign-in/profile backdrop, the top bar's current-page bar (accent mark; B.4 Top bar, owner 12-05, replaces the 12-04
  "no accent in the bar"), the Calendar's release-day numbers in the day strip and the picker (accent text; B.2
  item 6). Never as a fill behind text, never as a label colour on tabs and pills, never to mark a selected pill
  (B.4 Pills, owner 12-04). Named exception (owner 12-05): the Calendar's release-day numbers are accent text inside
  day pills, because the agenda rows below carry the same information without colour. Proposed, not decided
  (decisions.md open items): Settings toggles, loading indicators.

### 2.3 Formulas

1. Content edge = safe line + focus reach (Xbox 54 / 906). Text, headings and cards all align on it; a focused
   ring ends exactly on the safe line.
2. Cards: each kind has a minimum width (poster 44u, wide 96u, cast 44u, calendar wide 72u); count n = how many fit in the content
   width with gap M; width = exact fill, snapped (Xbox: 8×92.5 posters, 4×201 wide, 8×92.5 cast). Heights from the
   aspect ratio (2:3, 16:9; cast photo = width snapped to u).
3. First-row line = safe bottom − tallest first row of any page that shows the info box (Xbox 314.5). Row tops align
   on it on every page. Bottoms differ (cast ends 482.5, episodes 495.5).
4. Edge fade: every scrolling row and grid sits under one fixed opacity mask, not a per-card effect. The mask is fully opaque inside the safe area (so focus rings, which end on
   the safe line, are never dimmed) and falls linearly to 0 across the margin, from each safe line to the screen edge it
   faces, the same on every edge: right and left for rows, bottom and top for grids. No special cases: a
   grid under a fixed header takes its top stop from the header (§B.2 grid pages). Cards move under the mask, so a card leaving or entering on either side fades continuously with no visible
   line or step, and a card scrolled past the left edge fades exactly like the next card on the right. The hint
   card on the right is just the next card in its slot; it lives only in the margin, so a TV that crops the margin
   loses only the hint.
5. Card badges: Bale draws card overlays exactly as Silo's settings say and as the web client draws them; no Bale floors, sizes or deviations.
   - Source: the profile's `ui.card_overlays` document, else the server default (`defaults.card_overlays` from the
     overlay-config endpoint); `ui.card_overlays_enabled` turns badges off (the watch-status corner stays). Rules:
     silo-server `docs/architecture/card-overlays.md` and schema `contracts/settings/v1/schemas/card-overlays.json`;
     look: the web renderer (`web/src/lib/overlays/presets.ts`, `style.ts`, `components/overlays/overlayScale.ts`).
     Bale only reads the document, never writes it.
   - All of it: preset, `style` overrides (size, shape, colours, border width, weight, uppercase, shadow), padding
     rules, per-badge `items` (enabled, position, order, accent, icon, uploaded images), combined-badge hiding,
     positions and per-corner limits, the watch-status corner.
   - Scale: every length is authored at the 185-unit reference poster and scales by card width ÷ 185 (on Bale's
     92.5 epx poster ×0.5: Pill text 10 → 5 epx, stack gap 4 → 2 epx, edge inset 8 → 4 epx, border 1 → 0.5 epx =
     1 px at 1080p). Wide cards use the reference size (web "fixed" mode), i.e. the same badge size as a reference
     poster; on Bale that is the poster's ×0.5.
   - Text box: line height = font size (web `leading-none`), caps centred: the capitals' middle sits on the badge's
     centre line, from the font's own metrics (ascent, descent, cap height), never a hand-tuned margin; tracking as
     the preset says.
   - Reference measured on the web client 12-03 (server default; the test profile has no own style): preset
     Classic. At a 183 px poster: Plus Jakarta Sans 600, 9.89 px, uppercase, tracking 0.025 em, line height = font
     size, padding 1.98 × 7.91 px, badge height 14.84 px, stack gap 3.95 px, inset 7.9 px, border 0.5 px white 15 %
     (one device pixel at DPR 2), fully round, fill black 60 %, white text, no shadow. On Bale's 92.5 epx poster
     that is 5 epx text, 1 × 4 epx padding, 8 epx tall (the hairline does not scale), 2 epx gap, 4 epx inset, a 1 px hairline at 1080p.
     Font: card badges use the web's badge font, Plus Jakarta Sans (OFL, bundled), not Inter; only
     badge text on artwork, so menus and every other text style keep Inter and no layout token changes.
6. Rounding: every derived value is snapped down to the step, positions included (centring included: a centred block's top is snapped, so nothing lands between whole pixels). On rows, centre the leftover space on the platform
   grid. If one step remains after the split, it goes on the trailing side (Roku positions stay multiples of 3).
7. **Rows and grids own their geometry (any platform).** A card's position is computed (index × pitch on the slot
   grid, rule 2), never measured from or estimated by a list control. A row keeps a fixed pool of card views (the
   visible slots plus the ones the edge fade shows, rule 4) and reuses them as it scrolls; the item to focus is
   always built before focus moves to it; the row's scroll position is set and animated by the app, so nothing
   moves without input (behavior-spec FR-6 / FR-7). The row's full extent is count × pitch, known exactly, never
   estimated. How a platform builds this is its own choice (§2.5): the rule is only that no layout number is read
   back from the toolkit. Keep the rail's model (positions, extent, offsets, visible indexes, focus moves, the
   focus-memory store) separate from the views that draw it, so it can be written once and tested without a UI.

### 2.4 What each surface decides

Card kinds and their minimum widths, which rows a page shows, the info box contents, the focus model (ring and
D-pad here; touch on phones) and the overlay types. Part B is Bale's TV answer.

### 2.5 Porting notes (any platform)

The spec is written in canvas units so a port reproduces it from its own numbers. A port supplies only:

1. **Canvas** and how it is scaled to real pixels (sets the rounding step: the smallest value every scale turns into
   whole pixels).
2. **Safe insets** from its platform's own guidance. Text and controls use the text-safe inset; art and peeking cards
   may cross it.
3. Nothing else: gaps, card counts, aspect and breathing room come from this spec, so sizes and scrolling follow.

| Platform | Canvas | Scaled to | Rounding step | Side / top inset (platform guidance) |
|---|---|---|---|---|
| Xbox (Bale) | 960 × 540 epx | ×2 at 1080p, ×4 at 4K | 0.5 epx | 48 / 27 epx, 5 % (Microsoft TV-safe area) |
| tvOS | 1920 × 1080 pt | ×1, ×2 on Apple TV 4K | 1 pt | 80 / 60 pt (Apple HIG Layout) |
| Android TV | 960 × 540 dp | about ×2 | 0.5 dp | 48 / 27 dp, 5 % overscan (Android TV design: Layouts) |
| Roku | 1920 × 1080 px (`ui_resolutions=fhd`) | ×1 at FHD; ×2/3 on HD devices (SceneGraph autoscaling) | 3 px (Roku: "positioning items on 3-pixel boundaries, and specifying width, height, and spacing values that are divisible by three") | action-safe 96 / 54 px (90 %, 1728 × 972), title-safe 192 / 108 px (80 %, 1536 × 864) |

Notes:
- Rows and grids (§2.3 rule 7): Xbox replaces the stock ListView/GridView in rows with Bale's own slot panel
  (how Bale builds it: docs/rust-port.md, "Rail model")
  (stock lists estimate their extent from realized items and move the scroll offset when the estimate changes; they
  also scroll on focus by themselves). tvOS (UICollectionView with a fixed layout) and Android TV (a lazy row with
  fixed item sizes) can meet the rule with their stock lists as long as positions come from the slot grid.
- Roku is the only platform that separates a text-safe zone (80 %, 10 % per side) from an action-safe zone (90 %,
  5 % per side, the same as Xbox and Android TV). The rule's "safe inset" for critical text on Roku would be the
  title-safe 192 px, unless the Roku maintainers decide the action-safe zone is enough on modern TVs.
- The official Roku app copies tvOS's point values directly (`silo-roku components/theme/tokens.bs`: 80 px content
  inset, 40 px gap, 176 × 264 posters), so its content starts 16 px nearer the edge than Roku's own action-safe line (80 vs 96 px) and well outside the
  title-safe line (192 px).
- Units convert by the canvas ratio only: epx = dp = tvOS pt ÷ 2 = Roku FHD px ÷ 2.
- Sources (checked 2026-12-01): Apple HIG Layout (developer.apple.com/design/human-interface-guidelines/layout);
  Android TV design, Layouts (developer.android.com/design/ui/tv/guides/styles/layouts); Roku "Streaming Store
  graphics" › Safe zones (developer.roku.com/dev/docs/graphics) and "Specifying display resolution" › Autoscaling
  guidelines (developer.roku.com/dev/docs/specifying-display-resolution).
- To check: Microsoft's GDK "screen areas" page (devdocs.xbox.com) gives a different 1080p title-safe area (1720 × 1000,
  i.e. 50 / 20 epx) from the UWP 48 / 27 epx that Bale uses; confirm which applies to UWP apps.
- Conformance test every port can run: for each rail, n resting cards plus focus growth inside the safe insets;
  start and end of a scrolled row on the same slot grid.

# Part B: TV surface (Bale)

## B.1 Hero and rows

1. Info box hangs from the first-row line (§2.3 rule 3): L gap, buttons (Detail only; the band stays empty on landings), M, details line,
   S, synopsis (2 lines, half the content width), S, metadata, M, logo slot. Logo slot = space down from the top
   bar's bottom + M, max 40u, identical on every page, so the hero never moves. Every band keeps its place when
   its text is empty or short (no synopsis: the details line stays on its own line, nothing moves up).
2. One line of text under every card (cast: name + role). Detail's action row (owner 12-06): Play/Resume always
   carries its label (and its time left); every other action (Restart, Trailer, Watchlist, "…") is labelled only
   while focused, see "Action row" below. Overflow (audio, subtitles, quality, mark watched) in "…", opened as a panel
   on the right content edge, bottom level with the buttons.
3. Backdrop (tied to the grid): with C = content width and CL = content left (§2.3 rule 1; not the L gap), it spans from x = CL + snap(C/4) (where the horizontal scrim stops
   being opaque, so no hidden pixels are decoded) to the right screen edge, and from the top edge to the first-row
   line + 4M (Xbox: x 267–960, 693 epx wide). Scrims: horizontal scrim opaque to CL + C/4, 60 % at CL + C/2,
   clear at CL + 3C/4 (each snapped); vertical scrim clear to the details line, 85 % at the first-row line, opaque 4M below it.
   Person pages use no backdrop.

Xbox numbers: first-row line 314.5; logo 72.5–138.5, metadata 154.5, synopsis 178.5–210.5, details 218.5,
buttons 250.5–290.5. Home's button band stays empty, so the hero is identical on Home and Detail. Posters 8 across
(92.5×138.5). Badges: as the server's card-overlays settings say, drawn like the web client (§2.3 rule 5).

Buttons and pills with an icon: the icon box is the body text size (6u, 12 epx). The icon box's centre and the label's
optical centre sit on the button's centre line. Labels stay in mixed case; the optical centre is halfway
between the middle of the capitals and the middle of the lowercase, (cap height + x-height) / 4 above the baseline,
with both heights read from the font (§2.2 Font), never a hand-tuned margin.

Resume progress: the Resume/Play button keeps the standard 20u height
like every other button. Its watched share is shown as a tint inside the button: from the left edge to
(watched fraction × button width), the white button fill becomes the progress tint (#C9CCD2), clipped by the
button's own rounded outline; the label, icon and text colours do not change. The row stays 20u tall and the gap
below it stays L. No progress: plain white button.

Action row (owner 12-06; renders: a movie and a series page in English and Ukrainian, focus on Play, Trailer and
Watchlist; option C of three). The row starts on the content edge with Play/Resume: a white button of button height
with its icon, its label (upstream `detail_playEpisodeCode` / `detail_resumeEpisodeCode` wording) and, when resuming,
the time left in secondary ink, the progress tint above; always fully labelled. Every other action is a circle of
button height (the rest fill, its icon centred) and expands into a labelled pill only while it has focus: icon at the
circle's own inset, S gap, the label (`detail_startOver`, `catalog_extra_trailer`, `detail_watchlist`), the Play
button's side padding, growing away from Play (mirrored in RTL); the buttons after it slide along, Play never moves.
"…" stays a circle (it has no label). At most one secondary action is expanded, so the row's width is Play plus one
label in any language. Worst case measured 12-06 over all 44 upstream languages (browser font fallback, "Resume
S12:E24", "154 min left", each secondary label in turn): Bulgarian with Start Over focused, 640 of the 852 epx content
width (ends at about three-quarters of the screen); English with Start Over is about 485. Watchlist shows its state
by its icon (`plus` / `check`), not by a label. Accessible name of every button = its label, also when collapsed.

Row headings on Detail show a count after the title when the row holds more items than its visible slots and its
full list is already loaded (cast, trailers): body size, tertiary colour, one S gap. More Like This asks for twelve
titles and carries no total, so it shows no count. A count never costs an extra request.

Details line, every page with the info box: "<credit> · <audio language> <channels> · Subtitles off|<language>
· HD|4K", parts the page doesn't know are left out (a landing may not know the default audio or subtitle track); never
codec names (EAC3, AC3, AAC…), which stay in the selectors and badges. Focus on landings: the info box (synopsis
included) is not focusable; only Detail's synopsis opens the reader.

## B.2 Pages

Generator: `docs/ui/ui-layout-pages.py` (imports the tokens).

1. **Page header and top bar.** Every page that shows the top bar shows the landing's bar (§B.1 geometry), so the
   bar never moves between pages. Page header = title (12u on a 14u line) one L gap under the top bar, with the
   page's controls (sort/filter pills, search filters) right-aligned on the same line. Grid pages place the line as
   in item 2.
2. **Grid pages** (Explore all, Watchlist, Favorites, History, Collection). Grids use the rail's card size
   (8×92.5 posters, badges on). The header's title line ends on the landing's logo-slot bottom (Xbox 138.5),
   controls centred on that line. The first row's art starts one L gap below it (Xbox 162.5); the second row's art
   top sits on the landing row's art top (first-row line + heading line + M; Xbox 350.5), so the focused row keeps
   its height between a landing and its grid. The row gap derives from those two lines (Xbox 25.5 = 350.5 − 162.5 −
   (art + S + caption line)); rows scroll by whole pitches and rest on the same two lines; two full rows fill the
   safe area and the next row starts in the bottom margin under the grid's edge fade. Nothing scrolls behind the
   header or the bar: the grid's one fixed mask (§2.3 rule 4) takes its top stop from the header, clear at the
   header line's bottom (Xbox 138.5) and opaque at row 1's art top (162.5), linear across that L gap.
3. **A–Z column.** Nothing at rest, so grids keep the rail size; the header carries a "Jump to letter" control, and
   Right from a row's last card opens the same column (behavior-spec PM-Grid-3). The column (All, #, A–Z) fades in
   at the right edge over the grid, as on the other clients. Column 20u wide, right edge on the content edge
   (Xbox 866–906), entries centred in it, kept in order and stacked without gaps; the column is centred vertically
   in the grid band (row 1's art top to the bottom safe line, Xbox 162.5–513), so it shifts a little as the
   magnification moves. Sizes by distance from the highlighted entry:

   | Distance | Text | Line | Look |
   |---|---|---|---|
   | highlight | 12u, weight 700 | 14u | chip 20u wide, focused fill (white, #111 text), corner 7u |
   | ±1 | 8u | 10u | text primary |
   | ±2 | 6u | 8u | text secondary |
   | others | 5u | 5u | text quaternary |

   The chosen entry (behavior-spec PM-Grid-3), when not highlighted, is accent text (§2.2 Accent), weight 700.
   All is drawn as the grid glyph, not the word (owner 12-04: a three-letter word in a one-letter chip never lines
   up): the four-square mark of the library menu's Browse row (24-unit box, squares 3–11 and 13–21 on each axis),
   in a square box of 0.72 × the entry's text size, centred in the entry's line and the column; same size steps and
   colours as the letters (ink in the chip, accent when it is the chosen entry). Its accessible name stays "All".
   Behind the column a black scrim, 0 % at the second-last grid column's left edge to 85 % at the A–Z column's left
   edge, 85 % to the screen's right edge, full height. The top bar and the page header are drawn above the scrim;
   while the column is open, "Jump to letter" shows active (B.4 Pills). Motion: the column and
   scrim fade in and out over 150 ms; sizes ease over 100 ms as the highlight moves; nothing slides. No large preview
   letter beside the column.
4. **Empty states.** The message (heading, and its one-line hint in caption colour) is centred on the screen
   (W/2, H/2), not in the area under the header; the header stays as on the full page. An empty state's one action
   (e.g. Clear filters) sits one M under the centred text block, which stays centred on the screen.
5. **Search.** Field (half width) and type filters on one line (the result count as caption text after the field
   when it fits), results grid with the grid pages' rows. The People rail, when there is one, sits between the
   header and the results and scrolls away with them (it fades out at the header stop like any grid content), after
   which result rows rest on the grid pages' two lines.
6. **Calendar** (day view, owner 12-05; renders: e-busy, e-few with the safe lines, the picker open, and the
   worst cases Bulgarian, Czech, Arabic, Latvian, Japanese). Focus and data: behavior-spec PM-Cal.
   **Provisional** (owner 12-05): the page layout is still being explored against the
   first-party apps (web, tvOS, Android TV and Roku all show one Monday–Sunday week per page), so this page is a
   placeholder to build on and may change. Check upstream before building it, and again before release.
   - **Header**, two lines, no page title, caption or day heading (the bar's Calendar tab names the page, the strip
     the day, the month button the month). Line 1, one M under the top bar: the month button on the content's left
     edge, the filter menu on its right edge. Line 2, one S under it: the day strip, centred on the screen (Xbox:
     line 1 at 71, strip at 107).
   - **Day strip:** 7 day pills with an S gap, the selected day always in the middle slot; the strip slides one day
     per move, with no arrows. Each pill is two lines: the weekday
     (CLDR stand-alone short, `cccccc`: "Mo", "خميس"; caption size, 75 % of the label's opacity) over the day number (CLDR day number, weight 600). Pill height = tab height + S (Xbox
     36), width = the widest weekday or number across the 39 languages + 2 × 6u (Xbox 52: Arabic "خميس" 28, CJK
     "27日" 27.5). The selected day has the selected pill and the focus ring when focus is on the strip; the two
     outer pills on each side fade (outermost 35 %, next 70 %) to show the strip goes on. A day with releases (under
     the current filter) has its number in accent text, in every pill state (named exception, §2.2); no dot.
     Today has a white bar under its number in every state (6u wide, 0.75u thick, round ends, its bottom 1.5u above
     the pill's bottom): with no day heading, it is the only today mark. Strip width on Xbox 7 × 52 + 6 × 8 = 412.
   - **Month button:** a pill (B.4 Pills) with the Lucide `calendar-days` icon and the selected day's month and
     year, always (owner 12-05), in CLDR `yMMM` ("Dec 2026", Japanese "2026年12月", Vietnamese "thg 12 2026";
     Bulgarian's own format is numeric, "12.2026 г.", and is kept). Worst case Czech "červenec 2027" 81.5 epx
     (button ≈ 135), far inside the 418 the button may take on its own line. Select opens the picker (below).
   - **Filter:** one menu pill, label + ▾ (the triangle optically centred, §1 principle 1), opening a menu
     (B.3 item 3) with Following, Trending, All (upstream strings `calendar_filter_*`). Worst case Bulgarian Trending
     "Набиращи популярност" 133.5 epx (pill ≈ 185). On its own line, the button and the menu may each take up to
     half the content width less M (Xbox 418). The menu opens below its pill (owner-approved 12-05, like the
     picker): right-aligned on the content's right edge, top one S under the pill (the strip line, Xbox 107); B.3
     item 3's bottom-level-with-the-button placement leaves no room for three rows under the top bar here.
   - **Day grid** (owner 12-05, render g-grid): only the selected day's releases, as a grid of the standard wide
     card (slots `wide`: 4 per row, 201×113 on Xbox, as Home's wide rows); title + caption ("S03E05 · 9:00 PM", episode code as everywhere, `EpisodeCode.Format`; a movie's
     caption is its release kind). Card art (owner 12-05), first that exists: (1) an episode's own still; (2) the
     series' (a movie's own) wide art; (3) the title's logo (the series' for an episode) centred over its
     portrait poster, the poster filling the card blurred 16 px and dimmed to 40 % (render B; full-day render with
     real art approved by the owner 12-05); (4) a logo
     but no poster: the logo centred on the card's rest fill (render A); (5) the whole poster, centred at the
     card's height over its own edges (render variant D): each side is filled with the poster's outermost pixel
     column on that side stretched across, blurred 12 px and dimmed to 55 %, so a black poster sits on black and
     a bright one on its own edge colours; never cropped; (6) nothing: the empty card. The logo box (3, 4) is
     70 % of the card's width and 60 % of its height, centred, the logo fitted inside it (never cropped or
     stretched) with a soft shadow (black 50 %, 1.5u blur). Logos follow the profile's Silo setting
     `ui.title_art` ("Show title art", default on): off skips 3 and 4.
     Calendar events carry only the poster, so the still and
     the wide art are fetched per title and cached. Spoilers: when the profile's Silo setting
     `catalog.hide_unwatched_episode_images` is on and the episode is unwatched (not played, not started; unknown
     counts as unwatched), the still is skipped, not blurred, and the card shows the series' wide art (deviation,
     behavior-spec §13). The time follows the official apps (silo-android `CalendarTimeFormatter.kt`):
     `air_at` converted to the viewer's zone when the server sends it; otherwise `air_time` shown as the wall-clock
     time it is, unconverted (it can't be converted safely); "00:00" or none = no time shown. Format: CLDR `jmm`
     for the viewer's language (9:00 PM, 21:00). Measured on the owner's server (Oct–Nov 2026, 610 titles): 14 had
     no time, 479 had only a wall-clock time. In the server's order:
     by air time, titles without a time last (a "00:00" wall clock counts as no time here too: the server sorts it as
     midnight, Bale moves it to the untimed entries by title, owner 12-05, behavior-spec §13), so the grid reads in time order without headings. Top-anchored one L
     gap under the strip, like the grid pages (Xbox: first row at 167, the second ends at 489); the third row's top
     shows in the bottom margin, and the grid scrolls by rows (grid pages' rules). A quiet day is a short grid; the
     rest of the page stays empty. The Calendar's own card size (`calendar_wide`, 72u) is no longer used.
   - **Empty day** (any day without releases under the current filter; owner 12-05, option B): an empty state
     centred on the screen in the grid's area, the Lucide `calendar-x` icon at 12u (stroke 1.5, white 50 %) over one
     caption-size line in secondary text, an S apart. It takes no focus and offers no filter buttons. Wording, the
     same for every filter (owner 12-05): the web client's upstream string `web.calendar.nothingScheduledFor`
     ("Nothing scheduled for **{date}**.", the date in primary text, weight 600), translated in all its languages;
     {date} = CLDR `MMMMEEEEd` (or `MMMMEd` with the weekday widened to `EEEE`), e.g. "Saturday, December 5".
   - **Picker** (opens from the month button): a menu panel (panel surface, corner 8u, 40 % menu scrim, the
     floating-surface shadow), its left edge on the content's left edge, its top one S under the month button
     (over the strip). Width = 7 cells + 6 gaps + 2 S of padding (Xbox 292); height follows its content (it's a popup, owner
     12-05).
     - Title: a pill with the pill fill at rest and a white label (it is pressable), centred: CLDR `yMMMM` on the
       days level ("December 2026"; worst case Latvian "2026. gada septembris" 127 epx), the year on the months level,
       the decade range ("2020 – 2029") on the years level.
     - Days level: a weekday row (CLDR stand-alone short `cccccc`, caption size, secondary text), Monday first (ISO, as
       the official apps' weeks), then only the weeks the month needs (4–6 rows). Cells 36 × 28 epx (Xbox; 18u ×
       tab height), 2u gaps, plain numbers (no 日/일 suffix). Days outside the month dimmed to 35 %; release days of
       the shown month only in accent text. Today has the selected pill; focus is the ring. No mark for the
       selected day (one mark per meaning, owner 12-05).
     - Months level: 3 × 4 grid, CLDR `LLL` (worst case Vietnamese "Tháng 10" 51 epx). Years level: 3 × 4 grid, the
       decade with its two neighbouring years dimmed. On these two levels the month or year you came from has a faint
       band (white 7 %); no current-month or current-year mark.
     - Today: a full-width pill under the grid, pill fill with a white label (upstream `calendar_today`), one S
       under the last row.
   - **RTL** (ar, iw): the header lines, strip and picker mirror (the slide direction follows reading order); no size
     changes. Part of the app-wide RTL pass (§B.7 open), not a Calendar-only change.
7. **Person.** Plain background (no title backdrop, the page is about the person); the info box with the round
   photo in the logo slot and the name beside it, birth details, 2-line bio (opens in full), details line ("Actor ·
   N titles in your library"); first row "In Your Library" with type filter pills on the heading line (All N first,
   then Movies / Series / Music / Audiobooks only when nonzero, as Bale already loads them). Silo returns library
   titles only, so no not-in-library cards. The bio opens in full like Detail's synopsis (PM-Movie-2): Up from the
   first row focuses it, Select opens the reader (name, birth line, full bio, Close). States (12-07, no render):
   no photo = the round slot keeps its size, surface fill, up to two initials centred in the dialog-title text,
   secondary colour; no bio = its two lines stay empty with no focus stop, so every Person page lines up (owner 12-07); loading and error/Retry as the grid pages.
   Counts only where Bale already has the number.
8. **Settings.** Categories in the first quarter, rows (label, value, ›) in the rest, a help line under the rows.
   Appearance → **Accent colour** (owner 12-05, §2.2 Override; per profile, stored locally). The chooser matches the
   server's admin accent chooser (owner 12-07; silo-server `web/src/pages/admin-settings/AppearanceSettings.tsx`,
   43beecd9a): a panel of round swatches, no list and no colour names. In its order: "Server" (default; a neutral
   swatch with the reset icon, the server's "Theme default"), the eight `ACCENT_PRESETS` #4F46E5, #0EA5E9, #10B981,
   #F59E0B, #EF4444, #EC4899, #8B5CF6, #64748B, then "Custom" (a hue-wheel swatch; the server's Custom chip). Exactly
   one swatch is selected, marked with a check (the server's rule: Server when nothing is stored, the matching
   preset, else Custom); focus is the focus line around the swatch. One line under the swatches names the focused
   one: "Server · your server's colour", the preset's hex (the server's accessible name "Use accent #hex", so
   presets need no translated names), or "Custom". Bale's own default #2BB3E8 is what "Server" shows when the
   server has none, not a swatch. Custom: the server uses the browser's colour dialog; Bale has none, so it opens a
   colour picker of its own (owner 12-05), not a hex entry (layout needs a render before it is built); the
   contrast derivation applies to it like any accent.

## B.3 Overlays

Generator: `docs/ui/ui-layout-overlays.py`.

1. While an overlay is open, the page behind shows no focus ring.
2. **Dialogs** (reader, confirmations): 62% scrim, card half the content width, centred on the safe area, padding L,
   corner 8u, title 10u on a 12u line, body text left-aligned for long text; buttons split the inner width (a single
   button is half of it, centred) (Xbox: inner width 426 − 2L = 378, so one button is 189 epx; two are (378 − M) / 2 = 181), the safe choice focused first, destructive text red. Reader = title, facts line,
   tagline (italic, when Silo has one, as Android TV shows it), full synopsis, Close. The synopsis gets the height left
   in the safe area after both L pads, the title, facts line, tagline and the action row with its L gap; longer text
   scrolls (12-07; replaces the v1 fixed text cap). Dialog title and message use the inner width.
3. **Menus and pickers** ("…",
   audio, subtitles, quality): a panel 128u wide, right-anchored on the content edge, as tall as its rows, bottom level with the button
   that opened it; capped so it never rises past the safe top from there (long lists must not take the screen), showing whole rows plus a faded half row as the more-above/below hint; the header shows the count;
   focus scrolls the list row by row, rows 24u in two lines, the choice on top (body) and its details below (caption, tertiary colour, never cut off unless longer than the row) or one line 20u when a row has no details, with › or ✓ on the right; a focused row's corner radius is half its height, like every pill, drill-in with a "‹ Title" header, 40% scrim.
4. **Card menu** (Menu on a card): the same panel, anchored to the focused card instead of a button: its left
   edge one M gap right of the card (or its right edge one M gap left of the card when that side has no room inside
   the content edges), its top level with the card's top, moved up only as far as needed to end on the safe bottom,
   and capped like any menu. Reader facts use the hero's metadata formatter; parts the card lacks (e.g. season
   count) come from the item detail when the reader loaded it.

## B.4 Components

Shared components: a fix in one place fixes every screen (§1 rule 5). Code: MediaCard (`Themes/MediaCards.xaml`),
MediaRail (`Controls/MediaRail.xaml`), MediaGrid (`Services/MediaGrid*.cs`), SkylineModalDialog,
SettingsPickerSheet, SettingsValueRow, DetailActionPopover, EmptyStateView; player chrome in
`docs/player-controls.md`.

- **Wide card art** (owner 12-06; renders: Continue Watching before/after, a series' episode rail with three
  still-less episodes, today vs the series' wide art vs its logo over that art). Every wide card that shows a title
  (Home's and the libraries' progress rows such as Continue Watching and Next Up; History and the See all grids
  stay poster grids) picks its art in the Calendar card's order (B.2 item 6, steps 1–6, the same logo box, blur, dim and
  `ui.title_art` rule) instead of cropping the portrait poster. The episode rail on Detail: (1) the episode's still;
  (2) the series' logo centred over the series' wide art, filling the card blurred 16 px and dimmed to 40 %; (3) the
  logo over the series' blurred poster (Calendar step 3); (4) the logo on the card's rest fill; (5) the empty card.
  A still hidden by the profile's spoiler setting counts as no still. With `ui.title_art` off the rail skips 2–4.
  Trailer and extras rows keep their own stills.
- **Card loading state:** before its image arrives a card is its final shape and size, from the row's card
  shape (wide rows wide, poster rows poster), at its corner radius, filled flat with the panel surface (#1C1E23);
  rows keep their final height from the first frame, and nothing changes size or position when the image arrives.
  Never a placeholder of another shape, never a row built as posters and re-laid as wide cards.
- **Caption scroll** (as tvOS): a caption cut off with "…" stays cut off on every card except the focused
  one, whose title scrolls left inside the caption box: starts 1 s after focus settles, 30 epx/s, rests 1 s at the
  end, then starts again from the beginning after a 16 epx gap (one copy follows the other), and returns to "…" the
  moment focus leaves. The caption box keeps its size; both ends fade over 4 epx while it scrolls. A title that fits
  never moves.
- **Pills** (approved 12-04, to be checked on the console; render: Favorites, Calendar day pills, grid header with
  and without the A–Z column). Every pill outside the top bar: filter and type pills, Calendar day pills, sort/filter
  and Jump-to-letter pills, season tabs, Person filters, the Calendar's month button and filter. Pill = tab height
  (Calendar day pills: two lines, tab height + S, B.2 item 6), half-height corners, regular-weight label.
  - At rest: white 10 % pill, label white 60 %.
  - Selected (the chosen filter, day or season) or active (Jump to letter while the A–Z column is open): white 20 %
    pill, white label.
  - Focused: the cursor, a white outline the focus line wide drawn inside the pill, and a white label; a selected
    or active pill with focus keeps its 20 % pill.
  - No fill, no bold, no accent: selection is the firmer pill and the brighter label, focus the outline (the same
    language as the top bar and the card focus ring). Marks inside a pill keep their own colour in every state.
    One named exception (owner 12-05): a Calendar release day's number is accent text in every state (§2.2).
  - **Season tabs** (owner 12-06; renders: a series with Specials and 15 seasons and one with 3, in English and
    Ukrainian, focus on a started, a finished and a new season, over five backdrops). Pills as above, starting on
    the content edge in one row; nothing else shares the row.
    - Overflow: when the pills are wider than the content, the row scrolls under the row edge fade (§2.3 rule 4)
      only as far as keeps the focused pill, at its expanded width, whole inside the content edges; the pills before
      it fade out on the left and the next one shows in the right margin. Left/Right stop at the first and last
      season (behavior-spec PM-Series-7).
      The scroll animates like a rail's (behavior-spec TM-2: 250 ms, ease-out cubic, from the offset on screen; owner
      12-07: it moved without animation); with system animations off it moves at once.
    - Focused, the tab expands like a top-bar tab: "<season> · <count>", the count in tertiary ink after a middle
      dot. Count: "N left" (Bale string `detail_episodesLeft`, a plural) for a started season (at least one episode
      watched, not all), else "N episodes" (upstream `detail_episodeCount`) for a new or finished one. N comes from
      the season list (`episode_count`, `user_data.unplayed_count`, `watched_count`, `played`), which counts only
      available episodes (silo-server 835131fe1, `ListSeasons`, `episodeWatchCountsSQL`); never an extra request,
      shown the moment focus lands (not after the season dwell). At rest a tab shows only its name.
      Expand and collapse animate like the top bar's and the Detail action row's (behavior-spec TB-8: TM-1, 120 ms;
      owner 12-07: they snapped): the width grows or shrinks with the count clipped at the moving edge, the tabs after
      it slide with it, and the row's scroll (Overflow) aims at the expanded width from the start. With system
      animations off they change at once.
    - Progress shade: a started season's pill shows its unwatched share darker: from (watched_count / episode_count)
      × pill width to its right end, black 45 % over the pill's own fill, clipped by its outline. New and finished
      seasons look alike (no fill, no mark: the owner rejected a check mark and a full-width fill, 12-06). The shade
      reads clearly on the selected pill and faintly at rest, by design.
    - Accessible name: the full expanded text ("Season 11, 4 episodes left"), also at rest.
- **Top bar** (icon bar, approved 12-05; renders: the Calendar at rest, focus on another tab, on the current tab and
  on Search, Home over bright art, Russian with all eight tabs; replaces the 12-04 text-pill bar). The wordmark on
  the content's left edge, the profile button on its right edge, and between them one group of tabs centred on the
  screen, so its outer edges stay symmetric. Order: Search, Home, the library-type tabs, For You, Calendar (B.7).
  - Each tab is a circle of tab height (Xbox 28) of #2A2C31 holding its Lucide icon (B.4 Icons) at 8u (16 epx),
    centred; S gap between tabs. Only the focused tab expands into a labelled pill: icon 3u from its left edge (the
    circle's own inset), 3u gap, the label (upstream `topBar_*` strings, regular weight), 6u right padding. The group
    re-centres as it grows; nothing else changes size or position. Labels never show at rest, so no language can
    overflow the bar (the widest expanded tab, Russian, was measured in the 12-05 render).
  - Two looks, one per bar state (when each applies and the fade between them: behavior-spec TB-7, TM-13). At rest:
    pills 35 %, the current page's 45 %; the current page's icon white, the others white 35 %. Focused: pills 70 %,
    the current page's 90 %; all icons and the label white. The focused tab has the cursor: a white outline 1u drawn
    inside its pill.
  - Current page: its firmer pill plus an **accent bar** (accent mark, §2.2; owner 12-05), 0.75u (1.5 epx) thick with
    round ends. Not focused: under the icon, as wide as the icon's ink (the glyph's 4–20 span of its 24 grid; Xbox
    10.7 epx), centred between the ink's bottom (22/24 of the glyph, Lucide) and the pill's bottom. Focused: it moves
    under the label, as wide as the label, centred between the label's baseline and the pill's bottom. Shown in
    both bar states; the bar is the only colour in the top bar.
  - The wordmark is white with a soft shadow (black 35 %, 1.5u blur); owner 12-04 chose it over #EDEDED, a
    strong shadow and a pill behind it.
  - Accessible name of each tab = its label, also when collapsed.
  - Readability: with focus in the bar every icon sits on a 70 % pill and stays readable over white artwork. At
    rest the other tabs are deliberately quiet and may nearly vanish over bright art; the current page reads by its
    white icon and its accent bar.
- **Back bar** (owner 12-05; renders: a collection grid at rest and with Back focused, a Detail page with the
  wordmark): the top bar of every pushed page (behavior-spec TB-1, TB-9). The top bar's wordmark in its place, no tab
  group, and in the profile button's place a Back button built exactly like a top-bar tab (circle of tab height,
  Lucide `undo-2` at 8u with stroke 2, the tab's pill alphas and icon inks, cursor outline). Focused, it expands into
  a labelled pill ("Back", upstream `common_back`) growing toward the screen's centre, its outer edge fixed on the
  content edge; no accent bar (it is not a page). Mirrored in RTL: on the left edge, the glyph flipped, the wordmark
  on the right. Nothing else on the page moves: content starts where it does under the top bar.
  Scrolling content under the back bar (Detail's info box and rows, Person's header and grid) fades out between
  the bar's bottom and the info box's logo top, so at rest nothing is faded; the backdrop stays still and unmasked
  (owner 12-07).
- **Icons** (owner 12-05): Lucide (`lucide-static`, ISC licence; note it in THIRD_PARTY_NOTICES when built),
  replacing Segoe MDL2 glyphs app-wide as pages move. Drawn from their SVG paths (XAML `Path`, 24-unit grid scaled),
  stroke 2 at the 24 grid by default, round caps and joins; large icons (empty states) may use 1.5. Fill only for a
  simple "on" state (filled play, filled heart). Icons come in at 8u in the top bar and the label's size elsewhere.
  Mapping of today's glyphs (check each in a render when its page moves):

| Today (MDL2) | Where | Lucide |
|---|---|---|
| E721 Search | Search field, Skyline | `search` |
| E8B2 Movies | library tabs, Detail | `film` |
| E7F4 TV | Series library, trailer popover | `tv` |
| EC4F Music note | Music library | `music` |
| E736 Reading mode | Audiobooks library | `book-headphones` |
| E8C8 (mixed library) | mixed library | `layers` |
| E787 Calendar | Calendar | `calendar` (tab), `calendar-days` (month button) |
| E76B / E76C chevrons | Calendar week arrows (dropped with the sliding strip) | `chevron-left` / `chevron-right` where still needed |
| F5B0 Play solid | Detail play | `play`, filled |
| E892 | Detail restart | `rotate-ccw` |
| E714 Video | trailer | `square-play` |
| E710 Add / E73E Check | Watchlist add / added, card watched badge, player option | `plus` / `check` |
| E712 More | Detail "…" | `ellipsis` |
| E946 Info | action popover | `info` |
| E77B Contact | Search and Detail person placeholder | `user` |
| (none) | back bar's Back button (B.4 Back bar) | `undo-2` |

- **Top-bar menu** (tvOS dropdowns): no scrim, 120 ms fade and scale both ways,
  mono spaced uppercase header, leading icons; library menus show the library column and the section flyout at once
  (flyout follows after 150 ms rest, Right enters it); For You order Watchlist, Favorites, Recommendations; Up at
  the first row and Back return to the tab; Down past the last row goes to the page content. The section column's
  first row aligns with the focused library row, as on tvOS.

## B.5 State and memory

What persists (per profile, per session, in memory), what rebuilds after playback, and the Home rebuild on return
(deviation).

**Decoded artwork in menus** (playback memory first, menu memory less critical; §1 rule 6):
1. Menus may keep decoded card art in RAM for pages the viewer can go Back to (Home first, then library grids and
   Detail rails), at display size, least recently shown dropped first.
2. The cap scales with the device: 5 % of the app's memory limit read at runtime (`MemoryManager.AppMemoryUsageLimit`;
   Series X measured 3328 MiB → 166 MiB), and an insert never takes the app's usage above the limit − 1 GiB. When the
   system reports memory pressure (usage level High, or the limit drops) the cache halves; at Overlimit it empties.
   A software copy and a GPU copy both count. No fixed MiB number in code.
3. Playback entry empties it before the player starts (the encoded bytes stay in the 512 MiB disk cache); nothing is
   added while a playback session is open.
4. Leaving playback: the page shown next is rebuilt from the row data already in memory (no network refetch), and the
   cards its focus memory says were on screen (behavior-spec RT-1) are decoded from disk before the page appears, then the rest
   of the viewport, then the cache refills as pages are shown.
5. Full: the least recently *shown* image is dropped first (a card counts as shown again every time it is on screen),
   never an image on screen now.
6. Load order, highest first: (1) the focused card, then the rest of its row's visible cards; (2) the
   other visible rows' cards, top to bottom; (3) each visible row's faded edge cards and one slot ahead; (4) prefetch:
   the first viewport of the row below, then two more slots ahead in the focused row, then the row above. Nothing
   deeper; the rest loads as it comes into view. Disk cache first, network only for art never fetched.
7. Prefetch follows focus: it is planned again from each settled focus position (150 ms with no move, the hero's
   debounce), skips art already in RAM, cancels queued loads for an old position (a decode already running finishes
   into the cache), only fills spare allowance (never evicts on-screen art; if everything held is on screen it
   waits) and never runs during playback. Steps 1–3 run at once, without the debounce.
8. Debug: `bale-debug.sh image-cache` shows entries, bytes, the cap and the limit it came from, plus prefetch
   queued / done / cancelled counts.

## B.6 Migration status

`LayoutTokens` (Bale.Core) computes every token and derived value above from the platform inputs, with tests that
match the generator's numbers for Xbox, tvOS and Roku. Pages move to it behind layout v2 one at a time; until a page
has moved, its code still follows the v1 rules kept in `docs/ui/archive/ui-spec-v1.md` (for reading only).

| Page | On layout v2 |
|---|---|
| Home, library landings, movie and series Detail | yes |
| Grid pages (CatalogGrid, LibraryCollections), Search, Shell top bar | yes |
| Person | yes (behind the v2 preview, 12-07) |
| Overlays (§B.3) | yes |
| Calendar | yes (provisional; always on, no preview gate) |
| Settings | not yet |

Open gap: the loading indicator has no token (Calendar uses the platform default ring; Person and the grid pages a
shared 32 epx ring with a 24 epx margin).

Once every page reads `LayoutTokens`, a build check fails on literal layout sizes in XAML.

## B.7 Information architecture (draft)

- **Top bar** (ShellPage): wordmark; the tab group Search, Home, library-type tabs, For You, Calendar (owner 12-05:
  Search first in the group); profile menu. Dropdown behaviour follows tvOS `TVTopMenuBar.swift`.
- **RTL** (ar, iw; §1 principle 8): open. Mirroring needs no size changes (checked 12-05 on the Calendar); an
  app-wide pass later.
- **Root pages**: Home, each library tab (Browse, Collections, …), Calendar, Search, Watchlist and Favorites.
- **Pushed pages**: Detail (movie, series), Person, History, Section catalog, Collection detail, Request Detail,
  Settings.
- **Overlays**: the player, dialogs, pickers, popovers, top-bar menus.

Root pages show the top bar, pushed pages the back bar (B.4; behavior-spec TB-1, owner 12-05), overlays neither.
To fill in: the full map of what opens what.

## Input, focus and motion

What happens on input (focus moves, Back, returns, overlays, loading states, the player's keys, timing) lives in
`docs/ui/behavior-spec.md`, with rule IDs that tests cite. Old section numbers of this file (§3–§9) are mapped in
`docs/ui/archive/ui-spec-v1.md`.
