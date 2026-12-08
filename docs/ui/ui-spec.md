# Bale UI specification

Status: Bale's own opinionated TV design (owner 2026-12-02), written so a designer, a person or an agent can derive
every layout number instead of tuning it by hand. Committed 2026-12-02; presented to Silo's UI/UX lead when they
are ready (they work per surface: phone, tablet and TV each have their own design language).

The specification has two layers:

- **Part A, Foundation (any surface):** platform inputs, tokens and formulas. Nothing in it is TV-specific; a phone or
  tablet spec could reuse it with its own surface rules.
- **Part B, TV surface (Bale):** how Bale's pages use the foundation: hero, rows, focus, overlays and each page.

Code follows this specification. When the two disagree, one is a bug: fix the code, or change the spec on purpose.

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
| B.2 item 8 Settings | Approved 12-07 (categories, rows, panels, descriptions, accent); its sub-pages (Accounts, Diagnostics, Home sections editor) not specced |
| B.3 Overlays | Approved (12-02/12-03); on v2 (12-07) |
| B.4 Components, B.5 State and memory | Approved (12-03); B.4 Pills built, console-checked 12-05 (fade timing not checked) |
| B.4 Top bar (icon bar), B.4 Icons | Approved (12-05, renders); generators updated (12-05); built (replaces the 12-04 text bar) |
| B.4 Back bar | Approved (12-05, renders); generators updated (12-05); built |
| B.1 Detail action row (Play labelled, other actions expand on focus), B.4 Season tabs (scroll, expanding count, progress shade) | Approved (12-06, renders); generators updated (12-06); built, season tab scroll and expand console-checked 12-07 |
| B.4 Wide card art (Home/library progress rows, episode rail) | Approved (12-06, renders); built |
| B.4 Loading (page skeletons, Bale mark, player and app start) | Approved (12-07, animated renders); player buffering pending owner review |
| B.7 Information architecture | Draft |

The specification is split into an index (this file) and four parts. Section IDs are stable across files;
find a section here, then open its part:

| Part | File | Sections |
|---|---|---|
| A: Foundation (any surface) | `ui-tokens.md` | §2 Platform inputs, tokens and formulas (§2.1–§2.5) |
| B: TV surface | `ui-pages.md` | B.1 Hero and rows, B.2 Pages (items 1–8) |
| B: TV surface | `ui-components.md` | B.3 Overlays, B.4 Components (pills, top bar, back bar, icons, season tabs, wide card art, …) |
| B: TV surface | `ui-architecture.md` | B.5 State and memory, B.7 Information architecture |
| (this file) | `ui-spec.md` | §0 How to change the UI, §1 Principles, status, B.6 Migration status |

Agents: read this index first, then only the part your task names. A change to a part also updates the status
table below when it changes a section's status.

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

## B.6 Migration status

`LayoutTokens` (Bale.Core) computes every token and derived value above from the platform inputs, with tests that
match the generator's numbers for Xbox, tvOS and Roku. Pages move to it behind layout v2 one at a time; until a page
has moved, its code still follows the v1 rules kept in `docs/ui/archive/ui-spec-v1.md` (for reading only).
Since 12-07 every page has a v2 version and v2 is the default in every build (debug `layout v2=off` shows
v1 for comparison); next: a console pass over every page, then deleting the v1 code.

| Page | On layout v2 |
|---|---|
| Home, library landings, movie and series Detail | yes |
| Grid pages (CatalogGrid, LibraryCollections), Search, Shell top bar | yes |
| Person | yes (behind the v2 preview, 12-07) |
| Overlays (§B.3) | yes |
| Calendar | yes (provisional; always on, no preview gate) |
| Settings | yes (behind the v2 preview, 12-07; console-checked 0.2.985) |

Loading (B.4 Loading, approved 12-07): until it is built, pages still use the platform ring in six hand-set sizes
(64, 32, 28, 14, 13 epx and Calendar's default).

Once every page reads `LayoutTokens`, a build check fails on literal layout sizes in XAML.

## Input, focus and motion

What happens on input (focus moves, Back, returns, overlays, loading states, the player's keys, timing) lives in
`docs/ui/behavior-spec.md`, with rule IDs that tests cite. Old section numbers of this file (§3–§9) are mapped in
`docs/ui/archive/ui-spec-v1.md`.
