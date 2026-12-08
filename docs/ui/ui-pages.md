# Bale UI specification: hero, rows and pages

Part of the UI specification; start at `ui-spec.md` (the index: how to change the UI, principles, status,
migration). This file holds Part B's B.1 Hero and rows and B.2 Pages. Section IDs are the same as before the split (2026-12-07), so
references such as "B.2 item 7" or "§2.3 rule 4" still name the same text.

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

Ratings on the metadata line (owner 12-08, option 3; renders rating4–6 in the 12-08 session): each score sits in a
box in its source's own two colours (tokens colors.rating; height 7u, padding 2u, radius 1.5u, outline 0.5u inset in
the source's contrast colour), the score in bold badge text, no star and no source name, the box replacing the old
"★ 7.9". At most two scores: the first two the server lists for the title, in the server's order (Silo's own are IMDb
then TMDB). Sources Bale has no colours for use `other` and show the server's plain-text source name before the score
inside the box; so do two shown sources that share colours (Rotten Tomatoes critic and audience). No third-party
logos. Scores keep the server's scale (7.6, 95%). The list is always the server's: the title's `ratings` (IMDb, TMDB and the sources its administrator turned
on), never one Bale picks (owner 12-08). Every hero (Home, library landings, Detail, episodes) shows the `ratings` of the
title's detail once it has loaded; the raw IMDb/TMDB scores of a list row stand in only until then, and only on a server
that sends no `ratings` at all. Box text is bold caption size (5u), a dot separator before each box, the outline inside the
box edge (owner 12-08, seen on the console). The synopsis reader, which draws no boxes, writes them as plain text with
the source name: "IMDb 8.0 · TMDB 7.9" (owner 12-08).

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
2. **Grid pages** (Explore all, Watchlist, Favorites, History, Collection, a library's Collections). Grids use the rail's card size
   (8×92.5 posters, badges on). The header's title line ends on the landing's logo-slot bottom (Xbox 138.5),
   controls centred on that line. The first row's art starts one L gap below it (Xbox 162.5); the second row's art
   top sits on the landing row's art top (first-row line + heading line + M; Xbox 350.5), so the focused row keeps
   its height between a landing and its grid. The row gap derives from those two lines (Xbox 25.5 = 350.5 − 162.5 −
   (art + S + caption line)); rows scroll by whole pitches and rest on the same two lines; two full rows fill the
   safe area and the next row starts in the bottom margin under the grid's edge fade. Nothing scrolls behind the
   header or the bar: the grid's one fixed mask (§2.3 rule 4) takes its top stop from the header, clear at the
   header line's bottom (Xbox 138.5) and opaque at row 1's art top (162.5), linear across that L gap.
   A library's **Collections** list (library menu › Collections) is a grid page too (owner 12-07, render
   x-collections; replaces tvOS's six larger collection posters): title = the library's name, count "N collections"
   (all groups together), no controls; the collection posters take the rail's card size, captions as the other grids,
   no badges. **Shelves** (owner 12-08, render x-collections-shelves): an admin may put a library's collections on
   named shelves (the server's groups; web admin › Collections › Arrange › New shelf); collections on no shelf form
   one unnamed section. The grid keeps every grid-page rule above (same rows, lines and resting, so two full rows
   show): no heading lines between rows. Each section starts a new row, in the server's order. While focus is in
   the grid, the title line names the focused card's shelf, right-aligned in the controls slot (where Browse has
   Sort), in the eyebrow style (ui-tokens), one line, ending in an ellipsis past 40 % of the content width; the
   unnamed section shows no name. Rows of the other sections take the grid section dim (ui-tokens), so the
   focused shelf stands out. Focus outside the grid (top bar): no name, nothing dimmed. A library with no shelves
   looks exactly like this page without them. Replaces the tvOS headings on their own line (owner chose this over
   them 12-08: those headings broke the two-full-rows rule and disappeared into the top fade).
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
8. **Settings.** Categories in the first quarter, rows (label, value, ›) in the rest, the focused row's description
   on the bottom safe edge. Rows come in groups with a small header (caption size, tertiary, upper case); the
   content column scrolls with focus above the description and never covers it. A row with › opens a panel
   (behavior-spec PM-Settings-6), one without is on/off (PM-Settings-2). Approved 12-07 (renders
   x-settings-subtitles, -subtitles-look, -appearance, -choice-panel).
   - **Labels** say plainly what a row does; where tvOS's wording is vague, Bale renames (owner 12-07: "clean and
     clear, not ambiguous"): Behavior → When to show subtitles; Metadata language → Description language (moved to
     Appearance); Learned limit → Reset learned connection speed; Field rate → Deinterlaced frame rate; Still
     watching → Ask if still watching after…; Use device settings → Use Xbox caption settings (the label names the
     platform, e.g. "Use Apple TV caption settings"); Only on this device → Keep look on this Xbox only.
   - **Description** (owner 12-07, instead of an info button: no extra press, no gamepad-only key): every row has
     one, one or two plain sentences on what the row does and what its values mean (e.g. "Titles always stay in
     their original language."). It shows for the focused row, secondary text, caption size, at most two lines
     (sized for the worst-case language, principle 8). On a locked row it says why and what unlocks it.
   - **Locked rows** (PM-Settings-4): 40 % opacity, 55 % with focus, so focus reads but the row still looks
     locked. **Destructive rows** (Sign out, Reset look): label in the
     Destructive colour (§2.2 table: #FF6B78 on the dark row, #D22F3F on the focused white row), confirm first.
   - **Subtitle sample line** (Look group): drawn by the subtitle renderer's own preview with the current look
     settings (size, font, outline as in playback, as Bale v1's preview), not with layout tokens; the box around
     it is a row-width panel, 2 × BTN_H tall, radius BTN_H/2. The render's text size and shadow are stand-ins.

   Categories and rows (owner 12-07; from the tvOS app's panes and Bale v1, deviations below):
   - **Account:** Server name and address (info); Accounts ›; Profile ›; Profile at launch ›; Sign out.
   - **Playback:** *Quality* Max resolution ›, Max bitrate ›, Buffering quality ›, Reset learned connection speed
     (both only once the server has a value, as tvOS); *Connection* Test speed (result under the row); *Video*
     Match display resolution (Bale only), HDR, Dolby Vision, Hardware decoding, SDR brightness ›; *Streaming*
     Buffer ahead ›, Deinterlacing ›, Deinterlaced frame rate ›; *Episodes* Auto-play next ›, Ask if still watching
     after… ›, Next up ›, Skip intros ›, Skip credits › (Auto-play next and Skip credits: Use profile setting / On /
     Off; with the first, the value reads the effective one, e.g. "Profile setting · On"); *Skip buttons* Back ›, Forward ›.
   - **Audio:** Audio language ›, Lossless audio, TrueHD / Atmos; passthrough rows join here later.
   - **Subtitles:** When to show subtitles ›, Subtitle language ›, Forced subtitles; *Look* a sample line that
     follows the settings (as tvOS and Bale v1), Use Xbox caption settings (the console's caption style, Settings →
     Accessibility → Closed captions), Keep look on this Xbox only (not synced to the profile; locked while the
     platform style is used), Font size ›, Font ›, Colour ›, Opacity ›, Outline, Outline colour ›, Background
     style ›, Background opacity ›, Background colour ›, Position › (locked while Use Xbox caption settings is
     on), Reset look. Look panels show a sample line (PM-Settings-3).
   - **Appearance:** Accent colour ›; Home sections ›; *Top menu* Show audiobooks; *Cards* Poster size ›, Show age
     rating; *Title pages* Title art ›; Theme music, Loop; *Language* App language ›, Description language ›.
   - **About:** App version (info); Diagnostics › (its own page; hidden in release builds, see below); Privacy policy ›; Licences ›. Each opens its link sheet (QR code and address) with two buttons side by side:
     "Done" (focused first) and "Open in Edge", which launches the page in the system browser (Microsoft Edge on
     Xbox; the platform's browser elsewhere) and closes the sheet. Owner 12-08.

   Deviations from tvOS: Audio is its own category (passthrough will grow it; tvOS keeps it in Playback);
   Appearance replaces General, whose profile rows move to Account; Diagnostics is a row under About, not a
   category; Description language moves out of Subtitles. Rows for features Bale has not built (theme music, app
   language, poster size, title art) stay hidden until built; that is not the locked state, which is only for rows
   another setting locks.
   Appearance → **Accent colour** (owner 12-05, §2.2 Override; per profile, stored locally). The chooser matches the
   server's admin accent chooser (owner 12-07; silo-server `web/src/pages/admin-settings/AppearanceSettings.tsx`,
   43beecd9a): a panel of round swatches, no list and no colour names. In its order: "Server" (default; a neutral
   swatch with the reset icon, the server's "Theme default"), the eight `ACCENT_PRESETS` #4F46E5, #0EA5E9, #10B981,
   #F59E0B, #EF4444, #EC4899, #8B5CF6, #64748B, then "Custom" (a hue-wheel swatch; the server's Custom chip). Exactly
   one swatch is selected, marked with a check (the server's rule: Server when nothing is stored, the matching
   preset, else Custom); focus is the focus line around the swatch. One line under the swatches names the focused
   one: "Server · your server's colour", the preset's hex (the server's accessible name "Use accent #hex", so
   presets need no translated names), or "Custom". Bale's own default #2BB3E8 is what "Server" shows when the
   server has none, not a swatch. Custom: the server uses the browser's colour dialog, which on a
   TV-class browser is a preset grid; Bale opens a dialog panel of its own with the same idea (owner 12-07,
   render x-settings-custom): 12 Tailwind hues about evenly round the wheel (red, orange, amber, yellow, lime,
   green, teal, cyan, blue, indigo, purple, pink; no greys) × shades 400/500/600, 36 round swatches of tab height
   with gap S, the title "Custom accent", one hint line, and the focused swatch's hex under the
   grid. Left/Right change the hue, Up/Down the shade (vertical never wraps or shifts sideways); Select stores
   the colour and closes, Back closes without change. Focus enters on the stored colour, else the 500 of the
   first hue; the stored colour carries the check, focus the focus line. No hex entry. The contrast derivation
   applies to it like any accent.
   - **Accounts** (Account › Accounts ›; owner 12-07, render x-accounts: tvOS TVAccountsSettingsView, no
     Android additions). A pushed page with the Back bar and the page title "Accounts"; one column of Settings
     rows, the first server's group header on the grid pages' first line (as the approved render; corrected 12-08).
     The list scrolls inside a clip that starts at that line, so a scrolled row never runs up under the page title. Per saved server: its name as a group header, one
     row per signed-in account (username; value "N profiles", or "Sign in again" when its sign-in has expired,
     ›), "Add an account on {server}" ›, and "Remove server" (destructive). After the servers: "Add a server" ›.
     No rename, no "Current" marker, no account dialog. Select on an account: one confirmation ("Sign out of
     {user}?", what leaves this Xbox, and that the server goes too when it is the server's only account;
     Cancel focused first, Sign out destructive). Select on an account that needs signing in: "Sign in again",
     "Sign out" (destructive), Cancel. Remove server confirms first, naming the accounts it signs out of. The
     tvOS footer becomes the account rows' description ("Sign out of this account. It and its settings leave
     this Xbox; signing out of a server's only account removes the server too."); every row has one. Up/Down
     only; focus enters on the first account, else the first "Add an account", else "Add a server". With no
     servers only "Add a server" remains. Device nouns say "this Xbox" (the platform's name), never "this TV".
   - **Diagnostics** (About › Diagnostics ›; owner 12-07): **hidden in release builds**. Reports never go to
     Silo's hosted diagnostics service (first-party apps only). A later version sends reports only to the
     user's own Silo server (`/api/v2/diagnostics`), with consent and nothing sent automatically, in debug
     builds first; spec its page when it is built. Until then release builds collect and send nothing (Store
     privacy declarations stay "none").
   - **Home sections** (Appearance › Home sections ›; owner 12-08, renders x-home-edit, -grab, -options: tvOS
     TVHomeCustomizeOverlay). The layout is the **profile's, saved on the server** (`/api/v2/profile/sections`,
     scope home): the same layout the web app and an admin's per-profile Home card edit, so it follows the
     profile to every device. Nothing is kept on this Xbox; Home renders `/api/v2/home/sections` in server order.
     A pushed page with the Back bar, the title "Customize Home" and the pills Add row, Options, Done on the
     title line (right-aligned). One column of row cards (1.5 button heights): grip, the row's name, a tag
     **Server** (from the server's default layout) or **Yours** (added by this profile), its title count, three
     wide thumbnails, and an eye (eye-off when hidden). Hidden rows sit dimmed under a "HIDDEN (N)" group heading
     after the visible ones. A hint line on the bottom line names the keys of the current state.
     - Rest: Up/Down move focus; Select grabs the row; Right opens its row options; Back or Done saves and leaves.
     - Grabbed: the grip becomes an up/down chevron and the card lifts; Up/Down move the row one place (never
       past the visible group's ends); Select places it; Back puts it back where it was.
     - Row options (a panel at the row's right end, focus on the first item): Hide row (Show row when hidden),
       Move to top, Move to bottom, Delete row (destructive, only on Yours rows). Back closes it.
     - Add row: the server's recipe gallery (`/api/v2/sections/recipes`, grouped by category) plus the
       profile's and the server's collections; the new row is a Yours row at the end of the visible group.
     - Options: "Reset to server default" (confirms first) deletes the profile's saved layout.
     - Saving follows the official rule (silo-apple ProfileHomeLayout, upstream PR 878): positions are written
       only once the profile reorders; until then a show/hide stores only visibility, so admin changes to the
       order keep reaching the profile. A failed save keeps the page open with an error notice.
     Focus enters on the first row. Directions, Select and Back only (no bumpers or triggers). Library page
     layouts (scope library) use the same page later.
