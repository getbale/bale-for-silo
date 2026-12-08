<!-- Moved verbatim from AGENTS.md on 2026-12-03. Its rules are binding for anyone changing page focus code. -->

### Focus building blocks (use them on every page)

Most focus bugs so far were the same few, re-solved page by page. Don't hand-roll these:

- **Every horizontal row is a `Services/Rail`** (`Rail.Attach(listOrItemsControl)`): Left/Right stop
  at its ends instead of jumping to another row, entering it lands on the remembered or selected item,
  the focused card pins to the start padding, and its bring-into-view never scrolls the page. Pages
  move vertically only on purpose (`Entered` → row pinning, section anchors), as the official apps do.
- **Horizontal card rails use `SkylineCardRailStyle`** (or a Skyline style based on it), with their
  card dimensions supplied to `Services/RailLayout`. Never set page-local rail padding, panel
  headroom, clipping overrides or compensating margins: the shared layout derives the zoom/ring/glow
  envelope from `CardRailMetrics` and keeps it inside the scroll viewport. Keep resting insets in
  the theme's derived styles. Vertical media grids are the shared MediaGrid instead (below), whose
  cards carry the same envelope inside each item. Run `python3 scripts/check-rail-layout.py`; a non-card
  horizontal list (tabs, filter pills, actions, metadata) must have an immediately preceding
  `<!-- rail-layout: non-card — reason -->` comment (a `//` comment for code-built non-card lists).
  Declare card lists in XAML so they can use the style without Native AOT resource lookups.
- **Every vertical media grid is the shared MediaGrid** (Stage 4, docs/ui-structure-audit.md): a GridView
  with `SkylineMediaGridStyle` (Themes/MediaCards.xaml; Library Collections too, its shelves
  start new rows inside the same grid) and `Services/MediaGrid.Attach(grid, cards, MediaGridSpec.X)`. The page sets
  only its padding and picks a preset (`MediaGridSpec`: columns, card kind, fixed card width);
  `MediaGridLayout` sizes the slots (CatalogGridLayout), the 20/30 epx gaps and the 13 epx focus headroom
  inside each card, so a header above a grid sets its tvOS gap less that headroom. Never give a grid a
  page-local item template, container style, panel or widths. Left/Right stop at row ends and Up/Down
  step exact columns (`CatalogGridNavigation`); a page only says what Up from the first row, Right from
  a row end or Down past the end does. One deliberate exception, matching the official library screen:
  in Library Browse, Right from a row's last card enters the A–Z rail at All (`OnGridRightEdge` in
  `CatalogGridPage.Library.cs`) and Left returns to the remembered card. Don't copy it to other grids.
  Empty grids show `Controls/EmptyStateView` with Core's `MediaGridEmptyState` (tvOS EmptyStateView copy).
- **Bumpers, triggers and Page Up/Down never page a ScrollViewer**, app-wide
  (`App.OnPreviewKeyDown`). Only the player maps LT/RT to dedicated skip back/forward (see below);
  elsewhere they do nothing, keeping focus on screen.
- **Back to a page restores its focus** through `IRestoresFocus` + `FocusRetry`.
- **UI artwork is disposable residency:** background/suspend and pages underneath the player release decoded bitmaps, backdrops/masks, samples and shadows through `UiResidency`; restore visible art lazily from the unchanged disk cache, preserving focus/scroll/page state. Pause does nothing. See `docs/ui-memory.md`.
- **Compare artwork by `ArtworkIdentity`, never by its signed URL:** Silo re-signs unchanged art (on every read for some
  keys), so a refresh must keep a card's bitmap, the backdrop and the tint when only the query changed. Debug
  `bale-debug.sh reentry name=off` switches off single pieces of a Home return for memory bisects (docs/ui-memory.md,
  "Home re-entry bisect"); `shell-cache=off` builds a fresh shell, while `home-tree=on` restores cached Home
  rails for comparison with the production rebuild (same doc, "Home rebuild default").
