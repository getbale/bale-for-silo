# Bale UI specification: state, memory and information architecture

Part of the UI specification; start at `ui-spec.md` (the index: how to change the UI, principles, status,
migration). This file holds Part B's B.5 State and memory and B.7 Information architecture. Section IDs are the same as before the split (2026-12-07), so
references such as "B.2 item 7" or "§2.3 rule 4" still name the same text.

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
