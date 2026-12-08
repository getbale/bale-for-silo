# Bale UI specification: overlays and components

Part of the UI specification; start at `ui-spec.md` (the index: how to change the UI, principles, status,
migration). This file holds Part B's B.3 Overlays and B.4 Components. Section IDs are the same as before the split (2026-12-07), so
references such as "B.2 item 7" or "§2.3 rule 4" still name the same text.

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
- **Loading** (Approved 12-07, renders `ui-layout-loading.py`). Replaces the platform's
  progress ring everywhere. When a loading state shows, and for how long, stays as behavior-spec says (ST-1–ST-4
  and the player's spinner timing); this entry only sets its look.
  - **Page skeleton.** A page whose content hasn't arrived draws its final layout at once, as placeholders: the
    top bar or Back bar is real; the info box shows the logo slot, the metadata line, the synopsis lines, the
    details line and the action row as shapes; each row shows its heading and its cards in their final shapes and
    slots (the card loading state above). Text lines are body-text height with half-height corners; cards and
    buttons keep their own corners. Fill = the card rest fill. One light sweep runs across every placeholder at
    once, aligned to the screen (white 7 % at its centre, 1.6 s per pass, TM-15), so the page reads as one surface.
    Only shapes that are known get a placeholder, never one of another shape: the action row only where the page
    has controls (not on a passive landing hero); series Detail shows its episode tiles, movie Detail its cast; a
    row whose shape nothing in memory says yet (section kind, the last visit) gets no placeholders and appears in
    place. Real content replaces each placeholder in place; nothing moves. Grid pages: the page title and the first
    screen of cards. A section that arrives after its page (Person works, a Calendar day after a day change, the
    profile editor's fields) shows the same way: its real heading, its cards or fields as placeholders. No mark
    on a page or section that has a skeleton.
  - **Bale mark** for everything still loading that has no shape to show: the next page of a grid or Search
    results (zone size, centred where the next row will start), a request or Follow being sent, and sign-in (the
    QR code being fetched: zone size centred in the white QR box, bands in dark ink #111, outline #111 at 45 %; waiting for the
    phone: inline before the status text). A rounded square
    (corners 24 % of its size, outline white 35 %) with three bands inside; the bands fill left to right in turn
    (180 ms apart), stay a moment, then fade together, 1.5 s per cycle (TM-15). Bands are accent mark (§2.2).
    Sizes: zone 20u (button height), centred in the space the content will take; inline 8u, in a button's icon
    place before its label or alone in an icon button. Inside a focused (white) button the bands take the button's
    ink and the outline the ink at 45 %.
  - **Player buffering** mid-play or after a seek (owner 12-07, render x-loading-use-player, option B of two): the
    last frame stays; on the timeline's line the player start's indeterminate bar (white 20 % track, 30 % paper
    segment, 1.4 s) over a bottom shade (black 55 % at the bottom edge to clear, 30u above the bar). Nothing in the
    middle of the picture, no mark, no ring. Shown after the spinner's show delay (behavior-spec); with the player's
    controls up, the bar takes the timeline's place under them.
  - **Player start** (before the first frame; shown from the first loading frame, without the spinner's 500 ms show
    delay, so a start never opens on plain black, owner 12-07): the title's backdrop blurred and dimmed to black 45–85 % (darker at
    the bottom); in the info box's place at the bottom left the title art as the logo slot (empty while the logo loads; the title in page
    title style only when there is no logo or it fails, PL-7), one status line in secondary ink ("Resuming at {time}" or "Starting"; for an episode the series
    logo and "{episode code} · {episode title}" above it, the code as everywhere else in the app), and on the timeline's line an indeterminate bar: white 20 % track,
    a 30 % paper segment sweeping left to right (1.4 s). It fades into the first frame. No mark.
  - **App start** (signing in, reconnecting to the server, loading profiles before the first page): the BALE
    wordmark centred on the page background over a short accent sweep bar (48u × 1u, white 12 % track).
  - System animations off: the sweep stops at rest (flat fill), the mark shows its three bands full, the bars show
    a still 30 % segment.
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
