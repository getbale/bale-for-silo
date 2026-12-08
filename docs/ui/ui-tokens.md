# Bale UI specification: tokens and formulas

Part of the UI specification; start at `ui-spec.md` (the index: how to change the UI, principles, status,
migration). This file holds Part A, the foundation for any surface: §2 platform inputs, tokens and formulas. Section IDs are the same as before the split (2026-12-07), so
references such as "B.2 item 7" or "§2.3 rule 4" still name the same text.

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
| Eyebrow (small all-caps label: shelf name, Sort/Filter panel "FILTER BY", library menu headers; owner 12-08) | Inter regular, caption size, uppercase, tracking 0.26 em, text quaternary; each label keeps its own size where a page says so. Only shipped fonts: Consolas, named before, is not on the console and fell back to Segoe UI | 10 |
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

**Font:** Inter (Inter Variable, bundled) for every text style, including text inside buttons and text boxes. Inter is
the app-wide default font, so a control that names no font still gets Inter and nothing falls back to a system font
(owner 12-08). Only bundled fonts are used, never a system font such as Consolas or Segoe UI. Exceptions:
- Card badges use Plus Jakarta Sans (§2.3 rule 5).
- The title text shown when a title has no logo art (Detail hero, at most 2 lines in the logo box) uses Inter Tight
  Black, as the official TV apps do (owner 12-08, after renders against Inter Black and ExtraBold).
- Numbers that change in place use Inter with tabular figures: the player's skip readout (delta and landing time)
  and the library toolbar's Filter count (owner 12-08; the official app uses a monospace font there).
- Subtitles use the font the viewer picks in Settings.
The BALE wordmark is artwork, not UI text. Mixed-case labels next to icons use the optical centre (§B.1).

**Colours** (fixed values, one table):

| Use | Value |
|---|---|
| Page background | #0C0D10 |
| Text primary / secondary / tertiary (also picker details) / quaternary | #FFFFFF / #D6D6D6 / #C8CCD2 / #8A8E96 |
| Accent | the server's accent, derived per use (below); #2BB3E8 when the server sets none |
| Destructive | #D22F3F on light, #FF6B78 on dark |
| Surfaces: dialog / panel | #1B1D22 / #1C1E23 |
| Floating-surface shadow (dialog card, menu panel; as in the approved renders) | black 50 %, offset 6u down, 20u blur (Xbox 12 / 40 epx) |
| Text on artwork shadow (owner 12-08) | black 25 %, offset 0.5u down, 1.5u blur, plus a contact shadow black 17.5 %, 0.5u blur, no offset. On every text and icon drawn straight on artwork or video with no surface of its own (hero and Detail lines, headings on the backdrop fade, top bar tabs and initial over a backdrop, player overlay text and the player start status). Not on surfaces (Settings, dialogs, menus, panels, pills, buttons). Stronger own rules stay: hero title, wordmark, card badges, subtitles |
| Rating boxes (owner 12-08) | colors.rating: each known source's fill and ink (two-stop ink for TMDB and Letterboxd), outline in its contrast colour; unknown sources `other` |
| Grid section dim (Collections shelves, owner 12-08) | rows of the sections other than the focused card's at 35 % opacity, only while focus is in the grid |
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
  day pills, because the agenda rows below carry the same information without colour. The Bale mark's bands
  and the app start sweep are accent mark (B.4 Loading, owner 12-07). Proposed, not decided (decisions.md open
  items): Settings toggles.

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
   Vertical lists (owner 12-08, render x-accounts-scrolled-deep): a list that scrolls between a fixed title and a
   fixed footer or the safe bottom (Settings panes, Accounts, Customize Home, pickers, the grid pages' Sort and Filter panels) clips at the first-row line
   less S and at the footer's top less S, and fades across 3/4 of a row pitch inside that clip, linear, only on a
   side that has rows beyond it (no fade at rest at the list's start or end). Focus scrolling keeps the focused
   row and its ring out of the fade band. All of it stays inside the safe area.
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
