# Bale behaviour specification

Status: **approved by the owner 2026-12-03.** It replaces §6 (Focus and input) and §7 (Motion) of `ui-spec.md`,
which keep their numbers as pointers here.

This file says **what happens** on a TV surface: which input does what, where focus goes, what Back does, how a
page comes back, and how long things take. `ui-spec.md` says **what it looks like**: tokens, formulas, layout and
look. Both are platform-neutral: no rule here names a toolkit, a language or a class. How Bale builds a rule goes
in `docs/rust-port.md` or the code; platform differences go in §12.

## 0. How to use this file

- **Rule IDs.** Every rule has an ID (`FR-3`, `PM-Detail-4`). An ID is never reused or renumbered; a removed rule
  stays with "(removed, date, reason)". Tests that check a rule cite its ID in their name or a comment, so a
  failing test names the rule it guards and a rule with no test is easy to find.
- **Testable first.** A rule is written so a pure model (no UI) can check it: given a page map, the focused place
  and an input, the result is a place, "stop", or a named action. Rules that only a device can check say so.
- **Sources.** tvOS is the reference (owner rule): `silo-apple/docs/tvos-focus.md`, then Roku's client spec
  (`silo-roku/docs/spec.md` §5, which copies tvOS and lists its own differences), then Android TV
  (`silo-android` focus hardening design 2026-08-04 and `tv/ui/focus/`). A rule from an owner decision carries
  its date. Before copying something an official app removed, read the upstream commit and note why.
- **Resource classes (owner 12-03).** Every rule that costs memory, network or CPU beyond the plain page carries
  a class, so a platform knows what it must check before adopting it:
  - **[core]** (low risk): costs nothing extra; the same on every platform. Untagged rules are core.
  - **[scaled]** (low risk): the same behaviour everywhere, with a value each platform sets from what its hardware
    affords (a dwell, a window size, a prefetch depth): see the per-platform columns in §11.
  - **[variant]** (high risk on constrained devices): the rule names a full form (high-risk route) and a lighter
    fallback form (low-risk route). Which one a client takes is its developer's design choice, guided by the
    platform's tier (§16) and recorded there. A platform takes the fallback only when even the smallest scaled
    value of the full form doesn't fit; shrinking the value comes first.
  An official app's choice may reflect its device's limits rather than design (Roku's 300 ms season dwell and its
  3-season window are sized for 512 MB devices), so read it as "what that device needed", not a rule.
- **Deviations** from the official apps are marked **Deviation** with the owner's date and reason, and listed
  in §13.
- **Changes** follow the UI workflow (`docs/ui/AGENTS.md`): this file first, approved by the owner, then code.
  Written by the main thread only.

## 1. Concepts

- **Place:** where focus is: a zone and an item in it (`zone`, `item`). Items are named by identity (§7), never by
  screen position.
- **Zone:** a band of the page that takes focus as one unit: top bar, Detail actions, season tabs, a rail, a grid,
  a pill row, a dialog. Zones are stacked top to bottom in page order.
- **Entry rule:** where focus lands when a zone is entered: `remembered` (the zone's last item), `selected` (the
  selected tab, pill, day or season), `first`, or a named item (Play).
- **Edge:** what a zone does at each of its four edges: `stop`, `next zone` (Up/Down only), `zone <name>` (a named
  neighbour), or `action <name>` (the page does something instead of moving focus, e.g. step the season).
- **Page map:** a page's zones in order, with their entry rules and edges (§6). Every page that takes input has one.
- **Overlay:** a dialog, picker, popover or opened menu above the page. While one is open it is the only zone that
  can take focus.
- **Focus owner:** the one thing that decides where focus goes for a zone. Each zone has exactly one; nothing else
  moves focus in it.

## 2. Inputs

Pages react to abstract inputs. Each platform maps its keys to them (§12).

| ID | Input | Meaning |
|---|---|---|
| IN-1 | Left, Right, Up, Down | move focus (§3) |
| IN-2 | Select | activate the focused item |
| IN-3 | Back | §5 |
| IN-4 | Shoulder left/right, trigger left/right, page up/down | player only (§10); never page a scroller elsewhere |
| IN-5 | Menu / Options | the focused card's menu (where the page has one) |

- **IN-6 Every action is reachable with the directional keys, Select and Back alone.** No pointer, no Tab.
- **IN-7 Holds are timed from press and release,** never by counting key repeats (Roku §5.7). A held direction
  repeats at the pace of §11 (TM-3); a repeat is a move like any other but may be dropped when the page is not
  ready for it (FR-9).

## 3. Focus rules (every page; a page may not override them except where its map names an exception)

- **FR-1 Vertical never horizontal.** Up/Down move between zones, or between grid rows in the same column; they
  never move focus sideways. (owner)
- **FR-2 Horizontal stays in the zone.** Left/Right move within a zone and stop at its ends. They leave the zone
  only through a named edge in the page map (`zone`/`action`).
- **FR-3 No wrap.** Rows, grids, tabs and menus stop at their ends. (owner 12-02: "Left from the first card: stop")
- **FR-4 Entering a zone uses its entry rule,** never the geometrically nearest item.
- **FR-5 No traps.** Every zone has a way out by a direction or Back. A zone with nothing focusable is skipped.
- **FR-6 Focus never moves without input,** except: the focused item disappears (it goes to its neighbour, FR-7),
  a page or overlay opens, or an overlay closes (it returns to its opener, OV-3).
- **FR-7 Item removed:** focus goes to the item now at the same index (the one after it), else the one before;
  an emptied zone hands focus to the next zone below, else above. (tvOS; Roku l.1229)
- **FR-8 Scrolling follows focus.** A page scrolls only to keep the focused zone on its anchor line; a rail moves
  in whole slots (`ui-spec.md` §2.3). Nothing scrolls by itself.
- **FR-9 Input during a page transition is dropped,** Back included, so a key never acts on a page that is
  leaving or not yet shown, and an accidental double press never goes two pages back. (owner 12-03)
- **FR-10 A move the viewer makes wins** over any focus the app still meant to restore (a late restore after the
  viewer pressed a key is cancelled). (Roku l.541; Android D l.29)
- **FR-11 Late content never takes focus,** except the page's entry before the viewer's first key (PM-Home-2).
- **FR-12 Disabled items are skipped** by moves and are never an entry target. (Android D §4)

## 4. Top bar and menus (landing pages)

- **TB-1** The bar shows on root pages (Home, libraries, For You and its Watchlist and Favorites, Calendar, Search;
  `ui-spec.md` B.7). Every pushed page (Detail, Person, History, a section's See all, a collection, Request Detail,
  Settings) shows the back bar instead (TB-9, owner 12-05); the player and other overlays show neither.
- **TB-2 Up from the first content zone goes to the selected tab,** not the tab above the focused card. (tvOS l.181)
- **TB-3 Down from a tab** returns to the page's remembered zone and item (§7), or opens the tab's menu where it
  has one (TB-4).
- **TB-4 Menu states:** `closed` → `preview` (opened by resting on a tab for TM-4; the bar keeps focus) →
  `entered` (Down or Select; the menu owns focus, the rest of the bar is inert). Moving to another tab closes a
  preview. (tvOS "Top Menu Ownership")
- **TB-5** In an entered menu: Up past the first item returns to its tab; Down past the last closes it and enters
  the page content; Select closes it and focuses the destination; Back returns focus to the tab, then closes.
  Focus moves before the menu closes, so nothing is ever left focused on a closed menu. (tvOS l.238–256)
- **TB-6 Choosing a page** from the bar or a menu enters it at its entry place (PM-*-1), scrolled to the top.
- **TB-7 Bar state** (owner 12-04): the bar is *focused* while focus is on a bar element (tab, Search, profile) or
  a menu of the bar is open (preview or entered), and *at rest* otherwise. Every switch between the two fades over
  TM-13; the look of each state is `ui-spec.md` B.4 Top bar. The current page is the bar's selected tab in both
  states. (tvOS dims the bar the same way: `isMenuFocused || openPanel != nil`.)
- **TB-8 Icon bar** (owner 12-05): Left/Right move through the tab group in order (Search, Home, library tabs, For
  You, Calendar), then the profile button; only the focused tab shows its label (`ui-spec.md` B.4 Top bar). The
  expand and collapse use the focus change's TM-1, together with the group's re-centring. Search is a tab like the
  others: Select opens the Search page.
- **TB-9 Back bar** (owner 12-05): the wordmark plus one Back button where the profile button sits (`ui-spec.md`
  B.4 Back bar). Up from the page's first zone goes to Back (as TB-2); Down returns to the remembered zone and item;
  Left and Right stay put. Select on Back does what the Back key does on that page (BK-*); the Back key itself is
  unchanged and never needs the button. It has no menu and no preview.

## 5. Back

**BK-1 Order, first match wins:**
1. close the topmost overlay (focus returns to its opener, OV-3);
2. focus in the top bar or an opened menu → return focus to the page content (remembered place);
3. on a pushed page (Detail, grid, Search, Settings, person) → pop to the previous page, which comes back as §7 says;
4. on a landing page other than Home → Home (owner 12-02);
5. on Home → the **Leave Bale?** confirmation (owner 12-08, deviation: no official app confirms; render o-leave):
   the standard dialog, title "Leave Bale?", message "Are you sure you want to leave the app?", buttons Stay
   (focused first) and Leave (not destructive: nothing is lost). Back in the dialog = Stay, so repeated Backs never
   quit. Leave closes the app. The same dialog stands in front of every other place where Back closes the app
   (the profile picker and the account picker at start). The system's own exits (Xbox button, Guide) are untouched.

- **BK-2 One press, one step.** Back never acts twice on one press, and a Back that arrives during a transition
  is dropped (FR-9).
- **BK-3** The profile picker opened by Switch profile returns to the previous profile on Back.
- **BK-4** Search: Back from anywhere below the field (filters, People, results, Retry) goes to the search field;
  the next Back leaves Search. (Roku l.1276)
- **BK-5** Settings: Back from content goes to the category rail; the next Back leaves Settings. (tvOS l.176)
- **BK-6** Player: §10 (PL-6).

## 6. Page maps

Zones top to bottom. Entry rule in brackets. Edges not listed are `stop` (Left/Right) and `next zone` (Up/Down).

### Home and library landings
- **PM-Home-1** top bar [selected tab] → rows [remembered]. Page entry: the first card of the first row, whatever
  its shape (owner 12-03).
- **PM-Home-2** Until the viewer's first key press, a row that arrives above the focused one takes entry focus;
  after it, late rows never take focus (FR-11).
- **PM-Home-3** Each row ends with Explore all (when the row has more); Select opens the row's grid; Back from
  that grid returns to the Explore all card. Continue Watching and In Progress drop it only when they already show
  their whole list; Next Up and every other row keep it (tvOS `SectionRow.swift` showsWholeSection; owner 2026-12-04).

### Detail (movie)
- **PM-Movie-1** synopsis [when it has text] → actions [remembered, else Play] → sections in order: Cast,
  Trailers, Box set, Related, Details. Page entry: Play (or Resume).
- **PM-Movie-2** Up from the actions goes to the synopsis whenever it has text; Select on it opens the reader;
  Back closes the reader onto the synopsis; Down returns to the remembered action. No synopsis: Up stops.
  (owner 12-02, twice)
- **PM-Movie-3** The Details table is one focus stop. Placeholders and sections still loading take no focus.
- **PM-Detail-Scroll Sections rest at the bottom** (all Detail pages, movie and series; owner 12-08, animation
  `detail-scroll` compared with tvOS centring). Moving down from the actions, the focused section's top (its heading)
  rests on the first-row line, the slot the first section takes on page entry; the page slides up (SC-1, TM-2) and the
  sections above leave the top. A section taller than the space from that line to the safe bottom rests with its
  bottom on the safe bottom instead (its heading may then sit higher, never above the top safe line). The page keeps
  enough room below its last section for that section to reach the line. Up back to the actions returns the page to
  its entry position. Never centred.

### Detail (series, season, episode)
- **PM-Series-1** synopsis → actions → season tabs [selected] → episodes [remembered, else the next-up episode]
  → sections as PM-Movie-1. Page entry: Play (Resume when started) takes focus, also on an episode route
  (owner 12-08; was: the episode took focus). An episode route still selects that episode's season, places the episode in
  the rail as the remembered one, and Play acts on it.
- **PM-Series-2 [scaled] Season tabs:** resting on a tab for TM-10 selects its season and loads its episodes; passing over
  a tab faster loads nothing (owner 12-03: match tvOS). Specials come first; a series opens on a numbered season.
  The focused tab's count (`ui-spec.md` B.4 Season tabs) shows at once, without waiting for the dwell.
- **PM-Series-3 [variant] One continuous episode rail** (full form) holds the episodes of the loaded seasons back to back, in season
  order (Specials first). Left/Right move across a season boundary like any other card; the rail stops only at the
  series' first and last episode. (owner 12-03: match tvOS; Roku l.1613)
- **PM-Series-4** The selected season tab follows focus across a boundary (moving focus along the rail does not
  load anything by itself beyond PM-Series-6). Selecting a season tab (PM-Series-2) moves the rail to that season's
  first episode, in the same rail.
- **PM-Series-6 [scaled] Loaded window:** the rail keeps the seasons nearest the one shown and reads the ones either side in
  the background, so a boundary is never a wait. How many is a platform value (TM-11). A boundary reached before
  its season has loaded shows skeleton cards there, which cannot take focus; focus stays on the last real card
  (FR-11). The arriving episodes replace the skeletons in place without moving focus or the offset, and the next
  direction press moves onto them. Before 12-03 Bale held one season and stepped at the edge;
  that step broke silently once (no rule recorded it), which is why this rule names its tests.
- **PM-Series-3-lite (fallback form of PM-Series-3):** the rail holds one season. Left on its first episode →
  `action previous season` (that season's last episode takes focus); Right on its last → `action next season` (its
  first episode); stop at the series' ends; repeats while a season loads are ignored. For a platform that cannot
  keep even one neighbouring season loaded (§16).
- **PM-Series-7 Season tab row:** Left/Right move tab by tab and stop at the first and last season (never wrap,
  never leave the row); the row scrolls only to keep the focused tab whole inside the content edges (owner 12-06).
- **PM-Detail-Actions** (movie and series): Left/Right move along the action row and stop at its ends; a secondary
  action expands when it takes focus and collapses when focus leaves, the row re-laid from Play (`ui-spec.md` B.1
  Action row). The remembered action (PM-Movie-1) is restored expanded. (owner 12-06)
- **PM-Series-5 After an episode finishes,** Back from the player focuses the next episode, crossing into the next
  season when it was the season's last; Specials never come next. A partly watched episode keeps focus.
  (owner 12-03; Roku l.1797)

### Calendar (day view; sliding strip and picker, owner 12-05; provisional, see `ui-spec.md` B.2 item 6)
Layout: `ui-spec.md` B.2 item 6.
- **PM-Cal-1** top bar → button line [month button] → day strip [selected day] → day grid [first card]
  (owner 12-05: two header lines). Down from the bar enters the strip (it is the page's entry place); Up from the
  strip goes to the month button, Left/Right on the button line move between the month button and the filter, Down
  returns to the strip, and Up from the button line goes to the top bar (TB-2).
- **PM-Cal-2** Every day can be selected (owner 12-05: the strip slides through every day, so each one it stops on
  loads; an empty day shows the empty state). On the strip, Left/Right move the selection one day; the strip
  slides and the selected day stays in the middle slot. The strip slides at once; the day's grid loads only once the
  selection has rested TM-14 (owner 12-07), so moving across several days loads only the last one. Until then the
  previous day's grid stays. Down or Select on the strip during the dwell loads the selected day at once, then
  enters its grid (PM-Cal-3). [variant] Week jump where the platform has shoulder
  buttons (Xbox LB/RB): the selection moves 7 days. TV remotes without them have no week jump; the picker covers
  long jumps (owner 12-05).
- **PM-Cal-3** Down from the strip, or Select on it, focuses the first card of the day grid; inside it the grid
  pages' rules apply, and Up from its first row returns to the strip. Changing the day replaces the grid and
  scrolls it to the top. An empty day has no grid: Down from the strip does nothing. Back from the grid returns
  to the strip, then BK-1.
- **PM-Cal-4** Today is selected when the page opens (TB-6) and after the picker's Today, with or without releases;
  it is not kept across visits (the official apps open on the current week too). Any day without releases under the
  current filter shows the empty state (`ui-spec.md` B.2 item 6).
- **PM-Cal-5 Data** (Deviation, owner 12-05: no Monday–Sunday week pages). One `/api/v2/calendar` request per
  calendar month (`start` = the 1st, `end` = the last day, `timezone` and `filter` as the official apps send them; the server caps a window at 31 days, silo-server `cdf344f9d`
  `internal/apiv2/home.go`), for the current filter. Load the selected day's month; when any of the strip's seven
  days falls in the previous or next month, load that month too. Keep about three months (the selected day's and
  its neighbours) and drop the farthest. Selectable range 1900-01-01 to 2100-12-31: past either end the move does nothing. A
  failed month shows the error state in the grid's place (ST-2) and keeps the strip usable.
- **PM-Cal-6 Picker** (opens on Select on the month button; ST/overlay rules of §8 apply).
  - Opens on the days level of the selected day's month, focus on the selected day.
  - Directions move between cells; Up from the first row reaches the title, Down from the last row the Today
    button. Moving past a grid's left or right end, or the shoulder buttons where the platform has them, pages: a
    month on the days level, a year on the
    months level, a decade on the years level (bounded by 1900–2100). Focus keeps its column when it pages.
  - Select on the title zooms out (days → months → years); Select on a month or year zooms back in to it.
  - Select on a day selects it (empty or not); the picker closes and focus returns to the strip.
  - Today selects today and closes, from any level.
  - B steps back one level (years → months → days); on the days level it closes the picker without a change and
    focus returns to the month button.
- **PM-Cal-7 Filter** menu (B.3 item 3): Select on a choice reloads the loaded months for it and keeps the
  selected day.

### Grids (Library Browse, History, Watchlist, Favorites, Collections, Section, Person)
- **PM-Grid-1** header controls [first, Sort on Browse] → grid [remembered].
- **PM-Grid-2** Down from a card with nothing directly below goes to the last card of the short last row; Down
  on the last row stops, except onto a shown "load more" Retry below the grid. In Collections with shelves
  (sections start new rows) a section's short last row works the same way: Down lands on its last card.
  (all official clients; owner 12-02; shelves owner 12-08)
- **PM-Grid-3** Library Browse: Right from the last card of a row (its last occupied column, so a short last row
  counts) → the A–Z column, the same one "Jump to letter" opens (ui-spec B.2, A–Z column);
  Left or Back from the column returns to that card or button (named exception to FR-2). The chosen entry is the
  grid's current letter; with no letter set it is All, the default filter (owner 12-05). A–Z entry: the chosen
  entry (Roku; tvOS picks the nearest by position). Up/Down move one entry without wrapping (held keys
  repeat); Right does nothing. A applies the letter and closes: the grid reloads at that letter, and focus goes to
  its first card when the column was opened from a card, or back to "Jump to letter" when opened from it. The grid
  changes only on A, never while the highlight moves (one server request per pick). (owner 12-04)

### Search
- **PM-Search-1** field → filters → People rail → results grid. Empty results: focus stays in the field; a failed
  search focuses Retry, except while focus is in the field (typing never loses focus).

### Settings
- **PM-Settings-1** category rail [selected] ↔ content rows: Right enters the content, Left returns to the rail
  (named exception to FR-2).
- **PM-Settings-6** A row with several values opens a panel over the dialog scrim: title, one hint line, the values as
  a list; the current value carries the check and focus enters on it. Up/Down move (no wrap), Select stores and
  closes, Back closes. A list longer than the panel scrolls with focus. (owner 12-07, render
  x-settings-choice-panel; inline cycling rejected)
- **PM-Settings-2** An on/off row flips on Select; its value reads On or Off. No panel. (owner 12-07, tvOS
  TVSettingsToggleRow)
- **PM-Settings-3** A panel applies nothing until Select; Back closes it with nothing changed. Where a value's look
  matters (subtitle appearance, accent), the panel shows a sample that follows focus. (owner 12-07, tvOS picker sheet)
- **PM-Settings-4** Rows that only matter when another setting allows them stay visible and focusable, dimmed;
  their description (ui-pages B.2 item 8) says why and names the setting that unlocks them; Select does nothing. They never appear or vanish. (owner
  12-07, tvOS TVSettingsNestedGroup; Bale v1 hid them)
- **PM-Settings-5** When a panel or confirm dialog closes, focus returns to the row that opened it (RT-1). An action
  row (speed test, reset) shows its result under the row; a destructive one confirms first, focus on Cancel
  (PM-Overlay-1).

### Overlays
- **PM-Overlay-1** One zone [first safe action; a destructive dialog defaults to Cancel]. Directions never leave it.

## 7. Returns and focus memory

What comes back when the viewer returns to a page (Back, end of playback, closing an overlay).

- **RT-1 One store, written as focus moves,** never read from the screen when the page leaves. Each page entry on
  the back stack keeps its focused zone and, per zone, its remembered item. (owner 12-03, after ~25 fixes that read
  position back from the screen)
- **RT-2 Keys are identities:** zone = the row's server id; item = the content id. A grid uses the content id; a
  profile list the profile id; Calendar day + content id. Index and on-screen slot are kept only as hints for an
  item that is gone. (Android D §3)
- **RT-3 Position is computed, never saved:** on return, find the item by id (else the index hint, FR-7), put it in
  its remembered slot where the row allows, and lay the page out at those offsets before its first frame.
- **RT-4 Changed data:** item moved in its row → follow the id, keep its slot where possible; item gone → its
  neighbour at the old index; row gone → the nearest row below, else above; rows added above → the remembered row
  keeps the anchor line. An item is never followed into a different row.
- **RT-5 Return targets:** from Detail → the card that opened it; from a row's grid → Explore all; from a person
  page → the cast card; from the player → the page that started playback, on the same item, with its data re-read
  (Continue Watching updated; Deviation: Home re-reads its rows during playback, owner 11-29).
- **RT-6 Lifetime:** a page entry's memory lives while the entry is on the back stack; Home's survives tab switches
  and playback. Ids and small numbers only.
- **RT-7** The return shows the focus visual and does not animate the scroll (the page appears in place).

### Scrolling (owner 12-08, after console 0.2.999–0.2.1002)

- **SC-1 Focus scrolling always slides.** In every row, grid and list a focus move that scrolls animates (TM-2 timing).
  The only jumps are a page's first frame and RT-7 returns. No other rule (a fade band, a focus-ring margin) may turn
  the animation off; such a rule changes the target instead.
- **SC-2 One owner per scroll.** A focus move issues exactly one scroll target for its container, from the code that
  moved focus. Focus events, the platform's bring-into-view and other handlers must not start a second scroll.
- **SC-3 Targets from destinations.** A new target is computed from the previous target (where a running slide will
  end), never from the offset sampled mid-slide; a new move retargets the running slide without a jump.

## 8. Overlays

- **OV-1 Opening** an overlay remembers its opener, makes everything behind it unfocusable, and focuses its entry
  item (PM-Overlay-1).
- **OV-2** While open, it is the only zone (FR-2 and FR-5 apply inside it).
- **OV-3 Closing** (Back, a choice, or Cancel) returns focus to the opener; if the opener is gone, FR-7 applies on
  the page. (Android D §2; tvOS l.174)

## 9. Loading, empty and error states

- **ST-1 Every page has a focus owner from its first frame.** While content loads, focus sits on something that can
  hold it (the bar, a placeholder or the page's first control); Up from there reaches the bar on landing pages.
- **ST-2** An empty page or zone offers an action (Refresh, Back); an error offers Retry. Focus goes to that action.
- **ST-3** A row that fails to load is left out; the other rows stay usable.
- **ST-4** Loading spinners never take focus and never trap it.
- **ST-5 A placeholder is seen or not shown.** A page skeleton or loading card appears on the first frame the page is
  visible (never only while the page is still transparent or off screen) and stays until real content replaces it in
  place. Content already in memory shows at once with no placeholder. An interim image of another shape never stands
  in for a placeholder (owner 12-08: Calendar showed posters in wide cards; Collections built its skeleton unseen).

## 10. Player

The player keeps its own input handling; only Back and overlay rules come from this file. (owner map, Deviation
from Roku/tvOS where Left/Right skip with hidden controls)

- **PL-1** Controls hidden: any direction or Select reveals the controls with Play/Pause focused; Select never
  pauses or resumes on its own (owner 12-08), so pausing is a second Select on Play/Pause. Exception: while the timed skip-intro pill shows,
  Select presses it. Media Play/Pause keys, and Space on clean playback, still toggle at once.
- **PL-2** Triggers: tap = 10 s back / 30 s forward, applied on release; hold longer than TM-8 = steady
  rewind/fast-forward.
- **PL-3** Shoulders: previous/next chapter.
- **PL-4** Controls hide after TM-9 without input.
- **PL-5** Media-remote keys keep the platform's standard mapping.
- **PL-6 Back order:** close an open panel or menu → hide the controls → stop and leave (RT-5).
- **PL-7 Start screen** (owner 12-08): until the first frame plays, only Back (or the media Stop key) acts; no
  controls, transport or Options open. While the title's logo loads, the logo slot stays empty (no
  title text first, then a swap; owner 12-08: the logo is usually cached from the page just left); the title text shows
  only when the title has no logo or the logo fails to load. The start screen keeps the art it first showed until it
  fades out; its logo is not released by the playback memory teardown.

## 11. Timing

| ID | What | Value | Sources and notes |
|---|---|---|---|
| TM-1 | Focus visual change | 120 ms | |
| TM-2 | Rail scroll animation | 250 ms, ease-out cubic | Bale; owner to feel-test |
| TM-3 | Held-direction pace in rails | 250 ms default, adapts 80–600 ms to how long a move takes to draw | Bale; no official value |
| TM-4 | Menu preview dwell on a tab | 250 ms | tvOS/Roku |
| TM-5 | Hero and prefetch settle (focus rest before the hero changes art / prefetch plans) | 150 ms | Roku l.848 |
| TM-6 | Page transition (input dropped, FR-9) | the page fade (`ui-spec.md` motion) | |
| TM-7 | Caption marquee start delay / rest at end | 1 s / 1 s | |
| TM-8 | Player trigger hold → steady seek | 250 ms | owner map; Roku 300 ms |
| TM-9 | Player controls auto-hide | 5 s | |
| TM-10 | [scaled] Season tab dwell before switching | per platform: Xbox 70 ms | Xbox has the headroom for tvOS's 70 ms (owner 12-03); Roku uses 300 ms, likely for its weaker hardware; a low-end platform picks a longer dwell |
| TM-11 | [scaled] Seasons kept loaded on the episode rail (PM-Series-6) | per platform: Xbox 5, neighbours read in the background | tvOS keeps 5 (owner 12-03: match tvOS on Xbox); Roku keeps 3 and reads a neighbour 2 cards before the end, sized for 512 MB devices (Roku spec §5.9) |
| TM-12 | Menu open fade | ~120 ms | from the v1 ui-spec (draft); check against tvOS |
| TM-13 | Top-bar rest ↔ focused fade (TB-7) | 150 ms | owner 12-04; tvOS uses its 200 ms normal duration, ease-in-out |
| TM-14 | [scaled] Calendar day dwell before the grid loads (PM-Cal-2) | per platform: Xbox 150 ms | owner 12-07; same as TM-5 |
| TM-15 | Loading animations (B.4 Loading) | skeleton sweep 1.6 s per pass; Bale mark 1.5 s per cycle, bands 180 ms apart; player start bar 1.4 s; all stop with system animations off | owner 12-07 chose the look; values Bale's |
| TM-16 | [scaled] Grid prefetch depth | per platform: Xbox ask for the next page when the rows left past the focused or last visible row are ≤ max(4, rows focus covers in 1.5 s), capped at one page of rows; one request at a time; the Bale mark shows only while focus sits on the last loaded row | 1.5 s covers a remote page read (~0.5–1 s, estimate) plus the idle slowdown; owner 12-08 (fast browse stalled) |

## 12. Platform input maps

| Input | Xbox (gamepad / media remote) | Keyboard | Notes |
|---|---|---|---|
| directions | D-pad, left stick | arrows | |
| Select | A | Enter, Space | |
| Back | B (system Back) | Escape, Backspace | Backspace edits text while a text field has focus |
| Menu/Options | Menu | | |
| shoulders / triggers | LB/RB, LT/RT | Page Up/Down | player (IN-4); Calendar week jump and picker paging (PM-Cal-2, PM-Cal-6). TV remotes have none: rules that use them must work without them |
| player stats | View | I | debug readout |

(Other platforms add their column when they need one: tvOS Siri Remote, Roku remote.)

## 13. Deviations from the official apps

| Rule | Ours | Theirs | Owner |
|---|---|---|---|
| PM-Cal-* | day view: the strip selects one day, the grid shows only its releases; focus enters on the selected day | a week of day rows; the strip scrolls to a day; tvOS focus geometric | 12-02, 12-05 |
| Detail action row | only Play/Resume is always labelled; Restart, Trailer, Watchlist show their label only while focused | every action labelled | 12-06 |
| PM-Detail-Scroll | the focused section rests in the first section's entry slot near the bottom; the page slides up | tvOS centres the focused section (TVDetailFocusScroll) | 12-08 |
| Season tabs | the focused tab expands with "N left" or "N episodes"; a started season's unwatched share is shaded; new Bale string `detail_episodesLeft` | plain season tabs; Android TV shows "N episodes" at the right of the Episodes header | 12-06 |
| Wide card art | missing wide art falls back to logo over blurred poster, logo, or the whole poster over its edge colours; still-less episodes show the series logo over blurred series art | not checked in the official apps (Bale before: cropped portrait poster; still-less episodes empty) | 12-06 |
| Calendar order | a "00:00" wall-clock entry sorts with the untimed entries at the end of the day, by title | kept in the server's order (first, as midnight), shown without a time | 12-05 |
| Calendar card art | a hidden (spoiler) episode still is replaced by the series' wide art | the still is shown blurred (24 px) | 12-05 |
| Spoiler art on Home and landings | a hidden (spoiler) episode still is never shown: a progress card's art is reselected at once when Mark watched/unwatched changes it; the landing marquee uses the series' wide art, or no backdrop when the series has none | not checked in the official apps | 12-07 |
| PM-Cal-2, PM-Cal-5 | sliding day strip, selected day in the middle; month requests | Monday–Sunday week pages with previous/next week | 12-05 |
| PM-Cal-6 | month/year picker from the month button, with Today | none (week arrows only) | 12-05 |
| ui-spec §2.2 | per-profile accent override in Settings | server accent only | 12-05 |
| PM-Movie-2 | synopsis reader on Up (any text) | tvOS dropped its reader | 12-02 |
| PL-1, PL-2 | directions reveal controls; triggers skip | Left/Right skip with hidden controls | owner player map |
| RT-5 | Home re-reads its rows during playback | re-read after return | 11-29 |
| BK-1.4 | Back from a landing page goes to Home | same as Roku (tab content → tab → Home) | 12-02 |

## 14. Open questions for the owner

None open.

## 15. Not covered yet

Text input and on-screen keyboard focus; long-press menus; focus when the focused item is removed while an overlay is
open; Requests pages. Add rules here before building those.

## 16. Platform tiers

Which form each **[variant]** rule takes, and where the **[scaled]** values come from. A platform joins this table
when a client for it is planned; its tier is set from measured limits, never guessed.

| Platform | Tier | Measured limits | Variant choices |
|---|---|---|---|
| Xbox Series X\|S, One (Bale) | full | app memory 3328 MiB, GPU budget 2857 MiB (Series X, measured 11-20) | PM-Series-3 full (owner 12-03: minimal risk on Xbox) |
| Roku (official app, for reference) | constrained | 512 MB devices (Roku spec, implementation plan §4.8) | PM-Series-3 full with a 3-season window: it shrinks the window rather than falling back |

Roku shows the order to follow: shrink the **[scaled]** value first; take a fallback form only when the smallest
window still doesn't fit.
