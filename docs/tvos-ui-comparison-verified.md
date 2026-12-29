# Verification of docs/tvos-ui-comparison.md (Bale vs Silo tvOS)

> **Record.** This check is of 2026-12-01. The names of C# files, classes, XAML styles and debug switches in it are those of the app that Bale was
> until 2026-12-28; its code is deleted.

Checked 2026-12-01, read-only. Sources: silo-apple `b4da090b` (paths below are relative to `iosApp/iosApp/`), Bale `src/Bale.Xbox` at HEAD `a21af50`/`1efb5ae`. The report was written at Bale `08fe604`. The 19 commits since then are memory and debug work, and no row below depends on them. Units: tvOS points ÷ 2 = Bale epx. The App Store screenshots `project-images/app-store/apple-tv/01–04.jpg` were used as ground truth for Home, movie Detail, series Detail and Who's Watching.

## Summary

108 table rows checked:

- **84 Confirmed.** Some of these needed citation fixes, but the claim itself holds.
- **21 Partly right.**
- **2 Wrong:** global card focus scale; Trailers rail scale and "Find Trailers".
- **1 Can't tell:** Calendar day-strip sizing.

The two methodology deviations are both confirmed: sports `air_date` labels (`tvOS/Components/TVFocusMarquee.swift:194,306-309`) and `landingContentVerticalOffset = 56` (`Theme/SiloTheme.swift:282`, `TVSkylineSectionFeed.swift:105,161`).

### Biggest corrections

1. **Focus scale.** Bale rails already lift 1.05, the same as tvOS (`Services/CardRailMetrics.cs:16`, `CardFocus.cs:14`). Bale uses 1.10 only on catalog grids (Library Browse, Watchlist, Favorites, History, section catalogs; `CatalogGridPage.xaml.cs:357`), on Library Collections (`LibraryCollectionsPage.xaml.cs:188`) and on Explore-All end cards (`CardRailMetrics.cs:33`, `DetailPage.xaml.cs:1016`).
   - tvOS uses 1.05 everywhere, including the Similar and Collections rails. Their `.ring` treatment is `TVCardFocusButtonStyle()` at its default 1.05 plus a ring (`tvOS/Screens/Components/TVMediaCard.swift:173-190`), not 1.0.
   - tvOS Trailers use **1.0 on both movie and series** (`TVMovieDetailView.swift:465`, `TVSeriesDetailView.swift:1474`). Bale uses 1.05 there (`DetailPage.Sections.cs:204`).
   - The Person grid in Bale is 1.05 (`PersonPage.xaml.cs:402`).
2. **"Find Trailers" is not a tvOS feature.** `TVTrailerStatusPill` is defined (`tvOS/Screens/Detail/TVTrailersRail.swift:199`) but never instantiated, and tvOS has no Find Trailers action.
3. **Focus timing.** tvOS card focus is a 120 ms ease-out (`SiloTheme.fastDuration = 0.12`, `SiloTheme.swift:178`; `TVCardFocusStyle.swift:49`), the same as Bale's 120 ms (`CardFocus.cs:17`). Bale is not "snappier/stiffer" on cards. The real timing gaps are the panel open animation and the wash (700 ms vs 500 ms).
4. **Home row customization** is not "in place on Home". On tvOS it opens as a full-screen overlay from **Settings › General › Customize rows**, with one entry for Home and one per library (`tvOS/Screens/Settings/TVGeneralSettingsView.swift:128-145,160-164`; `TVHomeCustomizeOverlay.swift:1656-1686`). The in-place Home editor is iOS only (`Screens/Home/HomeView.swift:144`, `IOSHomeCustomizeView`).
5. **Season tabs.** Bale also switches season on focus (`DetailPage.xaml.cs:922-937`), with no dwell. tvOS adds a 70 ms dwell (`TVSeriesDetailView.swift:802,880`). Bale does not require a click.
6. **Home synopsis.** tvOS caps it at 3 lines only for a one-line text title. With a logo or a two-line title it is 2 lines (`TVFocusMarquee.swift:1467-1474`), the same as Bale in the usual case. Screenshot 01 shows a logo with 2 lines.
7. **Who's Watching footer** on tvOS has only Change Account and Sign Out (`Screens/Profiles/ProfileSelectionView.swift:394-399`). Add Profile is a dashed tile in the row (screenshot 04).
8. **Detail hero "episode subtitle"** is really the second half of a title split at ": " / " — ", in uppercase. It only shows when there is no logo (`TVDetailHero.swift:556-575`).

### Corrected top 10 most visible real differences

| # | Area | Real difference (verified) |
| --- | --- | --- |
| 1 | Player: Next Up | tvOS shows a full-screen Next Up page: the video shrinks into a preview, with a countdown ring, Keep Watching, Exit, an On Deck carousel and Shuffle controls (`Screens/Player/PlayerView.swift:1080-1546`). Bale shows a 340 epx corner card with Play Now / Hide (`PlayerPage.xaml:326-341`). |
| 2 | Player: transport and HUD | The tvOS right cluster is a labeled Next Up pill (only when available), a labeled Playback Menu pill and a Close disc, 66 pt = 33 epx (`TVPlayerTransportCluster.swift:28-97`). Bale has 5 expanding 44 epx circles, including direct Audio/Subtitles dropdowns (`PlayerPage.xaml:85-142`). The tvOS HUD (550×190 epx glass, remembers its tab) has Quality, Aspect, Speed, Sleep Timer, dual subtitles, AI translate, subtitle search, delay, sync-to-audio and an appearance editor (`TVPlayerInfoHUD.swift:23-120,190,807-893`). Bale's Options card (736 epx) only has Auto-play next and track lists. |
| 3 | Card captions | tvOS dims unfocused captions (45% title / 32% subtitle) and brightens the focused one to 100% / 92%, with a white glow and a drop clear of the lifted art (`TVCardFocusStyle.swift:101-129,165-215`). This applies on Home rails too (`Components/MediaCard.swift:690-717`). Bale captions stay at a static 78% / 70% (`BrowsePage.xaml:69-72`). They are also larger and heavier: 13.3 epx SemiBold / 12 epx vs 12 Medium / 10 epx (`Skyline.xaml:96-97`; `Typography.swift:22,25`). Lift is equal (1.05) except on Bale grids, collections and Explore-All (1.10). |
| 4 | Home marquee and backdrop | tvOS: a blue-noise-dithered 3–4-corner wash over 700 ms, a framed cover when there is no backdrop, and text that updates on the same frame (only the backdrop waits 150 ms). Bale: a single-colour linear wash over 500 ms, black when there is no backdrop, every marquee update delayed 150 ms, and up to 700 ms with a blank title while the logo loads (`BrowsePage.xaml.cs:33,42,941-969`). Bale's meta, synopsis and badges are 20–25% larger. Genre comes last in Bale's facts order instead of second. Bale shows no "time left" (`BrowseModels.MarqueeMeta` is unused). |
| 5 | Player scrubber and errors | tvOS has a buffered-ahead sliver, coloured intro/recap/credits bands, protruding chapter ticks, a 160×90 epx scrub thumbnail, a hold-seek thumbnail with a rate chip and a sleep-timer chip (`TVPlayerScrubber.swift:205-260`, `TVPlayerControls.swift:371,694,742`). Its error card is 480 epx glass with Retry + Go Back (`TVPlayerErrorCard.swift:30-73`). Bale's bar is plain with dark chapter cutouts, and its error page is plain black with Retry only. |
| 6 | Top-menu dropdowns | tvOS has no scrim and opens panels with a 120 ms fade plus a 0.96 → 1 scale (`TVMainTabView.swift:744-822`). Bale uses a 55% black scrim and opens panels instantly (`ShellPage.xaml:48`). Other differences: the Library flyout is always visible on tvOS vs opened with Right in Bale; tvOS library rows have leading media icons; For You order is reversed; headers are 7 epx monospace vs 12 epx sans; Bale adds controller-hint footers. |
| 7 | Detail: More menu and loading | tvOS opens a side-anchored 280 epx popover with submenus: Watched, Favorite, Add to Collection, Watch Party, Translate, Not Interested, plus Shuffle on series (`TVMovieDetailView.swift:254-380`, `TVActionPopoverMenu.swift:54`). Bale opens a centred 380 epx modal over a 78% scrim. tvOS uses a full skeleton and theme music where Bale shows a ProgressRing. tvOS also has a 5-star rating pill, but only when the server supports it (`canRate`). The screenshots don't show it. |
| 8 | Search | tvOS Search is full screen (the top bar is hidden on every pushed route, `TVMainTabView.swift:358`), with the native keyboard and a filter that only appears once a query is typed. It shows Box Sets → People → Titles → requestable TMDB titles. Bale keeps Search under the top bar and shows only People + Titles, with posters 25% wider. Bale's Requests page also tells people to "Use Search" to request, but Search has no request results. |
| 9 | Library grids | The A–Z rail is 2× tvOS size (`Skyline.xaml:3592-3667` vs `TVAlphabetRail.swift:67,103-111`). Bale grids use a fixed 6 columns, 1.10 lift and left captions, with a ProgressRing while loading. tvOS uses 5–6 columns by Poster Size, 1.05 lift and centred captions, with a 12-card skeleton. Library Shuffle is missing in Bale (server-gated on tvOS). |
| 10 | First run | tvOS opens Server Setup as a LAN phone-pairing receiver, offers one-press network-identity sign-in, shows the code in boxed tiles, shakes on a wrong password and plays a 4 s splash. Bale opens on manual address entry. It still shows the "Easier with a phone… tap Set up" card (`MainPage.xaml:87-95`), but nothing on the console listens for that phone. |

Also visible, but below the top 10:

- Who's Watching: tvOS tints the backdrop per profile and labels the remembered tile.
- Profiles: Back cancels Switch Profile on tvOS; Bale exits the app.
- Settings › General: tvOS has Poster Size, Advisory Age and per-library row customization.
- Calendar: Bale draws a wash and dims watched posters.

### tvOS code that exists but is not used, or is gated, on tvOS

- `TVTrailerStatusPill` (`tvOS/Screens/Detail/TVTrailersRail.swift:199`) is never used, and tvOS has no Find Trailers action.
- The `.myRequests` route (`MyRequestsView`, `TVMainTabView.swift:1769`) is not reachable from any tvOS UI. Only the iOS `RequestsHubView` (`:137,206`) navigates to it.
- `ServerUnreachablePill` is used only in iOS/macOS branches (`HomeView.swift:229`, `BrowseView.swift:85,741`).
- The Recommendations saved-list fallback is `#if !os(tvOS)` (`RecommendationsView.swift:253-300`).
- The `MediaRow` "See all" header button is `#if !os(tvOS)` (`MediaRow.swift:401-418`).
- `IOSHomeCustomizeView` is iOS only. tvOS customization starts only from Settings.
- `TVMediaCard` (centred captions) is not used on Home. Home uses the shared `MediaCard` / `EpisodeThumbCard` with left captions.
- Features that depend on the server or on a setting:
  - Rating pill (`canRate`)
  - Diagnostics settings pane (`diagnosticsModel.shouldShowSettings`, `TVSettingsView.swift:595-598`)
  - Watch Party row (`WatchPartyEntry.isAvailable`)
  - Library Shuffle (`ShuffleFeatureStore`)
  - Next Up button (`canShowNextUpScreen`)
  - App Language, Title Art and Theme Music rows (`isOffered`)
  - Advisory Age chip (opt-in setting)

### What the screenshots contradict

- **Home (01):** the synopsis is 2 lines under a logo, not 3. Meta order is confirmed (content rating chip, year · genre · runtime · TMDB logo + score · time left). Captions under Continue Watching are left-aligned.
- **Movie / series Detail (02, 03):** the action row is Resume, Restart, versions(?), Audio, Subtitles, Watchlist, More. There is **no star rating pill**, which only appears when the server supports rating. Episode cards have a single left-aligned "SxxExx · Title" caption.
- **Who's Watching (04):** the footer is Change server + Sign out only, and Add profile is a tile. The backdrop has a warm per-profile tint. There are no Manage/Edit controls, which confirms that Bale is ahead here.

---

## 1. Design system, typography, global card focus

| Item | Verdict | tvOS (file:line, value) | Bale (file:line, value) | Note |
| --- | --- | --- | --- | --- |
| Typeface | Confirmed | `Theme/Typography.swift:11-37`, system SF / SF Mono | `Themes/Skyline.xaml:16-18`, Inter Variable, Inter Tight Black, Consolas | |
| Secondary/tertiary opacity | Confirmed | `Theme/Colors.swift:50` `#99EDEDED` (60%) | `Skyline.xaml:24-25` `#BF` (75%) / `#B3` (70%) | |
| Poster card radius | Partly right | `Theme/SiloTheme.swift:11` **`cornerRadius`** = 12 pt (6 epx); `cardCornerRadius` (L15) is 18 pt | `Skyline.xaml:72` 8 epx | The value is right but the token name is wrong. Posters use `SiloTheme.cornerRadius` (`TVMediaCard.swift:183,221`). |
| Landscape/episode/trailer radius | Partly right | Detail episodes and trailers 18 pt = 9 epx (`TVEpisodeRail.swift:579`, `TVTrailersRail.swift:77`). **Home Continue Watching** uses `EpisodeThumbCard` with 12 pt = 6 epx (`Components/EpisodeThumbCard.swift:181-204`). | Home landscape 8 (`Skyline.xaml:72`), Detail 9 (`Skyline.xaml:2932`) | On Home, Bale is **+33% rounder** (8 vs 6), not −11%. Detail matches. |
| Card focus scale | **Wrong** | 1.05 everywhere (`TVCardFocusStyle.swift:5,71`). Similar/Collections `.ring` is also 1.05 + ring (`TVMediaCard.swift:173-190`). Trailers 1.0 (`TVMovieDetailView.swift:465`, `TVSeriesDetailView.swift:1474`). | Rails, Home, Detail Similar/Collections, Search, Person, Requests: 1.05 (`CardRailMetrics.cs:16`, `CardFocus.cs:14`). Episodes 1.04, Calendar 1.06. **1.10 only** on catalog grids (`CatalogGridPage.xaml.cs:357`), Library Collections (`LibraryCollectionsPage.xaml.cs:188`) and Explore-All (`CardRailMetrics.cs:33`, `DetailPage.xaml.cs:1016`). Trailers 1.05 (`DetailPage.Sections.cs:204`). | The remaining real gaps are grids, collections and Explore-All (1.10 vs 1.05) and trailers (1.05 vs 1.0). |
| Caption brightening, glow, drop | Confirmed | `TVCardFocusStyle.swift:101-129,165-215`: 45/32% → 100/92%, glow white@22% r8 + white@12% r3, drop `max(0, overhang+8−spacing)`. Applied on Home too (`MediaCard.swift:690-717`). | `BrowsePage.xaml:69-72` static `#C7` / `#B3`. Grids overlay a bright title only (`CatalogGridPage.xaml:47-48`). | |
| Caption typography and alignment | Partly right | 24 pt Medium / 20 pt Regular (`Typography.swift:22,25`). Centred only in `TVMediaCard` (grids, Similar, Collections, box sets: `TVMediaCard.swift:262-284`). **Home rails are left-aligned** (`MediaCard.swift:690-712`; screenshot 01). | 13.3 SemiBold / 12 (`Skyline.xaml:96-97`; grids `:3315-3322`), left-aligned | The alignment difference only exists in grids and the Detail poster rails. |
| Poster Size and overlay presets | Partly right | Compact / Standard / Large = 0.86 / 1 / 1.2 (`Navigation/UICustomizationPreferences.swift:6-30`), set in Settings (`TVGeneralSettingsView.swift:302`). Presets are minimal, classic, vibrant, pill, square, plate, band (`Overlays/OverlayTypes.swift:67-75`); none is called "Clean". No preset picker on tvOS. | Fixed: `Views/BrowseViews.cs:16-21` (poster 88, thumb 180) | Bale's Home sizes equal tvOS Standard (dense 176 pt = 88, thumb 360 pt = 180). |
| Surface material | Confirmed | `DesignSystem/SiloGlass.swift:8-61` (`siloGlass`, `siloPlayerGlass`) | Opaque dark panels (e.g. `PlayerPage.xaml:257` `#F4131417`) | |
| Focus motion and timing | Partly right | `fastDuration = 0.12` (`SiloTheme.swift:178`, not 0.15). Card focus is a 120 ms ease-out, not a spring (`TVCardFocusStyle.swift:49`). Springs 0.26–0.35 only on avatar and customize overlay. Panels open in 120 ms (`SiloTheme.swift:247`). Wash 0.7 s (`:322`). | Card scale 120 ms (`CardFocus.cs:17`), panels instant, wash 500 ms (`AmbientTint.cs:225`) | Card timing is equal. Panel and wash timing differ. |

## 2. Shell, top bar, cascade, dropdowns

| Item | Verdict | tvOS | Bale | Note |
| --- | --- | --- | --- | --- |
| Search hides top bar | Confirmed | The bar renders only when `router.path.isEmpty` (`tvOS/Navigation/TVMainTabView.swift:358`). The cited lines 1621-1622 are wrong. | `ShellPage.xaml.cs:579` shows `SearchPage` in `ContentFrame` | Every pushed route (Detail, History, …) also hides the bar on tvOS. |
| Tab pill | Partly right | Bar row is 64 pt (`SiloTheme.swift:207`). The **pill** is 26 pt text + 2×12 padding ≈ 55 pt ≈ 27.5 epx (`:208-210`; screenshot 01). SemiBold always (`TVTopMenuBar.swift:547`). Focus fill white (`:922`). | 30 epx (`Skyline.xaml:78`), Medium → SemiBold, focus `#EDEDED` (`:187`) | The height gap is about +9%, not "64 pt vs 30". The fill and weight differences are real. |
| Avatar | Confirmed | 58 pt (29 epx), no ring at rest, 3 pt ring + 1.05 spring on focus (`TVTopMenuBar.swift:738-752`) | 28 epx, 1 px `#2E` resting ring, 2 px focus ring, no scale (`Skyline.xaml:257-288`) | Screenshot 01 shows no ring at rest. |
| Scrim and open animation | Confirmed | No scrim (`TVMainTabView.swift:744-748`). Opacity + 0.96 scale, 120 ms (`:805-822`; `SiloTheme.swift:243,247`). | `#8C000000` (`ShellPage.xaml:48`, `Skyline.xaml:33`) for Library and For You (`ShellPage.Library.cs:126`, `ShellPage.ForYou.cs:64`). The Profile panel has no scrim. Opens instantly. | |
| Dropdown header type | Confirmed | 14 pt (7 epx) monospace, tracking 0.26 em, 38% white (`TVTopMenuBar.swift:978-994`; `SiloTheme.swift:232`). Flyout 13 pt. | `SkylineLibraryCascadeHeaderStyle` (`Skyline.xaml:3750-3754`): 12.04 Medium sans, tracking 107, 38% | The style name in the report is wrong (`SkylinePanelHeaderStyle`). The colour matches. |
| For You order and footer | Confirmed | Watchlist → Favorites → Recommendations, no footer (`TVTopMenuBar.swift:1224-1227`) | Recommendations → Favorites → Watchlist plus a hint footer (`Views/ForYouSelector.xaml:11-39`) | |
| Library level-1 icons and footer | Confirmed | Leading media-type symbol (`TVCascadeSelector.swift:255-266`), no footer | Text plus trailing glyph only (`ShellPage.xaml:98-111`), footer (`:116-117`) | |
| Level-2 flyout | Confirmed | Visible from open (`TVCascadeSelector.swift:141-142,165-181`). Follows after 150 ms (`:436-447`). Always Recommended · Browse · Collections (`:110`). | Opens on Right (`ShellPage.Library.cs:182-190`), then follows (`:147`). Collections hidden when the probe finds none (`:31-66`). | Bale's follow interval was not checked. |
| Edge exits | Partly right | Up at the top closes, Down at the bottom goes to content (`TVCascadeSelector.swift:488-512`; `TVTopMenuBar.swift:1225-1228`) | Library and For You: **Up at the first row returns to the tab** (`ShellPage.Library.cs:237`, `ShellPage.ForYou.cs:101`). Down at the last row is clamped. Profile clamps every direction (`ShellPage.Profile.cs:106-125`). | Bale only traps Down, and all directions in Profile. |
| Profile dropdown | Confirmed | 460 pt (230 epx), avatar 44 pt (22 epx), mono server line (`TVTopMenuBar.swift:1407-1460`). Watch Party row only if `WatchPartyEntry.isAvailable` (`TVMainTabView.swift:945`). | 240 epx (`Skyline.xaml:356`), avatar 32 epx, name 12.9 / server 11.2 sans (`ShellPage.xaml:137-151`) | Watch Party depends on the server. |
| Offline pill | Confirmed | `ServerUnreachablePill` appears only in iOS/macOS code paths | `ShellPage.xaml:89-91` | Bale is ahead. |
| Remote standby, audio player | Confirmed | `TVMainTabView.swift:388-392,426` | absent | |

## 3. Home

| Item | Verdict | tvOS | Bale | Note |
| --- | --- | --- | --- | --- |
| Ambient wash | Confirmed | Dithered bitmap, corner colours, top-right only with a cover (`tvOS/Components/TVHeroAmbientWash.swift:1-30,143-206,347-369`). 0.7 s. | Average colour, linear diagonal (`Services/AmbientTint.cs:12-19,176-226`), 500 ms | |
| Missing-backdrop fallback | Confirmed | Framed cover 380 pt tall at top right (`TVRootHeroBackdrop.swift:131-171,264`) | Art hidden, tint cleared (`BrowsePage.xaml.cs:964-969`) | |
| Marquee timing, logo grace | Confirmed | Text on the same frame, backdrop after 150 ms (`TVFocusMarquee.swift:842-866`). A cached logo is drawn on the first frame, otherwise the text title shows (`:1400-1408,1511-1535`). `ui.title_art` respected (`:1412`). | 150 ms for everything (`BrowsePage.xaml.cs:33,38`), 700 ms blank title while the logo loads (`:42,941-960`) | |
| Marquee type sizes | Partly right | 84 pt Heavy + shadow, logo ≤ 200 pt, meta 20, synopsis 22, badge 15 (`SiloTheme.swift:290-306`; `TVFocusMarquee.swift:1526-1529`). **Synopsis is 3 lines only with a one-line text title, otherwise 2** (`:1467-1474`). | 37.8 Black, logo 84 (`BrowsePage.xaml.cs:36`), meta 12, synopsis 13.8, 2 lines, badge 9 (`Skyline.xaml:89-96`; `BrowsePage.xaml:173-182`) | The sizes are right. The line count only differs for text titles (screenshot 01: logo + 2 lines). |
| Marquee meta order | Confirmed | Rating chip + year · genre · runtime · rating · time left (screenshot 01; `TVFocusMarquee.swift:1417-1642`) | Chip, year · runtime · rating · genre (`BrowsePage.xaml.cs:976-1023`; `Bale.Core/Browse/BrowseFeed.cs:509-536`) | Also, Bale's Home marquee shows **no time left**: `MediaCard.MarqueeMeta` (`Bale.Core/Browse/BrowseModels.cs:102`) is unused. |
| Row headers and spacing | Partly right | Headline 36 pt (`MediaRow.swift:436`), inset 80 pt (`SiloTheme.swift:132`), header → rail 20 pt (`MediaRow.swift:756-761`), row gap 10 pt plus 14 pt card padding (`SiloTheme.swift:347,351`). No See-all button (`MediaRow.swift:401-404`). | 15.48 (`Skyline.xaml:427-429`), inset 44 (`:418,425`), header → rail 12 + 4 (`:420,425`), row gap 14 (`:420`). See-all button (`BrowsePage.xaml:102`). | The tvOS values are right. "Row → row +180%" ignores tvOS's 14 pt card padding. Rows start at about 298 epx on tvOS (50% band + 56 pt offset) vs 270 in Bale (`BrowsePage.xaml:188`). |
| Continue Watching watched check | Confirmed | 40 pt check (`EpisodeThumbCard.swift:213-228,334`) | Hidden on landscape cards: `BrowseViews.cs:258` (not :211) | |
| Card context menu | Partly right | Play/Resume, **Go to page**, watchlist/favorite/watched/Not Interested, Remove (`MediaCard.swift:604-655`; `MediaStateMenuItems.swift:48`). Play/Pause quick play (`:593,721`). | Play, Watched, Favorite, Watchlist, Remove (`Controls/CardActionMenu.xaml:12-70`) | Bale is also missing "Go to Series/Movie page". No Play/Pause shortcut was found in Bale. |
| Box Sets | Confirmed | `TVMediaCard.swift:52-55,98-105` | none (`DetailPage.Collections.cs:155`) | |
| Row customization | Partly right | Full-screen visual overlay opened from **Settings › General** for Home and each library (`TVGeneralSettingsView.swift:128-145,160-164`). Add Row includes your and server collections (`TVHomeCustomizeOverlay.swift:1268-1276`). | `HomeSectionsPage` (text list, Home only) | Not "in place on Home". It is still a big gap. |
| Home loading and empty | Confirmed | `Color.clear` focus owner, `EmptyStateView` with icon, `ErrorView` + Manage Servers (`Screens/Home/HomeView.swift:101-128`) | ProgressRing, empty with Refresh, no icon (`BrowsePage.xaml:202-208`) | |

## 4. Libraries, grids, personal lists

| Item | Verdict | tvOS | Bale | Note |
| --- | --- | --- | --- | --- |
| Browse toolbar | Confirmed | Sort, Filter, Shuffle, where Shuffle depends on the server and library type (`TVLibraryGridView.swift:90-94,185`). Clear filters appears as a centred empty-state button (`:281-292`). | Sort, Filter, inline Clear filters (`Controls/LibraryBrowseToolbar.xaml:68-80`) | |
| A–Z rail | Confirmed | 18 → 96 pt, 38 pt tiles, 15 pt mono (`TVAlphabetRail.swift:67,103-111`; `SiloTheme.swift:221`) | 18 → 96 epx (`Skyline.xaml:3592-3667`) | Bale is 2× tvOS size. |
| Catalog grid | Partly right | 6 standard columns, Compact **caps at 6** and Large gives 5, so the range is 5–6, not 5–7 (`Components/AdaptiveLayout.swift:46-58`). 1.05 lift, centred captions, 12 skeletons (`TVLibraryGridView.swift:195-207`), icon + Clear filters empty state. | 6 fixed columns (`CatalogGridPage.xaml:163`), 1.10, left captions, ProgressRing (`:203`) | |
| Library Recommended cold load | Confirmed | `TVLibraryBrowseLoadingView` skeleton **with a spinner + "Loading ‹library›"** (`TVLibraryBrowseView.swift:198-260`). Partial refill: text-only caption (`:86-91`). | ProgressRing; bottom bar with Retry (`BrowsePage.xaml:193-200`) | |
| Collections grid | Confirmed | Hue gradient + `square.stack.fill`, centred name + uppercase count (`TVCollectionPosterCard.swift:85-162`). Mono 22 pt headers (`TVLibraryCollectionsView.swift:83`). | Flat fallback, single-line title (`LibraryCollectionsPage.xaml:11-58`) | |
| Watchlist / Favorites | Partly right | 8 columns of **`MediaCard`** (not CatalogGrid), 64 pt title (`Screens/Personal/WatchlistView.swift:38-43,190-200`). Favorites has Movies/Series/Audiobooks tabs (`FavoritesView.swift:310-342,569`). | 6 columns, Sort/Filter (`CatalogGridPage.Personal.cs`) | The substance holds. |
| History | Confirmed | `HistoryView.swift:15-50` (count caption, `CatalogGrid`, clock empty state) | `Skyline.xaml:3326-3335` | |
| For You empty | Confirmed | Empty state on tvOS (`RecommendationsView.swift:176-197`). The saved-list fallback is iOS/macOS only (`:253-300`). | Falls back to Watchlist (`BrowsePage.xaml.cs:239-293`) | |

## 5. Title Detail

| Item | Verdict | tvOS | Bale | Note |
| --- | --- | --- | --- | --- |
| Loading and Theme Music | Confirmed | `TVItemDetailLoadingView`; `.themeMusic` (`TVItemDetailView.swift:100`) | 32 epx ProgressRing (`DetailPage.xaml:443`) | |
| Hero title / second line | Partly right | 92 pt Black / 40 pt Heavy, but the 40 pt line is the **title split at ": "**, not an episode subtitle, and it only shows without a logo (`TVDetailHero.swift:556-575`) | 36 / 17.2 (`Skyline.xaml:819-835`) | The sizes are right. The label is wrong. |
| Advisory age, personal rating | Confirmed | `TVDetailHero.swift:430-470,504` | absent | The advisory chip is an opt-in setting. |
| Synopsis | Confirmed | 26 pt, not focusable, 3 lines (2 with a translation status) (`TVHeroSynopsis.swift:4-22`) | 11.2, focusable button + modal (`DetailPage.xaml:182-184,528-535`) | |
| 5-star rating button | Partly right | `TVDetailActions.swift:577-590`, **only if `canRate`** (`TVMovieDetailView.swift:54,240`; `TVSeriesDetailView.swift:250,618`) | absent | The screenshots (02, 03) show no star pill. |
| More Actions | Confirmed | 560 pt popover (`TVActionPopoverMenu.swift:54`). Movie items: Watched, Favorite, Add to Collection, Watch Party, Translate, Not Interested (`TVMovieDetailView.swift:254-380`). | 380 epx modal over `#C7000000` (`DetailPage.xaml:451-525`) | |
| Playback summary | Confirmed | 23 pt (`TVDetailHero.swift:886-895`) | 9.89 (`Skyline.xaml:852-853`) | |
| Season tabs and episodes | Partly right | 70 ms dwell (`TVSeriesDetailView.swift:802,880`). Stills 360×200 pt = 180×100 (`:929-930`; `SiloTheme.swift:154-156`). Spoilers, air-date. | **Switches on focus**, no dwell (`DetailPage.xaml.cs:922-937`). 180×101 (`Views/DetailViews.cs:20-21`). | The "explicit click" claim is wrong. The gaps are spoilers and air-date. |
| Box Set row | Confirmed | `TVBoxSetRow.swift` | omitted (`DetailPage.Collections.cs:155`) | |
| Trailers rail | **Wrong** | 235×132 epx, 9 radius, **1.0 on both movie and series**. `TVTrailerStatusPill` is unused, and there is no Find Trailers on tvOS. | 235×132, 9 (`Skyline.xaml:2927-2932`), **1.05** (`DetailPage.Sections.cs:204`) | The real gap is Bale's 1.05 lift vs none. |
| Similar / Collections | Partly right | 220 pt (110 epx), 44 pt gap (`TVSimilarRail.swift:33-34`), **1.05 + ring** | 130×195, gap 20 (`DetailPage.Sections.cs:79`; `Skyline.xaml:2926-2931`), 1.05 | The size difference is real. The scale is equal. |
| Cast rail | Confirmed | 200 pt circles, 20 / 17 pt (`TVDetailCastRail.swift:15,92,98`) | 100 epx, 12 / 12 (`Skyline.xaml:882-905`) | Screenshot 02 agrees. |
| Facts + series overview | Confirmed | `TVSeriesDetailView.swift:1514` `showsOverview: true` | facts only (`Bale.Core/Detail/DetailSections.cs`) | |
| Audiobook detail | Confirmed | `TVAudiobookDetailView.swift` | absent | |

## 6. Person

| Item | Verdict | tvOS | Bale | Note |
| --- | --- | --- | --- | --- |
| Bio, auto-refresh | Confirmed | 7-line static bio (`Screens/People/PersonDetailView.swift:459-466`), refresh (`:145-161`) | Focusable bio + modal (`PersonPage.xaml:84-87`) | |
| Filter tabs | Confirmed | All / Movies / Series (`PersonDetailView.swift:4-23`) | + Audiobooks (`PersonPage.xaml.cs:62-63,138`) | Bale is ahead. |
| Portrait and grid | Partly right | `TVCatalogGrid` 1.05, centred (`PersonDetailView.swift:425`) | **1.05** (`PersonPage.xaml.cs:402`), not 1.10. Left captions, ProgressRing. | The scale claim is wrong. The other items were not re-measured. |

## 7. Search

| Item | Verdict | tvOS | Bale | Note |
| --- | --- | --- | --- | --- |
| Chrome and keyboard | Confirmed | 1600 pt column, `.searchable`, nav bar hidden (`Screens/Search/SearchView.swift:62-83,347-350`) | Under the top bar, TextBox + OSK (`SearchPage.xaml:48-56`) | |
| Media-type filter | Confirmed | Only with a query (`SearchView.swift:29-43,307-308`), 760 pt segmented | Always-visible chips | |
| Result sections | Confirmed | Box Sets → People → Titles → requestable TMDB (`SearchView.swift:5,45-50,191-197,231-290`); 220 pt cards | People + Titles, 138×207 (`SearchPage.xaml.cs:22-24`). "Use Search…" (`RequestsPage.xaml:68`). | |
| Empty and searching states | Confirmed | `EmptyStateView`, `ProgressView` (`SearchView.swift:174-215`) | Icon + copy block (`SearchPage.xaml:83-97`) | Bale's alignment was only glanced at. |

## 8. Calendar

| Item | Verdict | tvOS | Bale | Note |
| --- | --- | --- | --- | --- |
| Backdrop | Confirmed | `.flat(.siloBackground)` (`Screens/Calendar/CalendarView.swift:47-55`) | Ambient wash | |
| Loading | Confirmed | `Color.clear` (`CalendarView.swift:263`) | ProgressRing | |
| Watched card | Confirmed | Full opacity, 40 pt check (`CalendarEventCard.swift:94-106,152-157`) | Dimmed (`CalendarPage.xaml:32`) | |
| Context menu | Confirmed | none in `Screens/Calendar` | `CardMenuHost` (`CalendarPage.xaml.cs:53`) | |
| Day strip / poster sizing | Can't tell | The report gives no tvOS values. `CalendarWeekStrip.swift` fonts (13 / 11 / 15) look unscaled for tvOS. Checking would need a render. | `Skyline.xaml:2659-2675,2815-2820` | |

## 9. Requests

| Item | Verdict | tvOS | Bale | Note |
| --- | --- | --- | --- | --- |
| Hub marquee | Partly right | Shared marquee: the **marquee eyebrow is the row title**, TMDB rating (`tvOS/Screens/Requests/TVRequestsPage.swift:433-439`) | Bale **does** show an eyebrow on row headers (`RequestsPage.xaml:14`) but not in the marquee. 150 ms (`RequestsPage.xaml.cs:19`). | |
| Loading skeleton | Confirmed | Spinner + label (`TVRequestsPage.swift:590-597`) | Text only (`RequestsPage.xaml:38-52`) | |
| Remove / cancel | Confirmed | `.contextMenu` (`TVRequestsPage.swift:316-330`) + alert | `Controls/RequestDialog.xaml` | |
| My Requests | Confirmed | No tvOS UI navigates to `.myRequests` | Hub only | Unused on tvOS. |
| Request Detail loading and eyebrow | Confirmed | `TVItemDetailLoadingView` (`Screens/Requests/Detail/RequestDetailView.swift:84`), eyebrow (`:266`) | ProgressRing (`RequestDetailPage.xaml:95`), no eyebrow | The report's path is missing `Detail/`. |
| Action order | Confirmed | Primary → Follow → Cancel (`RequestDetailView.swift:298-312`) | Primary → Cancel → Follow (`RequestDetailPage.xaml:56-71`) | |

## 10. Profiles

| Item | Verdict | tvOS | Bale | Note |
| --- | --- | --- | --- | --- |
| Manage / Edit / Delete | Partly right | Create only (`Screens/Profiles/ProfileSelectionView.swift:582-606`). The footer is **Change Account + Sign Out** (`:394-399`). Add Profile is a tile (screenshot 04). | Manage, edit, delete (`ProfilesPage.xaml`, `ProfileEditorPage.xaml`) | Bale ahead: confirmed. |
| Back from Switch Profile | Confirmed | Cancels the switch (`ProfileSelectionView.swift:120-124`) | `Application.Current.Exit()` (`ProfilesPage.xaml.cs:101-120`) | |
| Backdrop and tiles | Confirmed | Per-profile tint (`ProfileSelectionView.swift:96-98`), shadow r30 y20, remembered badge (`ProfileTile.swift:95,107`), `.alert` (`ProfileSelectionView.swift:127-143`) | Static PNG (`Skyline.xaml:62`) | Screenshot 04 shows the warm tint. |
| Error footer | Confirmed | Footer kept (`ProfileSelectionView.swift:283-292`) | Error panel has Retry only (`ProfilesPage.xaml:143-149`) | |
| Create: Requests allowed | Confirmed | `CreateProfileView.swift:25-49` | none found | The preview shape was not checked. |
| PIN | Confirmed | Letters, 1.08, shake, Menu (`PINEntryView.swift:118,178,227,354`) | `Controls/ProfilePinDialog.xaml` | |

## 11. Sign-in and servers

| Item | Verdict | tvOS | Bale | Note |
| --- | --- | --- | --- | --- |
| Server setup and LAN pairing | Confirmed | `Screens/Auth/TVServerSetupView.swift:1-60` (advertises on appear, pairing receiver) | Manual entry + static phone card (`MainPage.xaml:87-95`). No advertiser in Bale. | The file is in `Screens/Auth`, not `tvOS/`. |
| Network identity, nearby sign-in | Confirmed | `TVLoginView.swift:7-13,99,472,633-640,664` | QR / code / password (`MainPage.xaml:140-175`) | |
| Code tiles, shake | Confirmed | `TVLoginView.swift:260,380,434` | Plain code, static error | |
| Change Account | Confirmed | Add server inside the rail (`TVChangeAccountView.swift:119-128`), 1.03 (`:306`), edge fade (`:447-491`), `MarqueeBackdrop` (`:76`) | Pinned Add server (`ChangeAccountPage.xaml:41`), `SkylineAurora` (`:6`) | |
| Server list / Rename | Confirmed | No rename (`Screens/Servers/ServerListView.swift`). Reached from the Home error view's Manage Servers (`HomeView.swift:105`). | Rename (`ServerListPage.xaml:10,35`) | Bale ahead. |

## 12. Settings

| Item | Verdict | tvOS | Bale | Note |
| --- | --- | --- | --- | --- |
| Split pane | Confirmed | 490 / 52 / 72, titles 48 / 42, blurb 20 (`tvOS/Screens/Settings/TVSettingsView.swift:145-148,185,452-465`) | 245 / 26 (`Skyline.xaml:3847-3852`) | |
| Categories | Partly right | 5 categories, but **Diagnostics only when `diagnosticsModel.shouldShowSettings`** (`TVSettingsView.swift:595-598,656-661`) | 4 (`SettingsPage.xaml:32-35`) | Gated on tvOS. |
| General | Confirmed | Paired Profile, Profile at launch, App Language*, Title Art*, Theme Music*, Advisory Age*, Poster Size, Customize rows (Home + each library), Show Audiobooks (`TVGeneralSettingsView.swift:27-150`). *Conditional. | Profile Selection, Home Sections, Show Audiobooks | |
| Playback | Confirmed | `TVPlaybackSettingsView.swift:67-419` | `SettingsPage.xaml:99-215` | |
| Subtitles | Confirmed | Metadata language (`TVSubtitleSettingsView.swift:21,88-101`), low-legibility footer (`:113-114`) | | Bale's side was not re-read. |
| Server / legal / experimental | Confirmed | Licences overlay (`TVSettingsView.swift:23,67-69`), Experimental (`:570`), privacy QR (`TVSettingsComponents.swift:589`), confirmation (`TVAccountsSettingsView.swift:68`) | `LinkQrDialog`, Rename | |

## 13. Video player

| Item | Verdict | tvOS | Bale | Note |
| --- | --- | --- | --- | --- |
| Transport cluster | Confirmed | `Screens/Player/tvOS/TVPlayerTransportCluster.swift:28-97` (66 pt; Next Up only if `canShowNextUpScreen`) | `PlayerPage.xaml:85-142`; 44 epx (`Skyline.xaml:1739-1742`) | Player files are in `Screens/Player/tvOS/`. |
| Scrubber | Confirmed | `TVPlayerScrubber.swift:205-260`; `TVPlayerControls.swift:371,694,742` | `PlayerPage.xaml:55-82`; "· Ends" (`PlayerPage.Controls.cs:373`) | |
| HUD chrome | Confirmed | 1100 × 380 pt (`TVPlayerInfoHUD.swift:190`), remembered tab (`:209`), scrollable panes (`:336`) | 736 epx card (`PlayerPage.xaml:257`) | |
| Info tab | Confirmed | Overview (`TVPlayerInfoHUD.swift:611-660`) | Badges, no overview | |
| Video tab | Confirmed | Quality, Aspect, Speed, Sleep (`TVPlayerInfoHUD.swift:807-893`) | Auto-play next only | |
| Subtitles tab | Confirmed | Search / translate menus (`TVPlayerInfoHUD.swift:23-27,106-120`) | Track list | |
| Chapters tab | Confirmed | `%02d` + `play.fill` (`TVPlayerInfoHUD.swift:2157,2171`) | Title + time | |
| Skip pill | Confirmed | 72 pt (54 compact), 1.06 focus (`TVIntroSkipPill.swift:25,52,104`) | 56 epx, 15.48 (`Skyline.xaml:1585-1589`) | |
| Notices and buffering pill | Confirmed | Top centre, max 760 pt (`PlayerNoticeOverlay.swift:51,88`). 10 s (`BufferingQualityController.swift:70`). | Top left, 480 / 560 (`Skyline.xaml:1471-1500`), blue `#EB1E40AF`. 15 s (`Bale.Core … BufferingQualityController.cs:147`). | |
| Watch Party / Still Watching | Confirmed | `PlayerView.swift:389`; `PlayerViewModel.swift:1666` | absent | |
| Next Up screen | Confirmed | `PlayerView.swift:1080-1546` | 340 epx card (`PlayerPage.xaml:326-341`) | |
| Loading and error | Confirmed | 500 ms delay / minimum (`PlayerLoadingSpinner.swift:8,11`); 960 pt card, radius 28 pt (`TVPlayerErrorCard.swift:30-73`) | 64 epx ring (`Skyline.xaml:1459`), Retry only (`PlayerPage.xaml:246-252`) | |

## 14. Dialogs and global states

| Item | Verdict | tvOS | Bale | Note |
| --- | --- | --- | --- | --- |
| Startup splash | Confirmed | 4 s (1 s with Reduce Motion), width ≤ 440 pt (`Components/StartupSplashView.swift:7,31,41`) | none | |
| Confirmation dialogs | Confirmed | System alerts | `#C7000000` scrim (`Skyline.xaml:1983`) | |
| Picker sheets | Confirmed | `TVSettingsComponents.swift` | `#E0000000` (`Skyline.xaml:3846`) | |
| Global ErrorView | Confirmed | Status-aware, 48 pt icon, Manage Servers (`Components/ErrorView.swift:16-23,77-126`) | Text + Try Again (`DetailPage.xaml:447`) | |
| Loading states | Confirmed | Blank or skeleton. The library and requests skeletons include a small spinner. | ProgressRing | |
| Empty states | Confirmed | 44 pt icon at 30% (`Components/EmptyStateView.swift:29-30`) | Mixed | Bale's per-page coverage was not re-checked. |

## Not checked or limits

- Calendar day-strip / poster / Today sizing (Can't tell).
- Bale's Library flyout follow interval, the Create Profile preview shape, the Search empty-state alignment, and the subtitle-settings preview location were not re-read on the Bale side.
- No live render of either app. Pixel-level judgements come from code values plus the four App Store screenshots. The screenshots were made from a server with an unknown capability set, so server-gated controls (rating, Watch Party, Shuffle, Diagnostics) may be missing from them for that reason alone.
