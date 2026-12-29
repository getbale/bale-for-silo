# Bale UI structure audit, re-judged against tvOS

> **Record.** This audit is of 2026-12-01. The names of C# files, classes, XAML styles and debug switches in it are those of the app that Bale was
> until 2026-12-28; its code is deleted.

Read-only, 2026-12-01. Re-judges the first (Android-judged) structure audit. That audit classified Bale's layout
values only against Android TV. This file classifies them against the Apple TV (tvOS) app, which is now the UI
reference (`AGENTS.md:13-17`).

- Bale `c9f8b11`. Nothing under `Themes/`, `Views/`, `Controls/` or `Services/` changed since the audit's `0f537e6`.
  Bale paths are relative to `src/Bale.Xbox/`.
- silo-apple `b4da090b`. tvOS paths are relative to `iosApp/iosApp/`.
- Units: tvOS points ÷ 2 = Bale epx (960×540). Android TV dp = epx 1:1. Android values come from the original audit
  and were not re-read.
- Ground truth: the App Store screenshots `project-images/app-store/apple-tv/01-04.jpg`. The device frame in them is
  scaled by 0.6875, so 1 epx ≈ 1.375 image px and the frame's left edge is image x = 300.
- Code wins over `docs/skyline-design-guide.md` where the two disagree. The guide is stale in places: dense poster
  208 vs 176 in code, row card gap 24 vs 40, row title 30/700 vs 36 SemiBold (guide §5.6-5.7 vs `Theme/SiloTheme.swift:356`,
  `Components/MediaRow.swift:780-785`, `Theme/Typography.swift:14`).

Verdict words:

- **Matches**: Matches tvOS.
- **Differs → X**: change to tvOS target X.
- **No tvOS equivalent**: keep, with the reason.
- **Android-only input**: an Android D-pad/remote detail. Keep it (AGENTS.md rule).
- **Owner**: tvOS gives a value, but taking it collides with an owner decision. Listed in §6.

---

## 1. Summary

Sections 1–3 capture the audit baseline. The owner’s 2026-12-01 decisions supersede the side-margin targets
and landing-offset proposals there. See §4 and §6 for the implemented Xbox layout.

### How far Bale's layout is from tvOS

Bale is close to tvOS in the **skeleton** and off in many **numbers**.

**The skeleton already matches** (about 45 of ~120 values):

- Top bar: 44 epx sides, 28 top, 32 high, tab gap 4.
- Home marquee at 44 epx.
- Detail: 50 epx inset, 58 epx hero top, 32 epx section gap, 70 epx bottom, 7 epx Trailers header gap.
- Trailer, episode and Home card sizes.
- Library Browse: 108 epx top and the 6 × 130 epx grid with 20/30 gaps.
- Calendar insets, Settings rail 245/26, auth 45/30, profile avatar 110.

**The numbers that are off** fall into five families:

1. **Card focus and captions.**
   - Lift: 1.10 on grids, Collections and Explore-All; 1.04 on episodes; 1.06 on Calendar; 1.05 on Trailers. tvOS
     uses 1.05 everywhere and 1.0 on Trailers.
   - Radius: 8 vs 6.
   - Caption text: 13.3/12 SemiBold vs 12 Medium / 10 Regular.
   - Caption gap: 11/9 vs 11 on Home and 8 on grids and Detail rails.
   - Captions are static, where tvOS dims and brightens them everywhere.
   - Grid and Detail poster captions are left-aligned vs centred.
2. **Headers.** Bale has three Android sizes (15.48 / 18.1 / 18.92 Bold). tvOS uses one 18 epx SemiBold header almost
   everywhere. The exceptions are Requests (15 epx, with an eyebrow) and Collections groups (an 11 epx monospaced
   eyebrow).
3. **Detail supporting rails.** Similar and Collections cards are 130×195 vs 110×165. The header gap is 20 vs 7. Cast
   gap is 22 vs 30, and the Cast header gap is 14 vs 7.
4. **Screens that copied an Android constant tvOS doesn't share.**
   - Person: 50 epx sides vs 40.
   - Profile editor: 80 epx vs 40. Android uses 80 dp, tvOS 80 pt.
   - Personal History: 12 epx vs about 24.
   - Requests right edge: 40 vs 44.
   - Calendar cards: 124/18/1.06 vs 130/20/1.05.
   - Collections page top: 94 vs 130.
   - Profiles: tile gap 14 vs 22.
5. **Vertical rhythm on landings.**
   - Rows start at 270 vs 298 epx, because tvOS applies its 28 epx offset to Home and every library landing.
   - Header → rail is 16 vs 10.
   - Row gap is 14 vs 5.

Most of these are single-token edits once the token block exists. The audit's stage plan still holds. It mainly
changes **which values** each stage writes.

### Corrected "accidental drift" list

| # | Audit item (§3 / Stage 1) | Audit said | Against tvOS | Why (tvOS source) |
|---|---|---|---|---|
| 1 | Detail Episodes right inset `0` (`Themes/Skyline.xaml:503`) | Accidental, fix 0→50 | **Matches tvOS. Do not change.** The fix would move Bale away. | The series episode rail bleeds to the screen edge: `.padding(.trailing, -TVDetailLayout.horizontalInset)` (`tvOS/Screens/Detail/TVSeriesDetailView.swift:941`). Screenshot 03 shows the 5th still cut at the frame edge. |
| 2 | Detail Cast right inset `0` (`Skyline.xaml:509`) | Accidental, 0→50 | **Still a drift → 50 end stop.** | Cast sits inside the 100 pt body padding (`TVSeriesDetailView.swift:312`) with `scrollClipDisabled` (`tvOS/Screens/Detail/TVDetailCastRail.swift:38`). Cards are drawn past 50 at rest (screenshot 02: the 7th circle ends ≈30 epx from the edge), but the scroll stops 50 epx in. Bale's `50,…,50` ContentInset in a full-width ListView reproduces exactly this. |
| 3 | Episodes top inset 10 vs 6 | Accidental | **Still a drift (tvOS 6),** but tied to design-review #4 | `.padding(.vertical, 12)` (`tvOS/Screens/Detail/TVEpisodeRail.swift:394`). Change only together with `DetailSeriesLayoutTests`, because the series first-screen arithmetic (513 epx) uses it. |
| 4 | Trailers header gap 7 on movie and series | Accidental (Android 20 on movie) | **Matches tvOS. Keep 7.** | `TVDetailLayout.sectionHeaderSpacing = 14` (`tvOS/Screens/Detail/TVDetailHero.swift:17`), used by `TVTrailersRail.swift:26,30` for both. |
| 5 | RequestDetail raw 0.18 anchor (`RequestDetailPage.xaml.cs:354`) | Accidental | **Still inconsistent, but the target is open** | tvOS centres a focused poster-rail section (`tvOS/Screens/Detail/TVDetailFocusScroll.swift:72-82`). Request Detail has no custom scroll at all (no `detailFocusScroll` in `Screens/Requests/Detail/RequestDetailView.swift`). Bale's 18% + title-safe guard is Android's anchor plus design-review #4. One helper is right; its value is an owner decision (§6 D7). |
| 6 | Explore-All 1.10 (`Services/CardRailMetrics.cs:33`, `DetailPage.xaml.cs:1021`) | Intentional (Android) | **New drift → 1.05** | `SectionExploreAllCard` uses `TVCardOutlineButtonStyle` (`Components/SectionExploreAllCard.swift:39`), with scale 1.05 (`tvOS/Screens/Components/TVCardFocusStyle.swift:71`). |
| 7 | Catalog grids and Collections at 1.10 | Accidental | **Still a drift → 1.05** | `TVCardFocusStyle.swift:5,71`. Grids use `TVMediaCard` (`tvOS/Screens/Components/TVCatalogGrid.swift:115`). Collection cards use `TVCardOutlineButtonStyle` (`tvOS/Screens/Components/TVCollectionPosterCard.swift:55`). |
| 8 | `FocusCaption` brightening only on Catalog, Collections and Calendar | Accidental | **Still a drift, and bigger:** tvOS also **dims** unfocused captions everywhere | `TVCardFocusStyle.swift:105-129,181-215` (45/32% → 100/92% plus glow and drop). Home uses the same through `Components/MediaCard.swift:690-717`. |
| 9 | Caption gap 9 on Search and Person vs 11 | Accidental, unify on 11 | **Still a drift, but the target is per card family:** Home poster 11, Home landscape 7, grid and Detail poster rails 8, Calendar 8 | `Components/MediaCard.swift:663` (22 pt). `Components/EpisodeThumbCard.swift:62` (14 pt). `TVMediaCard.swift:67` (16 pt). `Screens/Calendar/CalendarEventCard.swift:297` (16 pt). Catalog's 11 becomes 8 too. |
| 10 | `BadgeTemplate` copies, Search caption `LineHeight` | Accidental | Neutral (structure only) | Fold into MediaCard. No tvOS value involved. |
| 11 | Personal History at 12 epx left (`Skyline.xaml:3432`) | Intentional (an Android bug) | **Drift from tvOS → about 24 epx, or 40 if unified** (owner D4) | tvOS History is a pushed `CatalogGrid` page with `SiloTheme.padding` = 48 pt (`Screens/Personal/HistoryView.swift:61`; `Theme/SiloTheme.swift:126`). The system safe area of pushed routes was not confirmed (§8). |
| 12 | Person 50 sides, 20 vertical gap (`Skyline.xaml:3057,3059`) | Accidental → Android 40 / 30 | **Still a drift → 40 / 30** | `Screens/People/PersonDetailView.swift:403,439` (`safePadding` 80 pt). `TVCatalogGrid.swift:41-42` (40/60 pt). |
| 13 | Personal grid row gap 32 vs 30 | Accidental | **Still a drift → 30** | `Screens/Personal/WatchlistView.swift:201` (`spacing: 60`). |
| 14 | Search top 92 vs 94 | Accidental | **Minor drift → 94, only if Search stays under the bar** (owner D5) | tvOS Search is full-screen and opens with `usesTVTopMenuInset: false` (`tvOS/Navigation/TVMainTabView.swift:1775`). Under a bar, tvOS pages use `TVTopMenuLayout.contentTopInset = 188` pt = 94 (`tvOS/Navigation/TVTopMenuBar.swift:37`). |
| 15 | Search `PosterWidth = 135` hard-coded | Accidental | Neutral, already decided | Design-review #3 kept 6 × 135 with balanced 40 epx sides, knowing tvOS differs (5 × 110, `Screens/Search/SearchView.swift:64,345-350`). Use `CatalogGridLayout.Measure`; the values stay. |
| 16 | Three hand-rolled grid key handlers | Accidental | Neutral (code) | `Bale.Core` `CatalogGridNavigation` stays. tvOS's native engine has no equivalent, so this is an Android-only input detail. |
| 17 | Four identical 15.48 header styles | Accidental, unify on 15.48 | **Unify on 18 SemiBold instead** | tvOS headers are 36 pt SemiBold: Home and Library rows (`Components/MediaRow.swift:438`; `Theme/Typography.swift:14`), Person filmography (`PersonDetailView.swift:496`), Search sections (`SearchView.swift:235,261` → `tvOS/Screens/Detail/TVSectionHeader.swift:10`). Collections group headers are **not** in this family (D9). |
| 18 | Cast header inline margin | Accidental | Neutral | |
| 19 | Five inline pickers, 26 value rows, four dialogs, three readers | Accidental (duplication) | Neutral as structure. tvOS changes the **shell values** (§3K, §3L). Readers have **no tvOS equivalent** (D8). | |
| 20 | Collections non-virtualized rows | Note | Neutral | |

**New drifts the audit missed** (every one here was rated Intentional by the audit because it matches Android):

- Home and Library rails and headers: left 44 vs 40 (`MediaRow.swift:424,499`).
- Home row header 15.48 vs 18. Header → rail 16 vs 10. Row gap 14 vs 5.
- Card radius 8 vs 6. Caption font 13.3 SemiBold / 12 vs 12 Medium / 10 Regular.
- Similar and Collections cards 130×195 vs 110×165, gap 20 vs 22, header gap 20 vs 7.
- Cast gap 22 vs 30, Cast header gap 14 vs 7.
- Trailer lift 1.05 vs 1.0. Episode lift 1.04 vs 1.05.
- Calendar cards, gaps, lift and header.
- Requests right edge 40 vs 44, card padding 7 vs 13.
- Request Detail recommendations: card size, gap and header.
- Collections page top 94 vs 130, and its group header style.
- Profiles tile gap. Profile editor sides 80 vs 40.
- Search People rail values.
- Dialog shell values.
All are in §3.

### tvOS token set (short form; full table in §4)

| Token | epx | tvOS source |
|---|---|---|
| `SkylineSafeXChrome` | 44 | `SiloTheme.Skyline.safeAreaX` 88 pt (`Theme/SiloTheme.swift:196`) |
| `SkylineSafeXContent` | 40 | `SiloTheme.safePadding` 80 pt (`SiloTheme.swift:132`) |
| `SkylineSafeXDetail` | 50 | `TVDetailLayout.horizontalInset` 100 pt (`TVDetailHero.swift:10`) |
| `SkylineSafeXAuth` | 45 | 90 pt (`tvOS/Screens/Auth/TVChangeAccountView.swift:71`; `DesignSystem/Marquee/MarqueeLayout.swift:352`) |
| `SkylineSafeXPushed` | 24 | `SiloTheme.padding` 48 pt (`SiloTheme.swift:126`). Pushed catalog pages: History, Section catalog, Collection detail. |
| `SkylineBarTop` / `SkylineBarHeight` | 28 / 32 | `barTopInset` 56 / `barHeight` 64 (`SiloTheme.swift:198,200`) |
| `SkylineTopBarClearance` | 94 | `TVTopMenuLayout.contentTopInset` 188 (`TVTopMenuBar.swift:37`) |
| `SkylineLibraryContentTop` | 108 | `libraryContentTopInset` 216 (`SiloTheme.swift:225`) |
| `SkylineLandingOffset` | 28 | `landingContentVerticalOffset` 56 (`SiloTheme.swift:282`). Owner D2. |
| `SkylineCardGap` | 20 | 40 pt (`MediaRow.swift:782`, `TVCatalogGrid.swift:41`, `Screens/Calendar/CalendarDayShelf.swift:135`) |
| `MediaGridLayout.RowGap` | 30 | 60 pt (`TVCatalogGrid.swift:42`) |
| `SkylineCardRadius` | 6 | `SiloTheme.cornerRadius` 12 (`SiloTheme.swift:11`) |
| `SkylineDetailCardRadius` | 9 | 18 pt (`TVEpisodeRail.swift:579`, `TVTrailersRail.swift:77`) |
| `SkylineCardFocusScale` | 1.05 | `TVCardFocusStyle.swift:5,71` |
| `SkylineSectionHeader` | 18 SemiBold | 36 pt (`Typography.swift:14`; `TVSectionHeader.swift:10`) |
| `SkylineDetailHeaderGap` | 7 | `sectionHeaderSpacing` 14 (`TVDetailHero.swift:17`) |
| `SkylineDetailSectionGap` | 32 | `bodySectionSpacing` 64 (`TVDetailHero.swift:16`) |

---

## 2. What tvOS does differently in structure (context for the tables)

- **Rails draw past their inset.** Every tvOS rail is a scroll view inside the page padding with `scrollClipDisabled()`
  (`MediaRow.swift:499-503`; `TVDetailCastRail.swift:38`; `tvOS/Screens/Detail/TVSimilarRail.swift:91`;
  `Screens/Requests/Components/RequestCardRail.swift:46-48`). Cards are visible out to the screen edges, and the scroll
  ends at the inset.
  - Bale's model is a full-width ListView with `RailLayout.ContentInset`. It is the same thing, so a tvOS inset maps
    1:1 to `ContentInset` left and right.
  - The only true bleed in tvOS is the series episode rail (`TVSeriesDetailView.swift:941`).
- **Every pushed route hides the top bar** (`TVMainTabView.swift:358`; verified comparison §2). Search, Detail, Person,
  History, Section catalog, Collection detail and Settings all render without the bar on tvOS. Bale keeps the bar on
  Search, Calendar, Library Browse, Collections and the inline Personal pages. Those are tvOS root pages too, except
  Search (D5).
- **Two card families.**
  - `MediaCard` / `EpisodeThumbCard` on Home rails: left captions, Home gaps.
  - `TVMediaCard` on grids, Detail poster rails and box sets: centred captions, 8 epx gap.
    (`TVMediaCard.swift:67,262-284`; `MediaCard.swift:663,690-717`.)
  - Pushed catalog pages (History, Section catalog) use the shared `CatalogGrid`, which draws `MediaCard`
    (`Screens/Browse/CatalogGrid.swift:34-44,239`).
- **Focus scrolling is mostly native.** tvOS has explicit anchors only on Detail (`TVDetailFocusScroll.swift`), on
  Calendar (`Screens/Calendar/CalendarView.swift:353,398-417`) and in the Home band's view-aligned scrolling
  (`tvOS/Components/TVSkylineSectionFeed.swift:168-187`). UWP has no comparable engine, so Bale's explicit
  pin/anchor helpers stay as Android-only input details. Only their target positions are compared.

---

## 3. Per-group tables

Abbreviations: **L/R/T/B** = left/right/top/bottom. "Bale now" cites `Themes/Skyline.xaml` as `Sx:line`.

### 3A. Page insets and top clearance

| Page / value | Bale now | Android TV | tvOS target | Verdict |
|---|---|---|---|---|
| Top bar sides | 44 (`ShellPage.xaml:50`) | 44 | 44: `safeAreaX` (`TVTopMenuBar.swift:303`; screenshot 01 wordmark at ≈44) | Matches |
| Top bar top / height | 28 / 32 | 28 / 32 | 28 / 32 (`SiloTheme.swift:198,200`) | Matches |
| Tab gap | 4 (`ShellPage.xaml:63`) | 4 | 4: `tabSpacing` 8 (`SiloTheme.swift:202`) | Matches |
| Home / Library marquee left | 44 (`BrowsePage.xaml:171`) | 44 | 44 (`tvOS/Components/TVFocusMarquee.swift:1307`) | Matches |
| Home / Library rows L / R (header and rail) | 44 / 40 (`Sx:418,425`) | 44 / 40 | **40 / 40**: header and strip `safePadding` (`MediaRow.swift:424,499`); screenshot 01 cards start at ≈40 | Differs → L 40. Owner D1 (title-safe 48). |
| Home / Library vertical offset | none (AGENTS deviation) | Home 28, Library 0 | **28 on Home and every library landing** (`TVSkylineSectionFeed.swift:105,161`; `SiloTheme.swift:282`) | Owner D2 |
| Rows top (band) | 270 (`BrowsePage.xaml:188`) | — | **298**: 50% band + 28 (`TVSkylineSectionFeed.swift:154-161`) | Follows D2 |
| Requests hub rows L / R | 44 / 40 (inherits `Sx:418`) | 44 / 40 | **44 / 44**: header and strip `safeAreaX` (`tvOS/Screens/Requests/TVRequestsPage.swift:287,295`) | Differs → R 44 |
| Library Browse grid | `40,108,20,40` + 20 item gap (`Sx:3320`) | same | L 40 (`tvOS/Screens/Libraries/TVLibraryGridView.swift:190,235`), top 108 (`TVLibraryTypeTabView.swift:117`; `SiloTheme.swift:225`). The grid column ends at the A–Z rail + 16 (`TVLibraryGridView.swift:98-108`). | Matches (L, T). The R side follows the A–Z rail item (verified comparison #9). |
| Library Browse toolbar → grid | (toolbar inside the header) | — | 16: VStack 32 pt (`TVLibraryGridView.swift:166`) | **Stage 4:** 16 (was 30 + 13 headroom) |
| Library Collections | `40,94,20,40` (`Sx:3354`) | same | L/R 40; **top 108 + 22 = 130**: 216 pt spacer + 44 pt stack gap (`tvOS/Screens/Libraries/TVLibraryCollectionsView.swift:33-35,130`) | Differs → top 130 (or 108 + 22 gap as tokens) |
| Calendar | sides 40, top 94 (`Sx:2654-2656`) | 40 / 94 | 40 / 94 (`CalendarView.swift:201,218`). Filter → strip → shelves 15 (30 pt) vs Bale 8. | Insets match. The section gap differs → 15. |
| Search | `40,92(90+2),26,40` (`SearchPage.xaml:48`) | 40 / 24 | Full screen (no bar). Content 104 epx in: a 110 pt safe pad around a centred 1600 pt column, + 48 pt (`SearchView.swift:52,58-64,345-350`). | Owner, decided: design-review #3 keeps 40/40. Top: D5. |
| Detail / Request Detail sides | 50 / 50 | 50 | 50 (`TVDetailHero.swift:10,222`; `TVSeriesDetailView.swift:312`; `RequestDetailView.swift:287`) | Matches |
| Detail hero top | 58 leaf / 33 series (design-review #4) | 58 / lift 16 at Large | 58 (`TVDetailHero.swift:14`). Series lift 16 only at Large (`:20-25`). | Matches (leaf). Series 33 is a recorded title-safe deviation: keep. |
| Detail page bottom | 70 | 70 | 70: `pageBottomPadding` 140 (`TVDetailHero.swift:18`) | Matches |
| Person | `50,24,30,36` (`Sx:3057`) | 40 / 30 V | **L/R 40, top 24, bottom 36** (`PersonDetailView.swift:403-404,439-441`) | Differs → 40 (sides) |
| Catalog / Collection detail (pushed) | `40,30,20,40` (`Sx:3316`) | 40 | **24** sides, 8 top under a system nav title (`Screens/Sections/SectionCatalogView.swift:95-96`; `Screens/Collections/CollectionsView.swift:403-404`) | Owner D4 (24 literal vs a uniform 40). Safe area unverified (§8). |
| Personal History (secondary) | **`12,18,20,40`** (`Sx:3432`) | 12 (bug) | ≈24 (`HistoryView.swift:61-62`) | Differs: 12 is wrong either way. Owner D4 for 24 vs 40. |
| Watchlist / Favorites (inline) | `40,12,20,24` + 94 top (`Sx:3415`) | 40 | 40 sides, 94 top, 64 pt title (`WatchlistView.swift:193-197,239-241`; `Screens/Personal/FavoritesView.swift:560-561`) | Matches (insets). Columns differ: §3H. |
| Settings / Server list | `44,40,44,40` + 12 rail bottom (`Sx:3862,3864-3868`) | 44 / 40 | 44 sides; **top 24, bottom 22**, + 12 rail bottom (`tvOS/Screens/Settings/TVSettingsView.swift:175-177,206`; `Screens/Servers/ServerListView.swift:107`) | Sides match. Top/bottom differ → 24/22, but whether tvOS adds the system safe area here is unverified (§8). Settings content was title-safe checked (design-review); keep until D1. |
| Home Sections editor | centred 560, `36,18` (`Sx:4146`) | same | No list editor. tvOS has a full-screen visual overlay at 44 sides, 26 top, 22 bottom, opened from Settings (`tvOS/Screens/Home/TVHomeCustomizeOverlay.swift:251-253`) | No tvOS equivalent (different design; verified comparison §3). Keep until that redesign. |
| Main (auth) / Change Account | `45,30` (`Sx:2238`) | 45 / 30 | 45 / 30 (`MarqueeLayout.swift:352-353`). Change Account bottom 22 (`TVChangeAccountView.swift:71-73`). | Matches (Change Account bottom 30 vs 22: minor, optional) |
| Profiles picker | `44,30` (`ProfilesPage.xaml:14`) | 44 | **40** sides (tile row 80 pt), 30 vertical (`Screens/Profiles/ProfileSelectionView.swift:315,328`) | Differs → 40 |
| Profile editor | **`80,60,80,0`** (`Sx:4644`) | 80 / 60 dp | **40 / 30** (80 pt / 60 pt: `Screens/Profiles/CreateProfileView.swift:156-157,173-174`) | Differs → 40 / 30. Bale copied the dp number, which is half that in points. |

### 3B. Home, Library and Requests rails (R1, R10)

| Value | Bale now | Android TV | tvOS target | Verdict |
|---|---|---|---|---|
| Card sizes | poster 88×132, landscape 180×101.25 (`Views/BrowseViews.cs:16-21`) | same | dense poster 176 pt = 88 (`SiloTheme.swift:356`), thumb 360×200 = 180×100 (`:154-156`). Screenshot 01: 180 wide. | Matches (101.25 vs 100: aspect, negligible) |
| Card gap | 20 (`Sx:378`) | 20 | 20: 40 pt (`MediaRow.swift:780-785`; screenshot 01 ≈20) | Matches |
| Rail vertical padding | 7 / 7 (`Sx:418`) | 7 | 7: `rowBandCardVerticalPadding` 14 (`SiloTheme.swift:351`). Requests: 13 = 14+12 pt (`TVRequestsPage.swift:296`). | Home matches. Requests differs → 13. |
| Header → rail | 12 spacing + 4 header bottom = 16 (`Sx:420,425`) | 16 | **10**: 20 pt (`MediaRow.swift:756-761`). Requests 2: 4 pt (`TVRequestsPage.swift:285`). | Differs → 10 (Requests → 2 + its 13 padding) |
| Row → row | 14 margin (`Sx:420`) | 14 | **5**: `rowBandPreviewSpacing` 10 (`SiloTheme.swift:347`) | Differs → 5 (the 7+7 card padding still separates rows) |
| Header type | 15.48 SemiBold (`Sx:427-431`) | 18 sp × 0.86 | **18 SemiBold**: `siloHeadline` 36 (`MediaRow.swift:438`; `Typography.swift:14`). Requests 15 SemiBold + 8.5 Bold eyebrow tracked 1.6 pt at 55% (`RequestCardRail.swift:68-76,103-124`). | Home differs → 18. Requests matches (15.48 ≈ 15). |
| Header icon gap | 8 (icon box) | 8 | 7: 14 pt (`MediaRow.swift:772-777`), icon 16 (32 pt) | Minor → 7 |
| See-all button | shown (`BrowsePage.xaml:102`) | yes | none on tvOS: the Explore-All end card only (`MediaRow.swift:401-404`) | Differs (behaviour; verified comparison §3) |
| Explore-All lift | 1.10 (`CardRailMetrics.cs:33`) | 1.10 | 1.05 (`SectionExploreAllCard.swift:39`) | Differs → 1.05 |
| Focus scroll | row top pinned at 270 | — | row top at the band top (298), view-aligned (`TVSkylineSectionFeed.swift:168-187`) | Android-only input (helper stays). Target follows D2. |

### 3C. Detail rails (R2-R7)

| Value | Bale now | Android TV | tvOS target | Verdict |
|---|---|---|---|---|
| **Episodes** inset L,T,R,B | `50,10,0,6` (`Sx:503`) | 50,6,50,6 | L 50 + ≈5.5 hover inset (`TVEpisodeRail.swift:4-7,386-389`). T/B 6 (`:394`). **R: bleed to edge** (`TVSeriesDetailView.swift:941`). | R matches (keep 0). T differs → 6, but only with D-review-#4 tests. |
| Episode card | 180×101, radius 9, gap 20 (`Sx:451-452`; `DetailPage.xaml:328`) | 180×101, 20 | 180×100 (`SiloTheme.swift:154-156` via `TVSeriesDetailView.swift:929-931`), radius 9 (18 pt, `TVEpisodeRail.swift:579`), gap 20 (40 pt, `:931`) | Matches |
| Episode lift | 1.04 (`CardRailMetrics.cs:17`) | 1.04 | 1.05, a 300 ms smooth curve (`TVEpisodeRail.swift:538-543` → `tvCardLift`, `TVCardFocusStyle.swift:150-153`) | Differs → 1.05 |
| Episode caption | gap ?, type 9-9.9 (store-readiness) | — | gap 9 (18 pt), title 10 SemiBold, meta 8.5 Medium (`TVEpisodeRail.swift:750-767,884-892`) | **Done (D10):** 10 SemiBold / 8.5 Medium |
| Season tabs | gap 6, `50,4,50,4` (`DetailPage.xaml:302-321`) | 6, 50 | gap 6 (12 pt), vertical 2 (`TVSeriesDetailView.swift:686,724`). Tabs → rail 7 (14 pt, `:651`). | Gap matches. Vertical spacing: check against the rail arithmetic. |
| **Cast** inset | `50,12,0,12` (`Sx:509`) | 50,12,50,12 | L/R 50 (end stop), T/B **6** (`TVDetailCastRail.swift:34`) | Differs → R 50, T/B 6 |
| Cast card / gap | 100 circle, gap 22 (`DetailPage.xaml:384`) | 100, 22 | 100 (200 pt), **gap 30** (60 pt) (`TVDetailCastRail.swift:15-16`; screenshot 02 ≈30), lift 1.05 (`:67`) | Size matches. Gap differs → 30. |
| Cast header → rail | 14 (`DetailPage.xaml:378-379`) | 14 | 7 (`TVSeriesDetailView.swift:1489`; `tvOS/Screens/Detail/TVMovieDetailView.swift:473`). Series adds 10 above the Cast section (`TVSeriesDetailView.swift:1501`). | Differs → 7 |
| **Similar** card | 130×195, gap 20, `50,0,50,24` (`Sx:2938-2955`) | 130×195, 20, B 24 | **110×165** (220 pt), **gap 22** (44 pt), T/B 6 (`TVSimilarRail.swift:33-35,85`) | Differs → 110 / 22 / 6 |
| Similar header → rail | 20 (`DetailPage.xaml:428`) | 20 | 7 (`TVSimilarRail.swift:36,60`) | Differs → 7 |
| **Collections** preview / Also in | 130×195, gap 20; B 24 / 0 (`Sx:2955,2965`) | same | 110, 22, T/B 6, header 7 (`tvOS/Screens/Detail/TVItemCollectionsRow.swift:25-27,70,76`) | Differs → same as Similar |
| Collections card lift | 1.05 + Explore-All 1.10 | same | 1.05 ring (`TVMediaCard.swift:78`), Explore-All 1.05 (`TVItemCollectionsRow.swift:106`) | Explore-All differs → 1.05 |
| **Trailers** | 235×132, radius 9, gap 24, `50,6,50,6`, header 7 (`Sx:2932-2949`) | same, header 7/20 | 235×132, radius 9, gap 24, T/B 6, header 7 (`TVTrailersRail.swift:24-26,75-77`) | Matches |
| Trailer lift | 1.05 (`DetailPage.Sections.cs:204`, per verified comparison) | 1.05 | **1.0** on movie and series (`TVMovieDetailView.swift:465`; `TVSeriesDetailView.swift:1474`) | Differs → 1.0 |
| Trailer caption | — | — | centred, 10.5 SemiBold / 8.5 Medium, gap 7 (`TVTrailersRail.swift:101-112`) | Check in Stage 3 (not measured in Bale) |
| Section gap / bottom | 32 / 70 | 32 / 70 | 32 / 70 (`TVDetailHero.swift:16,18`) | Matches |
| Section order (series) | Cast, Collections, Trailers, Similar | — | Episodes, Cast, Collections, Trailers, Similar, Details (`TVSeriesDetailView.swift:302-309`). The movie order is Cast, Trailers, Box Set, Collections, Similar, Details (`TVMovieDetailView.swift:121-139`). | Movie order differs (Trailers before Collections): owner check |

### 3D. Other rails (R8, R9, R11)

| Value | Bale now | Android TV | tvOS target | Verdict |
|---|---|---|---|---|
| Search People inset | `40,12,40,4`, parent bleed (`Sx:447`; `SearchPage.xaml:70`) | same | the Cast rail inside the Search column: T/B 6 (`SearchView.swift:259-263`) | Follows D5 / design-review #3 (keep 40). T/B → 6. |
| Search People gap / header | 22; inline 15.5 / 18.9 SemiBold (`SearchPage.xaml:71,76`) | 22, 18 sp | **30**; `TVSectionHeader` **18** SemiBold, header gap **7** (`SearchView.swift:260-261`; `TVDetailCastRail.swift:16`) | Differs → 30 / 18 / 7 |
| Calendar card | 124×186 (`Sx:2831-2835`) | 124×186 | **130×195**: `posterCardWidth` × size (`Screens/Calendar/CalendarEventCard.swift:38-42`) | Differs → 130×195. This settles the verified comparison's "Can't tell". |
| Calendar gap / lift | 18 / 1.06 (`Sx:2838`; `CardRailMetrics.cs:18`) | 18 / 1.06 | **20 / 1.05** (`CalendarDayShelf.swift:133-139`; `CalendarEventCard.swift:297-302` `TVCardOutlineButtonStyle`) | Differs |
| Calendar inset T/B | `40,8,40,4` | same | 40 sides, T/B **12** (24 pt, `CalendarDayShelf.swift:80,84,141-147`) | Differs → 12/12 |
| Calendar header → rail | 12 (`SkylineCalendarControlGap`, `Sx:2663`; `CalendarPage.xaml:65`) | 12 | 10 (20 pt, `CalendarDayShelf.swift:125-131`) | Differs → 10 |
| Calendar header | 18.92 Bold (`Sx:2826-2830`) | 22 sp Bold | **18 SemiBold** (`CalendarDayShelf.swift:32`) | Differs → 18 SemiBold |
| Calendar shelf → shelf | 8 (`SkylineCalendarShelfGap`, `Sx:2666`; `CalendarPage.xaml:153`) | — | 18: 30 pt stack + 6 pt shelf bottom (`CalendarView.swift:194,255,340-345`), plus the 12 card padding above | Differs → 18 (the audit's "Spacing=18" was wrong) |
| Request Detail recs inset | `50,8,50,8` (`Sx:4255`) | 50, 8 | 50; padding 12 pulled back to net 0 (`RequestCardRail.swift:14,37-52`) | Differs → T/B 0 (the focus envelope comes from RailLayout) |
| Request Detail recs card / gap | 88×132 / 20 (`Sx:4257`) | 88, 20 | **110** (220 pt) / **16** (32 pt) (`RequestCardRail.swift:9-10`) | Differs |
| Request Detail recs header | 18.1, gap 20 (`Sx:4434`) | 21 sp, 20 | **15 SemiBold** (`RequestsSectionHeader`), gap **10** (`RequestDetailView.swift:503-505`; `RequestCardRail.swift:11`) | Differs |

### 3E. Card shape and focus (all card templates)

| Value | Bale now | Android TV | tvOS target | Verdict |
|---|---|---|---|---|
| Poster / Home card radius | 8 (`Sx:72`) | 8 | **6**: `cornerRadius` 12 pt (`SiloTheme.swift:11`; `TVMediaCard.swift:221`; `EpisodeThumbCard.swift:181`) | Differs → 6 |
| Detail episode / trailer radius | 9 | 9 | 9 | Matches |
| Lift: rails, Home, Search, Person, Requests | 1.05 (`CardRailMetrics.cs:16`) | 1.05 | 1.05 | Matches |
| Lift: Catalog grids, Collections | 1.10 (`CatalogGridPage.xaml.cs:357`; `LibraryCollectionsPage.xaml.cs:188`) | 1.05 | 1.05 | Differs → 1.05 |
| Lift: Explore-All | 1.10 | 1.10 | 1.05 | Differs → 1.05 |
| Lift: Episodes / Calendar / Trailers | 1.04 / 1.06 / 1.05 | same | 1.05 / 1.05 / **1.0** | Differs |
| Ring | 2 px white 70% (`CardFocus.cs:8`) | same | 4 pt = 2 epx, white 70% (`TVCardFocusStyle.swift:62-65`) | Matches |
| Focus timing | 120 ms (`CardFocus.cs:17`) | — | 120 ms ease-out (`TVCardFocusStyle.swift:49`; `SiloTheme.swift:178`) | Matches |
| Profile tile lift | (not measured) | — | 1.12 (`Screens/Profiles/ProfileTile.swift:36`) | Check in Stage 3 |

### 3F. Captions

| Value | Bale now | Android TV | tvOS target | Verdict |
|---|---|---|---|---|
| Home poster gap | 11 (`Views/BrowseViews.cs:164`) | 11 | 11: 22 pt (`MediaCard.swift:663`) | Matches |
| Home landscape gap | 7 | 7 | 7: 14 pt (`EpisodeThumbCard.swift:62`) | Matches |
| Grid / Detail poster rail gap | 11 Catalog (`Sx:3322`), 9 Search / Person (`SearchPage.xaml:115`; `Sx:3065`), 11 Detail | 11 | **8**: 16 pt (`TVMediaCard.swift:67`) | Differs → 8 |
| Calendar gap | 8 (`SkylineCalendarCaptionGap`, `Sx:2667`) | 8 | 8: 16 pt (`CalendarEventCard.swift:297`) | Matches |
| Title / subtitle type | 13.3 SemiBold / 12 (`Sx:96-97`) | 15.5 / 14 sp × 0.86 | **12 Medium / 10 Regular**: 24 / 20 pt (`Typography.swift:22,25`) | **Done (D10):** 12 Medium / 10 Regular (below Microsoft's 12 epx non-critical guidance). |
| Title → subtitle line gap | (line heights) | — | 2: 4 pt (`MediaCard.swift:694`; `TVMediaCard.swift:265`) | → 2 |
| Alignment | left everywhere | left | Home left (`MediaCard.swift:700,708`); **grids, Detail poster rails, box sets centred** (`TVMediaCard.swift:271,279,284`). Pushed catalog pages left (`CatalogGrid.swift:239`). | Differs on grids and Detail poster rails → centred. Owner D3 (per family vs unify). |
| Focus treatment | static 78%/70% on Browse/Search/Detail/Person; bright overlay on Catalog/Collections/Calendar | static | **dim 45/32% → 100/92% + glow + drop**, on every family (`TVCardFocusStyle.swift:105-129,181-215`; `MediaCard.swift:690-717`; `CalendarEventCard.swift:309-312`) | Differs → one treatment everywhere |

### 3G. Section headers and eyebrows (H1-H8)

| Style | Bale now | Android TV | tvOS target | Verdict |
|---|---|---|---|---|
| H1 Browse / Requests row header | 15.48 SemiBold, `44,0,40,4` (`Sx:424-431`) | 18 sp × 0.86 | Home and Library **18 SemiBold**, inset 40 (`MediaRow.swift:424,438`). Requests **15 SemiBold** + eyebrow, inset 44 (`TVRequestsPage.swift:285-287`; `RequestCardRail.swift:68-76`). | Home differs → 18. Requests matches. |
| H2 Search People (inline) | 15.5 / 18.9, `40,0,40,4` (`SearchPage.xaml:71`) | 18 sp | 18 SemiBold (`TVSectionHeader.swift:10`) | Differs → shared 18 style |
| H3 Person filmography | 15.48 (`Sx:3141-3147`) | 18 sp | 18 SemiBold + count caption 11 (`PersonDetailView.swift:494-503`) | Differs → 18 |
| H4 Collections group header | 15.48 SemiBold, `0,0,20,34` + Y 10 (`Sx:3366-3370`) | 18 sp | **11 epx monospaced, uppercase, tracking 0.26 em, 38% white**; header → grid 10; group gap 22 (`TVLibraryCollectionsView.swift:77-91`; `SiloTheme.swift:377`) | Differs → the eyebrow family (D9) |
| H5 Detail section header | 18.1 SemiBold, inset 50 (`Sx:875-881`) | 21 sp × 0.86 | 18 SemiBold (`TVSectionHeader.swift:10`) | Matches |
| H6 Calendar day header | 18.92 Bold (`Sx:2826`) | 22 sp Bold | 18 SemiBold (`CalendarDayShelf.swift:32`) | Differs → 18 SemiBold |
| H7 Catalog title | 24.08 Black (`Sx:3335-3339`) | 28 sp × 0.86 | Watchlist / Favorites **32 Bold** (64 pt; `WatchlistView.swift:197`; `FavoritesView.swift:538`). Library grid header 32 Bold (`TVLibraryGridView.swift:312`). Pushed pages use the system nav title. | Differs → 32 Bold for root personal pages. Pushed pages: no tvOS equivalent (keep). |
| H8 Settings group | 12.04 SemiBold, spacing 71, `12,8,0,2` (`Sx:4040-4043`) | — | 9.5 SemiBold, tracking 1.2 pt, secondary; padding 12 / T 13 / B 3 (`tvOS/Screens/Settings/TVSettingsComponents.swift:429-442`) | **Done (D10):** 9.5 SemiBold tracked |
| H8 Library cascade / dropdown header | 12.04 Medium, tracking 107, 38% (`Sx:3750-3754`) | — | 7 monospaced, tracking 0.26 em, 38% (`TVTopMenuBar.swift:978-994`; `SiloTheme.swift:232`) | **Done (D9, D10):** 7 mono tracked |
| H8 Profile section, Home sections, More actions | 3 separate styles (`Sx:4152,4655`; `DetailPage.xaml:464`) | various | More actions: a 280 epx popover, not a modal (verified comparison §5). Home sections: no equivalent. | Unify the style key. The values wait for D8/D9. |

### 3H. Grids (G1-G6)

| Value | Bale now | Android TV | tvOS target | Verdict |
|---|---|---|---|---|
| Library Browse / Catalog grid | 6 cols, ≈130 wide, gaps 20/30, 1.10 | 6, 20/30, 1.05 | 6 fixed 130×195 (260 pt), gaps 20/30, 1.05; 5 cols at Large (`TVCatalogGrid.swift:24-61`; `Components/AdaptiveLayout.swift:46-58`). 6×130 + 5×20 = 880 = 960 − 2×40, an exact fit. | Matches except the lift → 1.05 |
| Library Collections grid | 6 cols, `0,0,20,30`, 1.10 | 6, 20/30 | 6 flexible, 20/30, 1.05 (`SiloTheme.swift:372-374`; `TVCollectionPosterCard.swift:55`) | Matches except the lift |
| Search results | 6 × 135×202.5, gaps 14 / ≈20 (`SearchPage.xaml.cs:27`; `SearchPage.xaml:110`) | 6 adaptive, 14/20 | up to 6 × 110 (220 pt) in a 752 epx column → 5 fit; gaps 20/30 (`SearchView.swift:281-291,345-350`; `TVCatalogGrid.swift:41-42,50-61`) | Owner, decided (design-review #3). Gaps could still move to 20/30: D5. |
| Person filmography | 6 cols, gaps 20/**20** (`Sx:3059`) | 30 V | `TVCatalogGrid` 6 × 130, gaps 20/30, 1.05 (`PersonDetailView.swift:423-437`) | Differs → 30 V |
| Person header → grid | (header margins) | — | head → filmography 24 (48 pt); title → filters 10; block → grid 14 (`PersonDetailView.swift:402,406,493`) | **Stage 4:** 24 / 10 / 14 (block → grid was 24 + 13 headroom) |
| Watchlist / Favorites (inline personal) | 6 cols, `0,0,20,32` (`Sx:3464`) | 6, 30 | **8 cols × 88** (dense poster), gaps 20/30, `MediaCard` (`WatchlistView.swift:38-43,201,249-252`; `FavoritesView.swift:331-335,548-550`) | Differs. Owner D6 (8 dense vs 6). Row gap → 30 either way. |
| History / Section catalog / Collection detail (pushed) | 6 cols, 40 or 12 sides | 6 | 6 flexible (≈135 wide at 24 sides), gaps 20/30, `MediaCard` left captions (`CatalogGrid.swift:34-44`) | Columns and gaps match. Sides: D4. |
| Profiles picker | ≤6 cols × 128, item `7,16,7,18` → gap 14 H / 34 V (`Sx:2157`; `ProfilesPage.xaml:23-96`) | 128, 14 | ≤6 fixed **120** (240 pt), gap **22** H / **30** V, tile 110 (`ProfileSelectionView.swift:716-725`; `ProfileTile.swift:30`) | Differs → 120 / 22 / 30 |
| Profile editor avatars | 6 cols, gap 6 (`Sx:4781`) | 6 | 6 flexible, gap 7 (14 pt, `CreateProfileView.swift:251-252`) | Minor → 7 |

### 3I. Non-card horizontal lists (N1-N17)

| List | Bale now | Android TV | tvOS target | Verdict |
|---|---|---|---|---|
| N1 Top-bar tabs | 4 | 4 | 4 | Matches |
| N2 Detail hero actions | 9 | 9 | 9: 18 pt with `stabilizesFocusMotion` (`tvOS/Screens/Detail/TVDetailActions.swift:518`; screenshot 02 ≈9) | Matches |
| N3 Season tabs | 6 | 6 | 6 (`TVSeriesDetailView.swift:686`) | Matches |
| N4 Search filter chips | gap 12, always shown | 12 | Segmented 380 epx picker, shown only with a query (`SearchView.swift:28-43`) | No tvOS equivalent as chips (D5) |
| N5 Person filter chips | 8 | 8 | 4: 8 pt (`PersonDetailView.swift:775`) | Differs → 4 (minor) |
| N6 Person badges | 6 | 6 | 6: 12 pt (`PersonDetailView.swift:470`) | Matches |
| N7 Calendar filter pills | gap 6, capsule padding 6 | 6 / 6 | **3 / 3** (6 pt each, `Screens/Calendar/CalendarFilterBar.swift:157-171`), segment height 27, label 11 SemiBold (`:174-196`) | Differs → 3 / 3 |
| N8 Calendar day strip | gap 10 | 10 | **5**: 10 pt; strip parts 9; day lift 1.06 (`Screens/Calendar/CalendarWeekStrip.swift:191-192`, `:296-330`) | Differs → 5 |
| N9 Calendar empty / error actions | 10 | 10 | (ErrorView / EmptyStateView) | No direct equivalent: keep |
| N10 Personal media kinds | 8 | 8 | Favorites sections, HStack 14 pt = 7 (`FavoritesView.swift:568`) | **Stage 4:** 7 |
| N11 Library toolbar pills | `SkylineLibraryControlsRowStyle` 8 | — | `TVBrowseControlRow` HStack 16 pt = 8 (`TVBrowseFilterUI.swift:32`) | Matches (checked in Stage 4) |
| N12 Request Detail actions | 9 | 9 | 9: 18 pt (`RequestDetailView.swift:297`) | Matches |
| N13 Profiles footer / Remember | 10 / 11 | 10 | 10: 20 pt (`ProfileSelectionView.swift:719`) | Matches (unify 11 → 10) |
| N14-N16 Editor, Home sections, Main | 4 / 8 / 7 / 8 / 11 | Android | Profile create preset row 7 (14 pt, `CreateProfileView.swift:225`). Home sections: no equivalent. | Keep (Android-only screens or not compared) |
| N17 Dialog actions | 8 (Connection) / 12 | 8 / 12 | **8**: 16 pt (`TVSettingsComponents.swift:521`) | Differs → 8 everywhere |

### 3J. Scroll anchors

| Surface | Bale now | Android TV | tvOS target | Verdict |
|---|---|---|---|---|
| Home / Library / Requests rows | `RowsScroller.ChangeView` pins the row top at 270 | Home row pin | View-aligned rows, band top at 298 (`TVSkylineSectionFeed.swift:154-187`) | Android-only input (keep helper). Position: D2. |
| Detail series first screen | pinned hero / tabs / episodes | same | pinned (`TVSeriesDetailView.swift:42-72`, design-review #4) | Matches |
| Detail supporting sections | 18% + 27 epx title-safe guard (`Bale.Core` `DetailFocusScroll`) | 18% | **centre the focused section** (`TVDetailFocusScroll.swift:72-82`); series uses the same through `supportingRailDidFocus(centerFirstSection:)` (`TVSeriesDetailView.swift:1402-1410`) | Owner D7 |
| Request Detail recommendations | raw 0.18 (`RequestDetailPage.xaml.cs:354-358`) | 18% | native reveal, no custom anchor | Use the same helper as Detail (D7) |
| Calendar shelves | top-pin on every shelf entry (`CalendarPage.xaml.cs:693-699`) | — | **bottom-align on shelf-to-shelf moves**; top on day select / strip (`CalendarView.swift:353,398-417`) | Differs → bottom-align (the focus model is already a tvOS deviation in AGENTS.md) |
| Settings detail | 30% pivot (`SettingsFocusScroll`) | — | native | Android-only input: keep |
| Library Collections | 12% / 22% gutters (`LibraryCollectionsGrid.ScrollDistance`) | — | native | Android-only input: keep |

### 3K. Dialog, picker and reader shells

| Value | Bale now | Android TV | tvOS target | Verdict |
|---|---|---|---|---|
| Confirm dialog kind | 4 custom `UserControl`s | TvDialog | `TVSettingsConfirmationOverlay` for sign-out / remove account, remove server and diagnostics (`Components/AccountRemovalConfirmation.swift:23`; `ServerListView.swift:28`). System `.alert` elsewhere: request cancel, reset subtitles (`TVRequestsPage.swift:316-330`; `TVSubtitleSettingsView.swift`). | Unify on one control with the overlay's values (system alerts have no UWP twin) |
| Scrim | #C7 black, 78% (`Sx:1983`) | 78% | 62% black (`TVSettingsComponents.swift:503`) | Differs → #9E000000 |
| Card width | 470 / 640 Sign-out (`Sx:1985-1994`) | 470 / 640 | content-sized: buttons 130 each (160 with three), 8 gap, 24 side padding → about 316-540. Message max 410 (`TVSettingsComponents.swift:516,528,557,581-583`). | Differs → content-sized with a 410 max text column |
| Radius / padding | 22 / `32,30,32,28` (`Sx:2017-2027`) | 22 | **15** (30 pt) / **24 H, 21 V** (`TVSettingsComponents.swift:557-560`) | Differs |
| Title / message | 20.64 Bold / 12.9 at 60% (`Sx:2030-2043`) | — | **19 SemiBold / 11**, secondary, centred (`TVSettingsComponents.swift:506-517`). Title → buttons 14. | **Done (Stage 6 + D10):** 19 SemiBold / 11 |
| Buttons | 44 high capsule, 26 padding (`Sx:2050-2056`) | 44 capsule | fixed 130 width, Settings pane-row style (pad 12 / 8.5, radius 7), label 12 SemiBold (`TVSettingsComponents.swift:521-552,249-262`) | Differs |
| Picker sheet card | 380 wide, max 460, radius 15 (`Sx:4108-4110`) | 380 | 380 (760 pt), **max 380 high**, min 195, radius 15, padding 15 (`TVSettingsComponents.swift:685-690,709,801`) | Width and radius match. Height → max 380. Padding → 15. **Done in Stage 2.** |
| Picker scrim | #E0 black, 88% (`Sx:3855`) | — | `siloBackground` 88% (`TVSettingsComponents.swift:683`) | Matches |
| Picker title / rows | header `18,16,14,12`; options `12,10` gap 4; option `12,8` (`Sx:4112-4125`) | — | title 21 Bold; header → list 9; rows gap 5; row pad 12 / 8.5; label 13.5; detail 10 at 72% (`TVSettingsComponents.swift:711-768,894-903`) | **Done (Stage 2 + D10):** detail 10, "Choose an option" 9.5, hint 8.5 Medium. The 12 / 8.5 row padding counts from the row's edge, so it is a 1 epx border plus 11 / 7.5 in UWP. |
| Text reader modals (Synopsis ×2, Bio) | 3 inline modals | Android dialogs | **none**: synopsis 3 lines, not focusable (`tvOS/Screens/Detail/TVHeroSynopsis.swift:4-22`); bio 7 static lines (`PersonDetailView.swift:459-466`) | D8 amendment (owner 2026-12-02) restores the reader on Detail for every non-empty synopsis, a Bale deviation from tvOS (whose reader was removed as a side fix in silo-apple `89c015ca`, not a design decision). |
| More actions | 380 centred modal over #C7 (`DetailPage.xaml:451-525`) | modal | 280 epx side-anchored popover with submenus (`tvOS/Screens/Detail/TVActionPopoverMenu.swift:54`) | Differs (structure). Out of scope here; listed for D8. |

### 3L. Settings rows

| Value | Bale now | Android TV | tvOS target | Verdict |
|---|---|---|---|---|
| Rail / gap | 245 / 26 (`Sx:3856,3860`) | 245 / 26 | 245 / 26 (`TVSettingsView.swift:145-148`) | Matches |
| Value row | height 38, pad 12, radius 7, label 12.9, value 12.9 at 68% (`Sx:3880-3887,3969-3975`) | Android | pad 12 / 8.5 (≈33 high), radius 7, label 13, value 12 (`TVSettingsComponents.swift:249-262,306-324`) | Padding / radius / sizes ≈ match. Height 38 vs ≈33: owner D10 (Microsoft's 32 epx interactive minimum is met either way). Stage 2 made every value and action row one control, `Controls/SettingsValueRow`, with these values unchanged. |
| Rows gap / groups gap | 4 / 10 (`Sx:4038-4039`) | — | one `VStack(spacing: 8)` per pane (`TVGeneralSettingsView.swift:28`, `TVPlaybackSettingsView.swift:18`, `TVSubtitleSettingsView.swift:18`, `TVSettingsView.swift:504`): 4 between rows, footers and groups; section header padding T 13 B 3 (`TVSettingsComponents.swift:439-441`); pane header → rows 13 (`TVSettingsView.swift:428-432`), 9 on Accounts (`TVAccountsSettingsView.swift:37-39`) | **Done in Stage 2:** groups 4, header margin `12,13,0,3`, pane header 13 (Accounts 9) |
| Rail rows | (rail styles) | — | pad 10 / 7.5, radius 7 (`TVSettingsComponents.swift:200-205`); title 24 Bold (`TVSettingsView.swift:185-188`) | Checked in Stage 2: Bale's rows keep Android's 50 high with 12 padding and a 20.64 title. **Done (D10):** rail-row description is now 8 epx (`TVSettingsView.swift:256`). |

---

## 4. Revised layout tokens

These replace audit §4.1. Side and landing tokens reflect the implemented Xbox defaults. The remaining rows
show tvOS targets. A † marks a value subject to an owner decision.

| Token | epx | tvOS source | Replaces / used by |
|---|---|---|---|
| `SkylineSafeXChrome` | 48 | `safeAreaX` 88 (`SiloTheme.swift:196`) | Top bar, marquee, Requests rows (both sides), Settings, Server list. |
| `SkylineSafeXContent` | 48 | `safePadding` 80 (`SiloTheme.swift:132`) | Home / Library row header and rail (**both sides**), Library Browse, Collections, Calendar, Person, Watchlist / Favorites, Profiles picker, Profile editor, Search (design-review #3). |
| `SkylineSafeXDetail` | 48 | `horizontalInset` 100 (`TVDetailHero.swift:10`) | Detail and Request Detail hero, headers, rails |
| `SkylineSafeXAuth` | 48 | 90 (`MarqueeLayout.swift:352`) | Main, Change Account |
| `SkylineSafeXPushed` | 48 | `padding` 48 (`SiloTheme.swift:126`) | History, Section catalog, Collection detail |
| `SkylineBarTop` / `SkylineBarHeight` / `SkylineTabGap` | 28 / 32 / 4 | `SiloTheme.swift:198-202` | ShellPage |
| `SkylineTopBarClearance` | 94 | `contentTopInset` 188 (`TVTopMenuBar.swift:37`) | Calendar, Watchlist / Favorites, Search (if under the bar), Library Collections base |
| `SkylineLibraryContentTop` | 108 | 216 (`SiloTheme.swift:225`) | Library Browse; Collections = 108 + `SkylineCollectionsStackGap` |
| `SkylineCollectionsStackGap` | 22 | 44 (`TVLibraryCollectionsView.swift:33,77`) | Collections top gap and group gap |
| `SkylineLandingOffset` | 0 | 56 (`SiloTheme.swift:282`) | Home, Library Recommended, Requests marquee + band (D2 keeps the landing layout at 0) |
| `SkylineRowHeaderGap` | 10 | 20 (`MediaRow.swift:757-758`; `CalendarDayShelf.swift:127`) | Home / Library rows, Calendar shelves |
| `SkylineCalendarShelfGap` / `SkylineCalendarSectionGap` | 18 / 15 | 30+6 / 30 pt (`CalendarView.swift:194,340-345`) | Calendar shelves; filter → strip → shelves |
| `SkylineRowGap` | 5 | 10 (`SiloTheme.swift:347`) | Home / Library / Requests row spacing |
| `SkylineRowCardPadding` / `SkylineRequestCardPadding` | 7 / 13 | 14 / 26 (`SiloTheme.swift:351`; `TVRequestsPage.swift:296`) | Rail T/B insets |
| `SkylineCardGap` | 20 | 40 (`MediaRow.swift:782`) | All media rails and grid columns, Calendar, episodes |
| `SkylineCircleGap` | 30 | 60 (`TVDetailCastRail.swift:16`) | Cast, Search People |
| `SkylineDetailPosterGap` | 22 | 44 (`TVSimilarRail.swift:34`) | Similar, Collections |
| `SkylineTrailerGap` | 24 | 48 (`TVTrailersRail.swift:24`) | Trailers |
| `SkylineRequestRecGap` | 16 | 32 (`RequestCardRail.swift:10`) | Request Detail recommendations |
| `MediaGridLayout.RowGap` / `SkylineMediaGridItemMargin` | 30 / 20 | 60 / 40 (`TVCatalogGrid.swift:41-42`) | Every MediaGrid (Stage 4): the container adds the column gap; the card carries the 13 epx focus headroom and the rest of the row gap |
| `SkylineDetailHeaderGap` | 7 | 14 (`TVDetailHero.swift:17`) | Detail headers (Cast, Similar, Collections, Trailers), Search sections |
| `SkylineRequestHeaderGap` | 10 | 20 (`RequestCardRail.swift:11`) | Request Detail |
| `SkylineDetailSectionGap` | 32 | 64 (`TVDetailHero.swift:16`) | Detail, Request Detail |
| `SkylineDetailRailPadding` | 6 | 12 (`TVSimilarRail.swift:35`; `TVDetailCastRail.swift:34`; `TVEpisodeRail.swift:394`) | Detail rail T/B (episodes: with the design-review #4 tests) |
| `SkylineCardRadius` | 6 | 12 (`SiloTheme.swift:11`) | Posters, Home thumbs, Calendar, grids |
| `SkylineDetailCardRadius` | 9 | 18 | Episodes, trailers |
| `SkylineCardFocusScale` | 1.05 | `TVCardFocusStyle.swift:5,71` | Every card incl. Explore-All, episodes, Calendar; `SkylineTrailerFocusScale` = 1.0 |
| `SkylineCaptionGapHome` / `…Thumb` / `…Grid` | 11 / 7 / 8 | `MediaCard.swift:663`; `EpisodeThumbCard.swift:62`; `TVMediaCard.swift:67` | MediaCard variants |
| `SkylineCaptionTitle` / `…Subtitle` | 12 Medium / 10 | `Typography.swift:22,25` | D10 (implemented) |
| `SkylineSectionHeaderStyle` | 18 SemiBold | `Typography.swift:14`; `TVSectionHeader.swift:10` | H1 (Home), H2, H3, H5, H6 |
| `SkylineRequestHeaderStyle` | 15 SemiBold + 8.5 Bold eyebrow (1.6 pt tracking, 55%) | `RequestCardRail.swift:68-76,103-124` | H1 (Requests), Request Detail (D10 implemented) |
| `SkylineMonoEyebrowStyle` | 11 mono caps, 0.26 em, 38% | `TVLibraryCollectionsView.swift:83-89` | H4; the dropdown variant 7 (D9, D10 implemented) |
| `SkylinePageTitleStyle` | 32 Bold | `WatchlistView.swift:197` | H7 on root personal pages |
| Card sizes | Home poster 88×132, thumb 196×109; grid poster and Search 124×186; pushed catalog and saved list 88×132; Detail poster 110×165; trailer 235×132; cast 100; Calendar 124×186; Request rec 110×165 | see §3 & Rail sizing rule | `CardRailMetrics`, `RailSlotLayout`, `RailLayout` styles |
| Dialog | scrim 62%, radius 15, padding 24 / 21, title 19 SemiBold, body 11, buttons 130 × row style, gap 8 | `TVSettingsComponents.swift:488-560` | `SkylineModalDialog` |
| Picker | 380 wide, 195-380 high, radius 15, padding 15, scrim 88% | `TVSettingsComponents.swift:683-801` | `SettingsPickerSheet` |

Chrome, content, detail, auth and pushed pages share the 48 epx Xbox margin (D1). Thickness variants
preserve each surface’s vertical values and subtract the final item gap where the grid container supplies it.
The series episode rail keeps its trailing bleed.

### Rail sizing rule

Owner decision (2026-12-01): the title-safe sides (48 epx on 960×540, `safeWidth = 864`) bound critical resting
content, and slot-grid rails and MediaGrids rest symmetrically inside them (`Bale.Core.Browse.RailSlotLayout`, Apple HIG
"Make partially hidden content look symmetrical"):

- `cardWidth = floorToHalf((safeWidth − 2·minBreathing − (n−1)·gap) / n)` (half-epx rounding keeps every edge on
  whole physical pixels at 1080p); `cardHeight` follows the card aspect (2:3 for posters).
- `breathing = (safeWidth − n·cardWidth − (n−1)·gap) / 2` on both sides, so resting cards span
  `48 + breathing .. 912 − breathing` and stay inside 48..912 even at 1.05 focus scale.
- A horizontal rail advances one pitch (`cardWidth + gap`) when focus leaves the visible slots. The end aligns
  with the same resting grid, rows with `≤ n` cards stay at offset 0, and walking back to index 0 restores
  offset 0. An Explore all tile takes one slot at the end, at the same width as the row's artwork.
- Day headers and Home/library row headers align at 48 epx. Peeking cards can extend beyond the safe line.

| Preset | Slots | Gap | Breathing per side | Resting art (epx) | Pitch (epx) | Resting span (epx) |
|---|---:|---:|---:|---:|---:|---:|
| Calendar | 6 | 20 | 10 | 124 × 186 | 144 | 58..902 |
| Home/library poster | 8 | 20 | 10 | 88 × 132 | 108 | 58..902 |
| Home/library landscape | 4 | 20 | 10 | 196 × 109 | 216 | 58..902 |
| MediaGrid Posters (Library Browse, Library Collections, Person) | 6 | 20 | 10 | 124 × 186 | 144 | 58..902 |
| MediaGrid Catalog (History, Section catalog, Collection detail) | 8 | 20 | 10 | 88 × 132 | 108 | 58..902 |
| MediaGrid SavedList (Watchlist, Favorites) | 8 | 20 | 10 | 88 × 132 | 108 | 58..902 |
| MediaGrid Search | 6 | 20 | 10 | 124 × 186 | 144 | 58..902 |

The 38 epx right inset subtracts the final 20 epx container margin (`SkylineCardItemGap` for rails or
`SkylineMediaGridItemMargin` for grids) from the 58 epx resting margin. The same rule with Apple's 80 pt inset on a 1920 pt canvas (`n = 6`, `gap = 40`,
`minBreathing = 0`) gives Calendar's tvOS 260 pt (130 epx) cards (`CalendarEventCard.swift:38-42`,
`CalendarDayShelf.swift:80,135`). Android TV uses 124 × 186 dp with an 18 dp gap (`TvCalendarScreen.kt:1409-1411`).
The previous Browse thumbnail was 180 × 101.25 epx (16:9). The 196 epx card follows tvOS's 360 × 200 pt
thumbnail (`SiloTheme.swift:154-156`), rounding 108.89 epx to 109. Detail retains its own 180 × 101 epx sizing.
Square covers use the poster slot width and keep their square aspect. At 1080p, Browse requests artwork
decodes at 176 px for posters and 392 px for thumbnails. The landscape artwork glow has a 4.5 epx
horizontal outset so it fits inside 48..912 epx at 1.05 scale.

MediaGrid uses the same measure and publishes its padding tokens in `OnLaunched`. A full row of 124 epx
posters uses Calendar's column positions, and a full row of 88 epx Home posters uses the landing poster
positions. Library Browse's collapsed 8 epx A–Z dot rail occupies x = 904..912. When the 96 epx rail opens,
the six-column grid yields the rail's extra width throughout its existing 180 ms transition. The grid
restores the full frame as it closes.

Console check (0.2.881, 2026-12-01, a Calendar day with 8 cards, screenshots with the 5 % overlay): passed, no crash.
At rest the posters span 58..902 epx (116..1804 px), equal on both sides; the focused first card stays inside the
48 epx line. Focus on cards 2–6 moves without scrolling; card 7 and card 8 each move the shelf by one 144 epx pitch;
at the end the six visible posters sit on the same 58, 202, 346, 490, 634, 778 epx slots as at rest; walking back
to card 1 restores the rest position. Up / Down between shelves and Back to Home unchanged.

#### Home and library landing console checks

1. On Home at 960×540 effective pixels, capture a poster row with more than eight tiles and Continue Watching
   with more than four. Check the 58..902 epx resting span, 48 epx header alignment, and focus lift and artwork
   glow at both edges. Check the wider thumbnail's progress bar, badges and captions.
2. Walk right with the D-pad. Entering slot 8 on the poster row and slot 4 on Continue Watching keeps the
   rail at rest. The next press advances one 108 or 216 epx pitch. At the end, confirm the same resting grid
   and verify that Explore all, when present on either row, fills the last slot. Walk left to index 0 and
   confirm the rail returns to offset 0. Check a short row stays at offset 0.
3. From a nonzero offset, open Detail and press Back. Verify the same card, horizontal offset and vertical
   row return, including after moving away from a row rebuilt on demand, and at a row's end with Explore all in the
   last slot (the card in the same slot, nothing peeking). The card shows its ring, 1.05 lift and bright caption, and
   the row does not move after it takes focus. Start playback and exit back to Home.
   Verify the same card and whole-pitch offset when its position is unchanged. If Continue Watching moves
   the title to the front, verify focus follows it and offset returns to 0.
4. Repeat the geometry, scrolling and Detail return checks in a library's Browse/Recommended landing rows.
5. Compare `scripts/bale-debug.sh mem` on Home before and after the change, on the same profile and rows,
   at the same interval after input. Record app usage and the decoded-art estimate both on fresh Home and
   after the same Detail/Back and playback return sequence.

Console check (0.2.885 = d7cb2f76, 2026-12-01): checks 1–3 passed, no crash. Continue Watching rests on 58, 274, 490,
706 epx (196 wide), the poster row on 58 + n × 108 to 902; walking right stays put to slot 4 / slot 8, then moves one
pitch; the end shows the same grid with Explore all in the last slot. From the poster row's end (card 18 of 21, offset
1404), Detail → Back and Detail → Play → Back → Back both return the same card in the same slot with ring, lift and
bright caption (navlog: depart / capture / restore 1404). The list panel's extent estimate briefly overshoots by 88 epx
and the drift repair puts the row back on its slot. Continue Watching (card 7) returns on the same slot. Calendar's
rest and end grids unchanged. Took fbef9305 + b267ce6f + e202707f + d7cb2f76 (offset lost at departure, focus
visual on a recycled container, restore not held until shown). Not yet checked: library landing rows (4), the memory
comparison (5; before on 0.2.881: app 349.6 MiB on fresh Home), Continue Watching reordering after playback.

Library landings (0.2.885, 2026-12-01): check 4 passed. Series: Continue Watching (7 incl. Explore all) rests on 58,
274, 490, 706 epx, ends with Explore all in slot 4, Detail → Back returns card 4 in the same slot; the poster row rests
on 58..902. Movies: the landscape row (13) rests and ends on the same grid. Detail pages' own rails (cast, trailers,
collections, related, episodes) are not on the slot rule yet and are unchanged: they start on the 48 epx line and end
wherever the last card falls; scrolling, focus and Back work, no crash.

---

## 5. Revised stage plan

Constraints are as in the audit: Native AOT, `check-rail-layout.py`, no C# style lookups, and `Bale.Core` free of
UWP. Each stage is still verified on the console with before/after screenshots. Changes from the audit are in
**bold**.

| Stage | Scope (tvOS-adjusted) | tvOS values it brings |
|---|---|---|
| **1. Tokens + clear tvOS drifts** | Add the §4 token block with **today's values**, so the block itself changes nothing. Then apply the drifts that need no owner decision. **Drop** the audit's Episodes `0→50` and Trailers-gap changes (both already match tvOS). **Keep** the Cast’s trailing inset and Person’s 20→30 vertical gap. Their sides follow D1. Catalog / Collections / **Explore-All** lift → 1.05; **Episode 1.04→1.05; Trailer 1.05→1.0; Calendar 1.06→1.05.** Personal row gap 32→30. Side margins for Requests and Profiles follow D1. **Profile editor top 60→30.** Fold `RequestDetailPage` onto the shared `DetailFocusScroll` helper (value per D7). | §3A Person, Requests, Profile editor, Profiles; §3E lifts; §3C Cast R |
| **2. Settings picker + rows + shells** | As in the audit (migrate the 5 inline pickers, add `SettingsValueRow`), **built with tvOS shell values**: picker max height 380 and padding 15, option row metrics, group header spacing. **Implemented 2026-12-01; console check pending.** Every Settings picker is `Controls/SettingsPickerSheet` with a Bale.Core `SettingsPickerModel`. Every value and action row of Settings and Accounts is `Controls/SettingsValueRow`. | §3K picker, §3L |
| **3. MediaCard** | As in the audit, plus: **radius 8→6; three caption gaps (11 / 7 / 8); one caption focus treatment everywhere (dim 45/32 → 100/92 + glow + drop); centred captions for the grid / Detail-poster family (D3)**; caption type per D10. Badges unified. Check the Home re-entry memory as the audit says. | §3E, §3F |
| **4. MediaGrid** | As in the audit (Person, then Search, then CatalogGrid), plus: **grid row gap 30 everywhere; Person header rhythm 24 / 10 / 14; Watchlist / Favorites column model (D6); pushed-page sides (D4); Library Collections top 130, group header eyebrow + gaps 10 / 22 (D9).** Search uses tvOS's gaps and the shared poster frame (D5 as revised by the owner). **Implemented 2026-12-01; console check pending** (below). | §3H, §3A Collections / Personal |
| **5. MediaRail** | As in the audit, plus header variants **Section 18 / Request 15 + eyebrow** (drop Detail 18.1 and Calendar 18.92 as separate sizes). **Detail Similar / Collections 110×165, gap 22, header 7, padding 6; Cast gap 30, header 7, padding 6; Search People = the Cast rail values; Calendar 130×195, gap 20, padding 12, header gap 10, shelf bottom-align; Request Detail recs 110, gap 16, header 15 / 10; Home header gap 10, row gap 5, header 18.** The Episodes rail top 6 needs `DetailSeriesLayoutTests` updated in the same change. | §3B, §3C, §3D, §3G, §3J |
| **6. Dialogs + readers** | `SkylineModalDialog` **with tvOS overlay values** (scrim 62%, radius 15, content width, 130 epx row-style buttons, gap 8). **Implemented 2026-12-01; console check pending** (below). D8 moved Detail's More (`…`) actions to a side-anchored popover (`Controls/DetailActionPopover`) and made synopsis and bio static. The owner amended D8 on 2026-12-02 to restore the reader for cut-off Detail synopses. | §3K |
| **7. Global margins** | **Implemented.** Apply 48 epx side insets, including pushed catalogs and Requests (D1), and keep the landing offset at 0 (D2). | §3A |

**Stage 3 implemented.** `Themes/MediaCards.xaml` shares compiled templates across Home and library rails,
grids, Detail poster rails, Search, Person, Calendar, Collections, Watchlist and Favorites. Following D10, tvOS
caption sizes (12 Medium / 10 Regular) are the defaults; debug `layout text=floor` keeps the old 15/12 epx floor for
A/B comparison (`default` and `tvos` use the tvOS defaults). Caption glow detaches on
blur and leaves its Composition visuals open until XAML releases them. Build 0.2.866 failed with `RO_E_CLOSED`
when XAML's hit-test walk reached a closed visual after navigation. Console verification and the Home re-entry
memory check are pending.

**Stage 4 implemented** (console check pending, see "Stage 4 console check" below). One MediaGrid replaces the six
separately built grids:

- **Definition.** `Themes/MediaCards.xaml`: `SkylineMediaGridStyle` (shared MediaCard template, `ItemsWrapGrid`,
  `SkylineMediaGridItemStyle` with the 20 epx column gap, rows top-aligned) and `SkylineMediaGridRowStyle` for Library
  Collections' non-scrolling group rows. `Services/MediaGrid.cs` attaches the shared behaviour (slot measurement, card
  sizing, CardFocus, exact column steps, container lookup, paging visibility); `Services/MediaGridLayout.cs` holds the
  presets (`MediaGridSpec`) and fits their columns using `RailSlotLayout`. Pages set their padding and select a preset.
- **Pages.** CatalogGridPage (Library Browse, Section catalog, Collection detail, History, Watchlist and Favorites both
  inline and pushed), PersonPage's filmography, SearchPage's results and LibraryCollectionsPage's rows.
- **Presets.** The owner aligned every MediaGrid to the shared 58..902 epx resting frame on 2026-12-01. Library Browse,
  Library Collections and Person use six 124×186 grid posters with centred captions (`TVCatalogGrid.swift:24,41-42,115`).
  Search uses the same size and caption family (tvOS uses 110×165). History, Section catalog and Collection detail
  use portrait Home cards, now eight 88×132 cards per row, with left captions and the 11 epx caption gap
  (`CatalogGrid.swift:35-44,255-277`, `MediaCard.swift:566,663`). Watchlist and Favorites share this dense preset
  geometry (D6; `WatchlistView.swift:38-43,249-252`, `FavoritesView.swift:331-336`).
- **Gaps.** 20 epx columns and 30 epx rows everywhere (`TVCatalogGrid.swift:41-42`). The card carries 13 epx of focus
  headroom above its art (`CardRailMetrics.GridTopInset`) and the other 17 epx below its caption.
- **Header gaps** subtract that headroom: Person 24 / 10 / 14 (`PersonDetailView.swift:403,408,493`); Library Browse
  controls → grid 16 (`TVLibraryGridView.swift:166`); a pushed page's title or controls → grid 24 (SiloTheme.padding:
  `SectionCatalogView.swift:75`, `HistoryView.swift:44`, `CollectionsView.swift:839`); saved lists' controls → grid 20
  (`WatchlistView.swift:193`); Search's result count → grid 24 (`SearchView.swift:275`).
- **Library Collections (D9, D10).** Group names as the mono eyebrow (Consolas caps, tracked 0.26 em, siloOnSurface 38%,
  one line; `TVLibraryCollectionsView.swift:81-91`), 10 epx above their grid, groups 22 epx apart, the first at 130 epx
  (108 + 22; `:33-35,77-79`), at 11 epx (tvOS default; `layout text=floor` previews 12.04).
- **Loading.** Library Browse's first load and every query change show two rows of poster placeholders (white 9%, card
  radius, no caption) under the controls instead of a spinner (`TVLibraryGridView.swift:193-208`,
  `PosterSkeletons.swift:5-12`). tvOS draws nothing while the other grids' first page loads (`HistoryView.swift:15-22`,
  `WatchlistView.swift:74-84`, `SectionCatalogView.swift:32-39`, `PersonDetailView.swift:411-413`); Bale keeps its spinner
  there for now (an owner call). Later pages keep the spinner under the grid (`TVCatalogGrid.swift:91-99`).
- **Empty states.** tvOS's EmptyStateView everywhere (`Controls/EmptyStateView`, Core `MediaGridEmptyState`): a dimmed
  icon, title and body, centred, with tvOS's English copy; Library Browse's no-match state adds the centred Clear filters
  pill (`TVLibraryGridView.swift:264-299`): Down from the controls reaches it, Up returns, Right enters the A–Z rail, and
  pressing it clears the facets and letter, keeps the sort and focuses Sort. A row that is no longer available shows
  "Row unavailable" under the row's title. Title and body are 14 / 11 epx per D10 (`layout text=floor` previews 15.48 / 12.04).
- **Search (D5), grid part only.** The results use six 124 epx posters with 20 / 30 epx gaps. Grid padding is
  58 left / 38 right. The People section cancels those two insets to span the viewport. See "Search follow-up" below
  for the full-screen layout.

**Search follow-up (D5, not in Stage 4).** Not self-contained: it changes shell navigation, Back and focus restore.
Remaining: open Search on the outer frame without the top bar, like Detail (`TVMainTabView.swift:1775`
`usesTVTopMenuInset: false`); the centred 1600 pt column (`SearchView.swift:345-350`), which would also give tvOS's five
columns but conflicts with D1's 48 epx sides (owner call); the 380 epx segmented filter shown only with a query
(`SearchView.swift:28-43,307-340`) instead of the always-on chips; the spinner that replaces "Searching…" while a new
search loads (`SearchView.swift:207-227`); the box-sets section (`:229-252`); the People rail at the
Cast values (Stage 5); and the centred prompt / no-results EmptyStateView (`:171-188`), which needs the field → filter →
content focus path redone with it.

§6 tracks the remaining screen-specific decisions.

- Watchlist / Favorites with 8 dense columns while every other grid has 6 (D6).
- Two caption alignments (D3).
- Collections group headers use the mono eyebrow while every other grid header is sans (D9).

---

## 6. Owner decisions

1. **D1, side margins.** Use 48 epx consistently to align with Xbox’s title-safe edge (design-review #1–2).
   This applies to pushed catalogs and Requests. The measured Apple TV edges vary by screen.
2. **D2, landing vertical offset.** Keep 0 epx so the shared Home/library layout keeps the title of the row
   after next visible. tvOS specifies a 28 epx shift on its landings in code.
3. **D3, caption alignment.** tvOS centres captions on grids, Detail poster rails and box sets, and left-aligns them on
   Home rails and pushed catalog pages. Copy per family, or keep one alignment (left).
4. **D4, pushed catalog pages** (History, Section catalog, Collection detail). Use the 48 epx sides from D1. tvOS uses a system title and a nominal 24 epx content inset.
5. **D5, Search.** tvOS Search is full screen (no bar), with a centred column, a segmented filter that appears only
   with a query, and 5 × 110 cards with 20/30 gaps. Design-review #3 keeps six columns. At 48 epx sides the current posters are 132 epx wide.
   - Keep Search under the bar (then top 92 → 94) or go full screen (verified comparison #8)?
   - Move the result gaps from 14 / ≈20 to 20/30?
6. **D6, Watchlist / Favorites columns.** tvOS uses 8 dense (88 epx) columns of Home cards. Bale uses 6 × 130. Copy, or
   keep 6 for consistency with the other grids.
7. **D7, Detail supporting-section anchor.** tvOS centres the focused section. Bale anchors at 18% with a 27 epx
   title-safe guard (design-review #4, console-checked). Keep Bale's, or move to centring. Request Detail follows the
   same helper either way.
8. **D8, text readers and More actions.** tvOS has no Synopsis or Bio reader (static 3 and 7 lines) and uses a side
   popover for More. Stage 6 adopted that behavior. On 2026-12-02 the owner amended D8 to provide a reader for
   cut-off Detail synopses as a Bale deviation from tvOS.
9. **D9, monospaced eyebrows.** tvOS uses SF Mono caps for Collections group headers (11 epx) and dropdown headers
   (7 epx). Bale has Consolas available (`Sx:16-18`). Adopt mono, or keep sans at tvOS sizes.
10. **D10, text below Microsoft's minimums** (`docs/store-readiness.md:149-152,210`). Many tvOS sizes halve to small
    epx: captions 12 / 10, dropdown header 7, settings section header 9.5, dialog body 11, episode meta 8.5. Copy them,
    or keep a floor (12 epx non-critical, 15 main). This affects every caption and header token above.
11. **Movie Detail section order.** tvOS orders the movie page Cast, Trailers, Box Set, Collections, Similar. Bale
    places Collections before Trailers. Copy, or keep.
12. **Requests row padding.** Match tvOS’s 13 epx card padding when that stage lands. The horizontal end stop follows D1.

---

### Owner answers (2026-12-01)

| Decision | Answer |
|---|---|
| D1 side margins | Use one 48 epx Xbox title-safe side margin |
| D2 landing offset | Keep 0 epx |
| D3 caption alignment | Copy tvOS per family |
| D4 pushed catalog pages | Use 48 epx sides per D1 |
| D5 Search | Match tvOS (full screen, tvOS cards and gaps) |
| D6 Watchlist / Favorites | Match tvOS (8 dense columns) |
| D7 Detail section anchor | Match tvOS (centre the focused section) |
| D8 readers and More | Side popover for More. Owner amendment 2026-12-02 restores the reader for cut-off Detail synopses, a deviation from tvOS. Request Detail synopsis and Person bio are static. |
| D9 mono eyebrows | Match tvOS |
| D10 small text | Match tvOS sizes, below Microsoft's 12 epx non-critical minimum |
| D11 movie section order | Match tvOS |
| D12 Requests edge/padding | Use 48 epx sides per D1 and match tvOS card padding in the rail stage |

## 7. Official-app inconsistencies (audit §6), marked for a tvOS-following Bale

| # | Audit item | Matters for Bale now? |
|---|---|---|
| 1 | Android `tvPageStartPadding = 12 dp` on Personal screens | Bale History uses the 48 epx side margin (D4). tvOS History is at ≈24. |
| 2 | Five horizontal insets across screens | **Matters.** tvOS still has five: 44 chrome, 40 content, 45 auth, 50 detail, 55 + column on Search, plus 24 on pushed pages. The audit's tvOS row is correct. Bale uses a uniform 48 epx per D1. |
| 3 | Marquee 44 vs rows 40 (Home and Library) | **Matters.** It is real on tvOS (`TVFocusMarquee.swift:1307` vs `MediaRow.swift:424,499`; screenshot 01 shows the marquee text at ≈44 and the cards at ≈40). Bale’s marquee and rows align at 48 epx per D1. |
| 4 | Android Search padding 40 / 24 | **No.** Android-only. Design-review #3 already chose balanced insets. |
| 5 | `contentVerticalOffset` Home-only on Android vs all landings on tvOS | **Matters.** Bale uses 0 on all landings per D2. |
| 6 | Mixed 40 / 50 inside Android's Detail | **No.** tvOS Detail is 50 throughout (`TVDetailHero.swift:10`; `TVSeriesDetailView.swift:312`). |
| 7 | Trailers header 7 vs 20 on Android | **No.** tvOS uses 7 on both, and Bale already does. |
| 8 | Settings rail bottom 12 (tvOS only) | **Already followed** (design-review #5). |
| 9 | Focus scale inconsistencies | **Partly.** The audit's tvOS line was wrong. tvOS is 1.05 everywhere, including the Similar / Collections ring (`TVMediaCard.swift:78`) and Explore-All. The only exceptions are Trailers 1.0, the profile tile 1.12 and Calendar day pills 1.06. Android's 1.06 / 1.10 no longer matter. |

New tvOS-internal inconsistencies found while checking, which upstream may want:

- Requests hub rows sit at 44 / 44, but Home and Library rows sit at 40 / 40 (`TVRequestsPage.swift:287,295` vs
  `MediaRow.swift:424,499`).
- The design guide disagrees with code on dense poster size, row card gap and row title (see the notes at the top).

---

## 8. Could not determine

- **System safe area on pushed tvOS routes.** The root container ignores the top and horizontal safe area
  (`TVMainTabView.swift:420,667`). Whether pushed pages also do decides some values:
  - History, Section catalog and Collection detail sit at 24 epx, or 64 if the 40 epx tvOS overscan inset is kept.
  - Settings' top (24 or 54) and bottom (22 or 52).
  No render was possible here. A screenshot of a pushed tvOS page from the maintainer would settle it (design-review
  already lists screenshots to ask for).
- **Library Browse right edge** against the A–Z rail: the rail's collapsed width was not resolved. It is covered by
  the separate A–Z item.
- **Not measured on the Bale side:** profile tile lift, trailer caption, Library toolbar and Favorites tab gaps, Person
  header rhythm. They are marked "check in Stage n" above. (Settings row stack gaps were measured in Stage 2, §3L.)
- **Android values** were taken from the original audit and not re-read.
- **Request Detail recommendations top offset.** tvOS places them directly under a fixed 345 / 405 epx hero, and
  Bale's hero is content-sized, so the 28 epx top in Bale has no 1:1 tvOS counterpart without a render.

### Stage 2 console check (0.2.864, 2026-12-01)

Profile Selection, Lower quality when buffering, Show Next Up, Skip Intros, Hardware Decoding, SDR Brightness and
Subtitle Language: each opens with focus on the checked current value; Up stops at the top; Back closes the sheet and
returns focus to its row. Choosing "Skip automatically" in Skip Intros closed the sheet, updated the row value and kept
focus on the row (then restored to "Ask to skip"). Profile Selection shows each option's explanation line; Subtitle
Language scrolls inside the card. Rows show label, value and chevron. Accounts (Remove Server) not checked yet.

### Stage 4 console check (pending)

With the 5% title-safe overlay at 960×540 (`scripts/xbox-screenshot.sh`), check a full row on Library Browse,
Library Collections, Person filmography, History, Section catalog, Collection detail, Watchlist, Favorites and Search.
On each screen, verify the first art starts at x = 58 and the last ends at x = 902 (116 and 1804 px at 1080p).
Confirm the 1.05 lift, outline and glow stay inside 48..912 when the first and last cards take focus.

1. **Grid edges, paging and Back.** On each grid, check Up and Down move one row in the same column, stay on the
   current card when no card is in that column, and reach the existing controls or Retry where applicable.
   Check Left and Right stop at row ends with Library Browse's A–Z handoff. Scroll into later rows, verify more
   results load on paged screens, and open a card with A. Press Back and verify the same card and scroll position
   return. Verify rendering and focus while the next page loads.
2. **Library Browse.** Check six posters, the 30 epx row gap and controls 16 epx above the art. While a query loads,
   verify two placeholder rows align with the cards. Check the collapsed A–Z dots inside the right safe line.
   Right from the last card enters at All, all six columns stay visible during expansion, and Left returns to the
   card and restores the 58..902 frame. With no matches, verify Down from the controls reaches Clear filters, Up
   returns, and Right reaches A–Z. Activate Clear filters and verify the cards return, sort is preserved and Sort
   takes focus.
3. **Library Collections and Person.** Check six posters and centred captions. Verify group eyebrows at y = 130
   for the first group, 10 epx above the art and 22 epx between groups. Verify the Person header gaps of 24 / 10 / 14
   epx and the no-titles state.
4. **History, Section catalog and Collection detail.** Check eight 88 epx Home posters, left captions with an
   11 epx gap, 24 epx from title or controls to art, and the centred empty or unavailable states.
5. **Watchlist and Favorites.** Check inline and pushed routes with eight 88 epx Home posters, left captions,
   20 epx below the controls, Movies / TV Shows 7 epx apart, and the empty bookmark / heart states.
6. **Search.** Check six 124 epx posters, centred captions, 20 / 30 epx gaps and the result count 24 epx above the
   first art. Verify the People rail still spans the page and Up from the first row reaches People or the filters.

### Stage 3 console check (0.2.868, 2026-12-01)

78ee2ab (shared MediaCards with safe glow teardown): four title pages opened and every row focused in turn, a
Home card → Detail → Home round trip: no crash (the 0.2.866 crash was the glow visuals closed while XAML still
referenced them). Unfocused captions are dimmed and the focused one bright, as on tvOS; Home rails left-aligned.
Text-size preview (`layout text=default|tvos|floor`) compared on Home and Movies; D10 still open for the owner.

### Stage 4 console check (0.2.873, 2026-12-01)

1ee759c: Search (six 110 epx columns, centred captions; Enter → Detail → Back returns to the result), empty Watchlist
(tvOS empty state; Sort/Filter row), Watch History (left captions, eight-wide rows), Person (header, filmography grid):
no crash, all on the 48 epx line. Library Browse placeholders, Collections eyebrows and Clear filters not checked yet.
Wording to raise with the maintainer: tvOS's empty Watchlist says "Tap the bookmark icon…", odd on a controller.


### Stage 5 console check

`Controls/MediaRail` supplies a stationary header and a horizontal list using the shared card templates.
The page selects the list preset and owns vertical navigation. `Rail` still owns horizontal focus, pinning,
and repeat pacing. Home and the Detail collection preview use the shared Browse tile selector for an optional
Explore-All end card. The Home header is passive (`MediaRow.swift:399-404`).

| Surface | Reference and resting geometry in epx |
|---|---|
| Section and Request headers | Section 18 SemiBold (`TVSectionHeader.swift:8-11`, `Typography.swift:14`); Request 15 SemiBold with an optional 8.5 Bold eyebrow (D10, `RequestCardRail.swift:68-76,102-115`; `layout text=floor` previews 12.04). |
| Home and library landings | Header gap 10, progress icon 16 + gap 7, card gap 20 (`MediaRow.swift:756-785`); row gap 5 and card padding 7 (`SiloTheme.swift:347-351`). |
| Detail | Similar and Collections 110×165, card gap 22, header gap 7 and padding 6 (`TVSimilarRail.swift:33-36,59-63,70-85`, `TVItemCollectionsRow.swift:24-27,69-76`, `TVDetailHero.swift:17`). Cast uses 100 epx circles, gap 30, padding 6 (`TVDetailCastRail.swift:15-16,34`); its header gap is 7 (`TVMovieDetailView.swift:473-475`). Trailers retain 235×132, gap 24, header gap 7 and padding 6 (`TVTrailersRail.swift:24-26,49-51,75-77`). Episodes use 6 top and bottom with a right-edge bleed (`TVEpisodeRail.swift:386-403`, `TVSeriesDetailView.swift:929-941`). The series hero top moves from 33 to 37 to use that reclaimed space above the episodes while keeping both caption lines in the title-safe area. |
| Search People | Same geometry as Cast (`SearchView.swift:254-263`). |
| Calendar | 124×186 via `RailSlotLayout.Calendar` (vs tvOS 130×195, `CalendarEventCard.swift:38-42`, `SiloTheme.swift:150-152`; Android TV 124×186 / 18 gap, `TvCalendarScreen.kt:1409-1411`), gap 20, padding 12 and header gap 10 (`CalendarDayShelf.swift:125-147`), resting cards `58..902` epx with whole-slot scrolling (pitch 144 epx). Day headers and controls stay on 48 epx. D-pad shelf-to-shelf moves align the bottom; selecting a day aligns the top (`CalendarView.swift:350-357,398-417`). |
| Requests | Hub header gap 2, card gap 20, card padding 13 (`TVRequestsPage.swift:284-296`, `SiloTheme.swift:351`). Recommendations are 110×165, gap 16, header gap 10 and net vertical padding 0 (`RequestCardRail.swift:9-14,31-52`, `RequestDetailView.swift:499-508`). |

Resting side insets use 48 epx, per D1 and D12. Movie Detail follows Cast, Trailers, Collections, Similar
(D11, `TVMovieDetailView.swift:121-139`). tvOS places Box Set between Trailers and Collections when one exists.
Bale currently has no Box Set section. Series retains Episodes, Cast, Collections, Trailers, Similar
(`TVSeriesDetailView.swift:302-309`).

- [ ] Cold launch and open Home, a Recommended library feed, Search, Calendar and both Requests surfaces. Confirm the headers, spacings and 48 epx resting edges.
- [ ] On Home, move several cards right, move between rows and navigate into Detail and Back. Check card identity and per-row offsets, then scroll to a row that was off-screen and check its restored offset. Step back to index zero and confirm the 48 epx alignment. Repeat on the library feed and activate Explore all with A.
- [ ] Open a series, change seasons and step through Episodes to the bleeding right edge. Check the focused card's title and metadata above the bottom title-safe line. Move through the supporting rows and confirm centring.
- [ ] Open a movie with Cast, Trailers, Collections and Similar. Verify their on-screen and D-pad order. Open a person, a collection preview or Explore all, a similar title and a trailer, and check the return target each time.
- [ ] In Search, move from filters through People into the grid and back. Open a person and return to the People rail.
- [ ] In Calendar, select a day and confirm it top-aligns and focuses the first card. Move up and down between occupied shelves and confirm bottom alignment and remembered card/offset. Check Detail return and Up to the date strip.
- [ ] Open a Request Detail recommendation and return to its card and offset. Move between Requests hub rows and verify each row remembers its last card.
- [ ] Check `layout text=default|tvos|floor` on request eyebrows. Repeat the Home → Detail → playback memory check in `docs/ui-memory.md` with the default tree teardown.

### Stage 5 console check (0.2.875, 2026-12-01)

5ee16e6: Home row right ×10 / left ×10 returns to the 48 epx start; Home return 375 ms to the same card; movie Detail
order Cast → Trailers → (Collections/Similar) → Details; series Episodes captions above the bottom safe line;
Calendar shelves; a 1080p play at 504 MiB; no crash. To check: Detail's "Details" panel background starts ~20 epx
left of the 48 epx line (its text is on the line) — compare with tvOS's facts table.

### Calendar slot-grid console check (pending)

- [ ] Open Calendar on a day with 8+ cards: confirm the 6 resting cards span 58..902 epx (day header and controls remain on 48 epx).
- [ ] Step Right from card 1 through card 6: confirm no horizontal jump occurs when focus reaches card 6.
- [ ] Step Right to cards 7 and 8 (end of shelf): confirm each step shifts by one pitch (144 epx) and the end position spans 58..902 epx, identical to the start, with peeking cards outside the safe lines.
- [ ] Check focused card 1 and focused card 6 (and focused last card at end): confirm the 1.05 focus lift and ring stay inside the 48..912 epx title-safe lines.
- [ ] Walk Left back to card 1: confirm focus walks across visible slots, steps left by one pitch on leaving slot 1, and returns cleanly to offset 0 (58..902 epx); confirm a row of ≤ 6 cards never scrolls.
- [ ] Verify Back, Up/Down between shelves and week strip, Detail open/return, and returning to Home after Calendar are unchanged.

### Stage 6 console check (pending)

`Controls/SkylineModalDialog` shares one confirmation/modal shell with tvOS `TVSettingsConfirmationOverlay`
(`TVSettingsComponents.swift:488-583`) and `TVSettingsPaneRowStyle` (`:249-299`): 62% black scrim (`#9E000000`, `:501`),
radius 15 (`:560,564`), 24 / 21 epx padding (`:557-558`), content-sized card, 19 epx SemiBold centred title (`:508`),
11 epx message (D10, `:513`; `layout text=floor` previews 12.04) up to 410 epx wide (`:516`), 130 epx row-style buttons (160 epx with
three, `:580-582`), 8 epx gap (`:521`), and focused destructive text `#D22F3F` on `siloOnSurface` (`:284,290`).
`SettingsConfirmDialog` and `RequestDialog` are replaced directly by `SkylineModalDialog`; `SignOutDialog`,
`ConnectionDialog`, `LinkQrDialog` and `ProfileTextDialog` compose it. `ProfilePinDialog` keeps its full-screen keypad.
The owner amended D8 on 2026-12-02. Up from the actions reaches the Detail synopsis whenever it has text (cut off
or not, as on Android TV) and A reads the full text in a `SkylineModalDialog`. This deviates from tvOS `TVHeroSynopsis.swift:4-22`.
Request Detail has a static three-line synopsis and Person has a static seven-line bio (`PersonDetailView.swift:459-466`).
Detail's More (`…`) actions open in `Controls/DetailActionPopover` (`TVActionPopoverMenu.swift:35-503`, `SiloTheme.swift:229-255`:
280 epx side-anchored popover, 8 epx anchor gap, 24 epx screen inset, radius 11, padding 7, no dark scrim).

- [ ] **Settings › Subtitles › Reset subtitle appearance**: opens `SkylineModalDialog` over the 62% scrim, content-sized card, Cancel focused first, 130 epx row-style buttons with 8 epx gap; focusing Reset turns it light with `#D22F3F` text; Back closes and returns focus to Reset.
- [ ] **Sign Out** (from profile menu, picker, Settings › Accounts, or Server list): 2-button and 3-button ("Sign Out & Remove Server" on last account) variants render at 130 / 160 epx button widths, Cancel focused first; Back closes and restores focus.
- [ ] **Server list / HTTP warning / Delete profile** (`ConnectionDialog`) and **Requests long-press** (`ActionDialog`): verify copy, initial focus (Cancel on Remove server / Requests, Connect on HTTP warning, Sign in again on Account), Back dismiss and return focus.
- [ ] **Settings › Server › About** (`LinkQrDialog`) and **Profile Name / PIN / Rename Server** (`ProfileTextDialog`): verify QR code / text input inside the shared radius-15 card, IME opens and lifts card on text entry, Back dismisses and returns focus.
- [ ] **Detail synopsis (D8 amendment)**. With both layouts and both router settings, check Up from Play and a secondary action on long, fitting and empty synopses. Focus reaches every non-empty synopsis (empty ones are skipped) and its highlight leaves the hero text and actions in place. Left, Right and Up stop on it. Down returns to the remembered action, with Play as the default.
- [ ] Open the reader with A. Verify the title and full text, scroll both ways with the D-pad and left thumbstick, and check that Back and B return focus to the synopsis. Reopen the reader and check that it starts at the top.
- [ ] On series Detail, read the series overview, focus an episode and read its synopsis, then use Show Series Info to return to the series. Check that focus goes to Play if the focused synopsis becomes empty. Check first-screen episode alignment and confirm landing and Request Detail synopses are skipped by focus.
- [ ] **Person bio (D8)**: bio is clamped to 7 static lines and skipped by D-pad focus; page opens on filmography filters; Up from filters scrolls to top without focusing bio; Down enters filmography.
- [ ] **Detail More (`…`) popover (D8)**: pressing More opens the 280 epx side-anchored popover beside the More button with no dark scrim; first action takes focus; Up/Down stop at ends; Left/Right stay trapped; Back closes and returns focus to More; all actions (Show Series Info on episode hero, Favorites, Watched, Season Watched, Go to Season, Go to Series) work as before.

### Stage 6 console check (0.2.877, 2026-12-01)

5cc191a: Detail synopsis static (Up from the hero actions stays put); More opens the side popover with "Add to
Favorites" focused, Back returns to More; Person bio static; Subtitles › Reset Appearance dialog (Cancel focused, Back
returns to the row); Privacy Policy QR dialog (Done focused, Back returns to the row); no crash. Not opened on purpose
(account safety): Sign Out, Remove Server, HTTP warning, Delete profile, the 3-button account dialog — for the owner.

### D10 small-text console check

D10 (owner, 2026-12-01) makes tvOS's halved point sizes the defaults everywhere the audit held them at the 12 / 15 epx
floor. Debug `layout text=floor` restores the old floor for A/B comparison; `default` and `tvos` use the new defaults.

- [ ] **Home captions**: poster and landscape rows show 12 epx Medium titles and 10 epx Regular subtitles without descender clipping; unfocused dim / focused bright + glow and Home return row heights hold.
- [ ] **Movies grid**: 6-column poster captions are centred at 12 epx Medium / 10 epx Regular with 30 epx row rhythm and no clipping; Library Collections group eyebrows render at 11 epx mono caps.
- [ ] **Series Detail episodes**: episode titles at 10 epx SemiBold and metadata at 8.5 epx Medium sit cleanly inside the 12 / 11 epx line heights above the bottom title-safe line (513 epx); Trailers show 10.5 epx SemiBold / 8.5 epx Medium captions.
- [ ] **Settings group headers and pickers**: section headers render at 9.5 epx SemiBold tracked; rail-row descriptions render at 8 epx; picker sheets show "Choose an option" at 9.5 epx, "Back to close" at 8.5 epx Medium, and option details (e.g. Profile Selection) at 10 epx without clipping.
- [ ] **Dialog**: open Settings › Subtitles › Reset Appearance (or Privacy Policy QR) and confirm the body text renders at 11 epx (15 epx line height), centred, within the 410 epx column; Detail's More (`…`) popover rows render at 11 epx SemiBold.
- [ ] **Top-bar menus' eyebrow**: dwell on a Library tab and on For You; confirm the uppercase mono header renders at 7 epx, 0.26 em tracking, 38% white, without clipping.
- [ ] **Empty state**: open an empty Watchlist/Favorites or a no-match filter on Library Browse; confirm the centred title and body render at 14 / 11 epx cleanly.
- [ ] **A/B switch**: verify `bale-debug.sh layout text=floor` switches back to the 15/12 epx floor on next launch and `layout text=default` (or `layout reset`) restores the tvOS defaults.

Console check (0.2.879, 2026-12-01): passed, no crash, no clipping. Checked Home captions, the Movies grid, the top-bar
menu eyebrow (7 epx, readable), series Detail episode captions (title and air date above the 513 epx line), Trailers
captions, Settings group headers and rail descriptions, and the Profile Selection picker. Not checked: the dialog body,
the More popover, empty states, the Collections eyebrow and the A/B switch.

### Account dialogs on the public demo server (0.2.879, 2026-12-01)

The server was confirmed as the public demo server in Settings › Server before each step. Remove Server: "Remove
Silo?", Cancel focused, Left / Right move between the buttons, Back returns to Remove Server; confirming removed the
server and opened the other saved server's profile picker. Sign Out: Cancel focused; Sign Out kept the server and
focused "Add an account" on it. Add server (address, Connect) and password sign-in both work. Delete profile could not
be tested: the demo account has only its main profile (Delete hidden), and the server refuses new profiles ("This
action is not available in demo mode.", shown under Create Profile). Findings: the Sign Out dialog's third button is
truncated ("Sign Out & Remove Se…"); Back on the picker opened by Switch Profile quit the app (fixed in ad0065e8).
