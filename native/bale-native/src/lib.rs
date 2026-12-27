//! Bale's one Rust library for its C# app: `bale_native.dll` on the Xbox, `libbale_native.so` for the .NET tests and
//! bale-cli. It holds bale-core, whose exports (`bale_core_*`, `native/bale-core/src/abi*.rs`) pass through unchanged,
//! and this crate's own exports (`bale_ui_*`, Windows only): the pages of bale-ui, to which the C# app gives a container
//! visual and its keys; and `bale_app_*` (Windows only), the pages whose logic is bale-app's (ABI 63).
//!
//! The C ABI of the pages, declared again in `src/Bale.Xbox/Services/RustUi.cs`:
//!
//! - Every call but `bale_ui_abi_version`, `bale_ui_free` and `bale_app_free` comes from the XAML UI thread, which owns the one page.
//! - A handle is a number, not a pointer. It goes stale when its page closes, and calls with a stale or foreign one
//!   change nothing: closing twice is safe.
//! - Results are HRESULTs, negative on failure; `bale_ui_key`'s is one of [`Reply`] when not negative.
//! - The two WinRT pointers are borrowed for the call. The page holds its own references, and drops them, its visuals,
//!   its graphics device and its threads' work when it closes.
//! - Panics stop at the boundary, and end the page alone (`E_UNEXPECTED`).
//! - One page at a time, Home (`bale_ui_open`), a grid (`bale_ui_grid_open`) a landing (`bale_ui_landing_open`) or
//!   Detail (`bale_ui_detail_open`, ABI 8; ABI 9 adds `bale_ui_detail_set_top`); ABI 11 adds Search (`bale_ui_grid_set_people`, the header's `field`);
//!   ABI 18 adds Choose a picture (`bale_ui_pictures_open`, `_set`, `_picture`, `_focus`); ABI 19 the player controls
//!   (`bale_ui_player_open`, `_set`, `_show`, `_progress`, `_focus`), ABI 20 its track menus (`bale_ui_player_menu`);
//!   ABI 23 introduced Requests, which uses the landing entry points since ABI 45;
//!   ABI 24 Customize Home (`bale_ui_home_sections_open`, `_set`, `_focus`, `_picture`);
//!   `bale_ui_key`, `bale_ui_focus`, `bale_ui_resize`, `bale_ui_suspend`, `bale_ui_resume`, `bale_ui_stats` and
//!   `bale_ui_close` take any of them.
//! - ABI 25: the modal dialog has its own slot beside the page's (`bale_ui_dialog_open`, `_set`, `_key`, `_focus`,
//!   `_resize`, `_power`, `_stats`, `_close`), so that it opens over a Rust page as over a XAML one.
//! - ABI 6: `bale_ui_set_accent(handle, argb)` gives any page the viewer's accent (Settings › Appearance › Accent
//!   colour, or high contrast's system colour); the host sends it after opening and on every change. Before it, a
//!   page draws with `color::ACCENT_FALLBACK`.
//! - ABI 7: `bale_ui_trueline(handle, &text, &length)` gives the open landing or grid page at rest as Trueline screen
//!   JSON (Trueline's README, "A screen"; epx from the screen's top left), freed with `bale_ui_free`. E_NOTIMPL for
//!   Home; S_FALSE before the page is built. ABI 8 adds the Detail page to it.
//!
//! ABI 42 adds the synopsis reader payload to `bale_ui_dialog_set`.
//! ABI 44 adds Request Detail to the Detail page's JSON: the action kinds `request`, `requesting`, `request-again`,
//! `open`, `status` (unfocusable, with `icon` `clock`, `download` or `info`), `cancel` and `follow` (`on`), and the hero's
//! `alert`.
//! ABI 47 adds independent passive surfaces drawn from the host overlay model.
//! ABI 46 adds `bale_ui_detail_action_rect` so the host can anchor a menu without the debug Trueline export.
//! ABI 48 adds the host's text fields over any page (`bale_ui_field_events`, `_set`, `_text`, `_focus`,
//! `_keyboard`; `field_abi.rs`): Rust draws and edits them, and `bale_ui_key` gives the focused field each key first.
//! ABI 49 adds the toast (ui-components B.3 item 6; `toast_abi.rs`: `bale_ui_toast_open`, `_show`, `_clear`, `_close`)
//! and `bale_ui_bar_toast_room`, where the toast goes in the Rust top bar.
//! ABI 50 adds the Detail action `"coming-soon"` (ui-pages B.1, decisions #41): the white, labelled pill in Play's
//! place with no icon, progress or time left; it takes focus and Select does nothing.
//! ABI 56: `bale_ui_player_menu` and the player's menu events (5, 6) are gone; the host opens Audio and Subtitles in
//! the shared menu panel (`panel_abi.rs`, ui-components §B.3 item 3), hung from `bale_ui_player_button_rect`. The
//! player's stats no longer carry `menu_open`.
//! ABI 57 adds the Options shelf opener glyph and removes the player button rect export.
//! ABI 58 adds `bale_ui_bar_open`'s kind (the back bar in its own slot), the bar's tagline and anchored tabs.
//! ABI 59 adds `explore` to a card of a Detail section: the Explore all card that ends the row.
//! ABI 60 adds `play_sign` to a Detail section: every card carries the play sign (the trailers); `kind`: what the
//! section is, so that a late one above it doesn't cost it its focus and scroll; and `accessible_count` to a season tab.
//! ABI 61 makes the text of the Detail page's events 1 and 3 say what they are about, and adds `number` to a season tab;
//! events 7 (Select on a season tab) and 8 (a press at the end of the episodes); the shape of a loading page's skeleton;
//! to a section `loading`, the episodes of a title whose seasons aren't known yet, and `empty`, a season without any; to
//! the page's JSON `focus`; and focus on a card stays on it by the card's id.
//!
//! ABI 63 adds the pages that run themselves (`app_abi`; the JSON is in native/bale-app/src/host.rs). The host keeps such a
//! page as long as there is a way back to it, and shows it when its XAML page is on screen:
//! - `bale_app_create(session, json, len, &app)`: a page (`Start` says which), which reads through that API session.
//!   `bale_app_free(app)`, from any thread, ends it.
//! - `bale_app_open(app, compositor, container, width, height, scale, assets, len, json, len, requests, &handle)` puts it on
//!   screen (`Attach`). `handle` is a page's like any other here: `bale_ui_key`, `_focus`, `_resize`, `_close` and the rest
//!   take it. `requests` gets what the page asks the host for (`Request`), always from the message loop, never within a call.
//! - `bale_app_tell(app, json, len)`: what happened (`Told`). Without effect while the page is not on screen.
//! - `bale_app_menu_card(app, &text, &len)`: the focused card as the card menu takes it, freed with `bale_ui_free`; S_FALSE
//!   when there is none.
//!
//! ABI 64: `bale_app_create` makes every kind of page, a person's too, and `bale_ui_grid_set_person` is gone.
//!
//! ABI 65: the Calendar too, and `bale_ui_calendar_*` are gone. `bale_app_over_shell(app, container, width, height, scale)`
//! gives a page a container over the shell when it asks for one (its month picker); null takes it back. `bale_ui_key` takes
//! the bumpers, and a release does something while the picker is open.
//!
//! ABI 66: the Requests page and the page of a requested title too. The Detail page's JSON has the action kinds
//! of ABI 44 no more, and `bale_ui_detail_set` takes no card: the JSON's `focus` says where focus goes.
//! `bale_app_fail_next_call` (debug server) takes whether the call gets the answer of a server that has nothing, instead of
//! none.
//!
//! ABI 67: the landings too. `bale_app_card_menu(app, &text, &len)` gives the menu of the focused card with its rows, for a
//! page that does itself what they say.
//!
//! ## The grid pages (ABI 4, unchanged in 5)
//!
//! Search (ui-pages.md B.2 item 5), and the drawing of the ABI 63 pages with a grid. The host keeps the server calls
//! and the artwork cache; the DLL draws and drives the page, its header controls included.
//!
//! - `bale_ui_grid_open(..., title, card_kind = 0, events, &handle)`: the page starts with its skeleton.
//! - `bale_ui_grid_set_items(handle, json, append, focus, line)`: `{"badge_style": {...} | null, "items": [...]}`. An item:
//!   `id`, `title`, `name` (what a screen reader says; the title if absent), `picture` (the host's key, or null),
//!   `progress` (0 to 1, or null), `watched`, `episodes_left` (or null) and `badges`: `[{"position": "top_left" |
//!   "bottom_left" | "bottom_right" | "left_edge" | "right_edge", "text", "fill", "ink", "edge"}]`, colours as
//!   0xAARRGGBB numbers, text already uppercased if the overlay style says so. `badge_style` holds the overlay's
//!   sizes in epx (`font_size`, `weight`, `tracking`, `height`, `pad_x`, `pad_y`, `border`, `radius`, `gap`, `inset`,
//!   `status_reserve`, `scale`) and `band`, `flush_edges`. Shelves: `"sections": [name | null, ...]` and each item's
//!   `section` (an index into it): each shelf starts a new row, the focused card's shelf is named in the controls
//!   slot and the others are dimmed.
//! - ABI 62: `bale_ui_grid_set_card(handle, index, json)`: one item anew in its place, the same JSON with that item alone,
//!   after its menu changed it. Picture, focus and scroll stay.
//! - `bale_ui_grid_set_header(handle, json)`: `{"count": text | null, "caption": text | null, "controls": [{"label",
//!   "detail", "glyph": "sort" | "filter" | "clear" | null, "badge", "active", "name"}], "letters": {"jump": index |
//!   null, "chosen": entry} | null}`: the count after the title,
//!   the note over the title line, and B.4 selector pills on its right (PM-Grid-1: Up from the first row reaches
//!   them, Down returns to the remembered card). With nothing under the header that can take focus (the skeleton,
//!   an empty page), focus is on the first control. `letters`: Library Browse's A–Z column (PM-Grid-3), opened by the
//!   `jump` control and by Right from a row's last card; `chosen` is the current entry (0 All, 1 #, 2.. A–Z).
//! - `bale_ui_grid_focus_control(handle, index)`: focus on a control (a closed panel returns to its pill).
//! - `bale_ui_grid_set_state(handle, state, heading, hint)`: 0 items, 1 skeleton, 2 empty (heading and hint), 3 error
//!   (heading, with Retry). `bale_ui_grid_set_action(handle, label)`: a button under an empty page's message or under
//!   an error's Retry (Clear filters); an empty label removes it. `bale_ui_grid_set_more(handle, more)`: the next page 0 idle, 1 loading, 2 failed.
//! - `bale_ui_grid_picture(handle, key, path, cached)`: the file of a wanted picture, or a null path when there is none.
//! - `bale_ui_grid_focus_item(handle, index)`: focus on a card without a slide (a return to the page); ABI 11: -1 puts
//!   focus under the header (the remembered card, or the first button under a message: a failed search's Retry).
//! - `events(kind, index, extra, text, length)`, called on the UI thread and never inside a call to the DLL; `text` is
//!   UTF-8, valid during the call only:
//!   1 activate (`index`, `text` = the item's id); 2 the pictures wanted now (`text` = a JSON array of keys, nearest
//!   first: download those, release any other); 3 focus (`index` = the card or -1 for a Retry button, `extra` = the
//!   last card on screen at rest, `text` = its name, for the host's screen-reader peers); 4 near the end (`index`,
//!   `extra` as in 3: load the next page if there is one); 5 retry the first page; 6 retry the next page; 7 a header
//!   control was activated (`index`); 8 focus on a header control (`index`, `text` = its name); 9 the action button
//!   (`bale_ui_grid_set_action`) was chosen; 10 an A–Z entry was picked (`index` = the entry, `extra` = 1 when the
//!   column was opened from a card: focus the new first card; 0: it was opened from "Jump to letter", which keeps
//!   focus). While the column is open, event 3 names the highlighted entry with `index` -1. ABI 10: 11 a person's bio
//!   was activated (open it in full); 12 focus on the bio (`text` = its name).
//! - ABI 11, Search (ui-pages.md B.2 item 5): the header's `"field": epx | null` makes the title line Search's line, one
//!   L under the top bar and a button high, with no title: its left part, `field` epx wide, is left to the host's text
//!   field, and the count follows it as caption text when it fits before the controls (the filters). Up from the
//!   controls leaves (`bale_ui_key` reply 2: the host's field). `bale_ui_grid_set_people(handle, json)`: `[{"name",
//!   "picture": key | null}]`, the People rail in a leading row between the header and the cards (an empty array takes
//!   it away); its photos come through events 2 and `bale_ui_grid_picture` like the cards'. Focus order: controls →
//!   people → cards; Down from a person goes to the first-row card under it. `bale_ui_grid_focus_person(handle,
//!   index)`: focus on a person without a slide (a return from that person's page). Events: 13 a person was activated
//!   (`index`); 14 focus on a person (`index`, `text` = the name).
//!   Leaving up and going back are `bale_ui_key`'s replies, so that one press is one step for the host.
//!
//! ABI 34: bale_ui_close(handle, transition) leaves the last grid, landing or Detail visual
//! on the outgoing host until XAML unloads it when transition is nonzero. It also adds a final disk-hit flag to grid, landing and detail picture deliveries, and focus index
//! (-1 for no restore) and resting line to grid_set_items. bale_ui_return_slot reads the focused
//! landing slot or grid line. bale_ui_artwork_pending returns 1 for visible disk decodes still pending.
//!
//! ABI 36: `bale_ui_panel_update(handle, json)` gives the open menu panel new row state and keeps its focus and scroll;
//! the panel JSON adds rows' `muted` (dimmed, still focusable).
//!
//! ABI 37: the library-panel look of ABI 36 is gone (no `eyebrow`, `header_divider`, `mark`, `trail`, `row_radius`,
//! `row_gap`, `mark_w`, `row_pad`, `focus_bold`, `chrome` or text sizes): the grid pages' Sort and Filter are plain menus.
//!
//! ABI 38: menu rows can be nonfocusable `heading` rows or use `destructive` ink. Customize Home's row options
//! event supplies the Rust row's top in epx as text. The profile editor uses the Settings choice renderer through
//! `bale_ui_signin_choice` and `bale_ui_signin_choice_close`. Its choice events are 6 (chosen) and 7 (focus),
//! with the option index in the first argument. Choice JSON may supply a `checks` array of checked indices.
//!
//! ABI 39: `bale_ui_player_options` draws the Options card from XAML's measured boxes, text and scroll viewport.
//! The player's stats include `options_open` and, when open, `options` with its `tab`, `focused_row` and `scroll_epx`.
//! ABI 40: an Options text piece can mark a tracked line as `fits_in_xaml` so the Rust layout keeps it whole.
//! ABI 41: `bale_ui_player_options` is gone; `bale_ui_player_shelf` draws the Options shelf over the controls from the
//! host's model (null JSON closes it) and `bale_ui_player_shelf_picture` gives a chapter thumbnail's file. The player's
//! stats `options` has `tab`, `on_tab`, `focused_item`, `stats_page` ("n/N") and `scroll_epx`.
//!
//! ## The landing pages (ABI 5)
//!
//! Home, a library's Recommended and For You (ui-pages.md B.1): the hero over rows of rails, under the host's top bar.
//! The host keeps the server calls, the artwork cache, the top bar and Back; the DLL draws the page and moves focus in
//! it.
//!
//! - `bale_ui_landing_open(compositor, container, width, height, scale, assets, assets_length, events, &handle)`: the
//!   page starts with its skeleton.
//! - `bale_ui_landing_set_rows(handle, json, row, column)`: `{"badge_style": {...} | null, "rows": [{"title", "shape":
//!   "poster" | "wide", "column": remembered card, "slot": visible slot, "cards": [...]}]}`. A card is a grid item (`id`, `title`, `name`, `picture`, `progress`,
//!   `watched`, `episodes_left`, `badges`) with `explore` (the row's Explore all end card), `art` and `hero`. `art`, on a
//!   wide card without a `picture` (absent: the card's fill): `{"kind": "title", "logo": key, "background": key or
//!   absent}`, the logo over the background blurred, or `{"kind": "poster", "key": key}`, the whole poster over its own
//!   edges. `hero`: `{"title",
//!   "logo" (a picture key, or null), "backdrop" (a key, or null), "metadata": [the line's text, then with one genre
//!   fewer each], "ratings": [{"text", "sample" (the source's longest score, or null), "fill", "ink", "outline"}],
//!   "synopsis", "details", "credit" (the details line's first part when it is the credit, which gives way to the
//!   playback parts; else empty)}`. Focus goes to card (`row`, `column`) when there is one (-1: the first card), and the hero
//!   shows it at once.
//! - `bale_ui_landing_set_state(handle, state, heading, hint, label)`: 0 the rows, 1 the skeleton, 2 empty (heading,
//!   hint, and a button when `label` isn't empty), 3 error (heading, and the button `label`).
//! - `bale_ui_landing_set_hero(handle, json)`: `{"id", "metadata": [...] | null, "ratings": [...], "details": text |
//!   null, "credit"}`, what the host learned of a card later (the title's ratings and credit).
//! - `bale_ui_landing_picture(handle, key, path, cached)`, `bale_ui_landing_focus_card(handle, row, column)`: as the grid's.
//! - `bale_ui_landing_focused_art(handle, rect)`: the focused card's art at rest (left, top, width, height in epx), S_FALSE when no
//!   card has focus; the host anchors its card menu on it.
//! - `events(kind, first, second, text, length)`: 1 activate (`first` row, `second` column, `text` the card's id); 2
//!   the pictures wanted now (`text` a JSON array of keys, nearest first: download those, release any other); 3 focus
//!   (`first` row or -1 for the state's button, `second` column, `text` its name); 4 the hero settled on a card (row,
//!   column, its id: time for its ratings and credit); 5 the state's button was chosen. Up from the first row and Back
//!   are `bale_ui_key`'s replies.
//!
//! ## The Detail page (ABI 8)
//!
//! A title's page (ui-pages.md B.1 Detail): the hero, the action row and the sections, over the whole host page (no
//! top bar). The host keeps the server calls, the artwork cache, the reader, the player, the menus and Back.
//!
//! - `bale_ui_detail_open(compositor, container, width, height, scale, assets, assets_length, events, &handle)`: the
//!   page starts with its skeleton.
//! - `bale_ui_detail_set(handle, json, section, column)`: `{"badge_style": {...} | null, "hero": {as a landing card's},
//!   "actions": [{"kind": "play" | "restart" | "trailer" | "watchlist" | "more" | "coming-soon", "label", "detail" (Resume's time
//!   left, or null), "progress" (0 to 1, or null), "on" (watchlist: on the list)}], "sections": [{"kind" (what the
//!   section is, any text; none: it is known by its place and card count), "title", "count"
//!   (text, or null), "shape": "cast" | "poster" | "wide" | "facts", "cards": [grid items, cast cards with "role"],
//!   "facts": [{"label", "value"}] (the Details facts, one focus stop; no cards), "tabs": [{"name", "number" (the
//!   season's, by which the events name the tab), "count",
//!   "accessible_count" (the count in the tab's name for the host; none: "count"),
//!   "watched" (0 to 1)}] (the episodes' season tabs, in place of the heading; a card's "season" is its tab; a card
//!   with no "picture" may have "title_art": {"logo", "background" (or none)}, the logo over the background blurred;
//!   "explore": the Explore all card that ends a poster row; "gap": {"heading", "date", "spoken" (the card's
//!   name for the host), "still" or "background" (a picture key, or neither), "missing", "opens"}: an episode that isn't
//!   here, the two lines over that picture darkened (gray when "missing"); Select does nothing on it, unless it "opens"),
//!   "play_sign" (every card carries the play sign), "selected" (the selected tab), "remember" (the card the rail rests on)}]}`. Focus
//!   goes to card (`section`, `column`) when both are 0 or more, else stays on its button or card, wherever that is
//!   now (first: the action row; one that is gone: Play).
//! - `bale_ui_detail_set_state(handle, state, heading, label)`: 0 the content, 1 the skeleton, 3 error (heading, and
//!   the button `label`). ABI 61: with 1, `heading` is what the skeleton has under the action row: "movie" (or empty)
//!   the cast, "series" the episodes (a pill for the season tabs over wide cards), "none" nothing. Another one while the
//!   page loads draws the skeleton again; any other text is E_INVALIDARG.
//! - ABI 61: a section with `"loading": true` and no tabs, cards or skeletons is the episodes before their seasons are
//!   known: the "series" skeleton's pill and cards, in the same places, where the tabs and the cards then come. It has
//!   no heading and takes no focus. A section with `"empty": text`, tabs and no cards says the text where its cards would
//!   start (and shows no skeleton cards); the row keeps its height and only its tabs take focus: focus on an episode that
//!   goes with this drawing moves to the selected tab.
//! - "remember" and "remember_slot" (ABI 9) are any section's, in the page's first drawing as in every other. A section
//!   that differs in nothing else keeps its visuals and moves to the place (ABI 61: it was drawn again).
//! - ABI 61: `"focus"` in the JSON puts focus somewhere in the same drawing: `{"section", "column"}` as the call's two
//!   numbers, which it goes before, or `{"action": index in this JSON's "actions"}` as `bale_ui_detail_focus_action` right
//!   after the call. `bale_ui_detail_set_top` takes the action alone. Null, none, or a place that isn't there: it stays.
//! - ABI 61: focus that stays on a card stays on the one with its "id" in the section of the same "kind", wherever that is
//!   now, in the visible slot it had. The host need not name it: it learns of focus from posted events, so what it knows
//!   may be a press behind, and a "remember" without "remember_slot" doesn't move the row that has focus. What goes before
//!   this, if it is there: `"focus"`, the call's two numbers, that row's "remember" with "remember_slot". A card that is
//!   gone, or has no "id" or no "kind" to know it by: the row goes where "remember" says, as before.
//! - `bale_ui_detail_picture(handle, key, path, cached)` as the grid's; `bale_ui_detail_focus_action(handle, index)`.
//! - ABI 9: `bale_ui_detail_set_top(handle, json)`: the hero and the actions alone, from `bale_ui_detail_set`'s shape
//!   (its sections ignored); a section's "remember_slot" puts the remembered card in that visible slot once, and
//!   "skeletons_before"/"skeletons_after" draw skeleton cards (no focus) at the rail's ends (a season loading).
//! - `events(kind, first, second, text, length)`: 1 a card chosen (section, column); 2 the pictures wanted now
//!   (as the landing's); 3 focus (`first` -2 the synopsis, -1 action `second`, -3 the state's button, -4 season tab
//!   `second`, -5 nothing on the page (the host's back bar), else section and column); 4 an action chosen (its index,
//!   `text` its kind); 5 Select on the synopsis (open the
//!   reader); 6 the state's button. Back, and Up from the first zone (to the host's back bar, TB-9), are `bale_ui_key`'s
//!   replies.
//!   ABI 61: 7 Select on a season tab (`first` the tab; focus stays); 8 a new press Left (`first` -1) on the first or
//!   Right (1) on the last card of a section with tabs, where nothing moves (never the repeats of a held key).
//! - ABI 61, `text` of 1, 3 and 7: what the event is about, since its indices may belong to an older drawing. A card
//!   `{"row": its section's "kind" or null, "item": its id, "column", "slot": the visible slot it rests in, "name"}`, the
//!   facts the same with "item" null; an action `{"action": its kind, "name"}`; a season tab `{"tab": its "number", or its
//!   index without one, "name"}`; the synopsis `{"synopsis": true, "name"}`; the state's button and nothing `{"name"}`.
//!   "name" is what a screen reader says (`tests/data/detail-events.json` has one of each).
//!
//! ## Settings (ABI 12)
//!
//! Settings (ui-pages.md B.2 item 8): the title, the category column and the focused category's rows, under the
//! host's top bar. The host keeps every setting, its panels and sub-pages, and Back's step out of the page.
//!
//! - `bale_ui_settings_open(compositor, container, width, height, scale, assets, assets_length, events, &handle)`.
//! - `bale_ui_settings_set(handle, json)`: `{"title", "categories": [{"label", "lines": [{"kind": "header", "text"} |
//!   {"kind": "row", "label", "value", "chevron", "destructive", "locked", "description"} | {"kind": "result",
//!   "text"} | {"kind": "sample", "text"}]}]}`, as they are now; focus stays where it was as far as it still exists.
//! - `bale_ui_settings_focus(handle, category, row)`: focus on a category (`row` -1) or its row, without a slide.
//! - `events(kind, first, second, text, length)`: 1 a row chosen (category, row); 2 focus on a category (index, -1, its
//!   label); 3 focus on a row (category, row, its name). Up from the first category and Back from a category are
//!   `bale_ui_key`'s replies.
//! - ABI 13, the choice panel: `bale_ui_settings_choice(handle, json)`: `{"title", "hint", "options": [label, ...],
//!   "selected": index | null}` opens it over the page (the dialog scrim), focus on `selected`; Up and Down move, Select
//!   closes it with event 4 (`first` the option: store it), Back closes it with event 6; event 5 is focus on an option
//!   (index, -1, its label). `bale_ui_settings_choice_close(handle)`: the host's Back closes it (S_FALSE: none open).
//!   Focus on the page stays on the row meanwhile.
//! - ABI 14, the caption look: a sample line may carry `"look": {"font", "size" (epx), "color" (ARGB), "outline": ARGB |
//!   null, "fill": ARGB | null, "position": "bottom" | "lower_third" | "top"}`, drawn as SettingsPage's preview; a choice
//!   may carry `"sample"` (the text) and `"previews": [look, ...]`, one per option, shown above the options for the
//!   focused one.
//! - ABI 15, the accent chooser: `bale_ui_settings_accent(handle, json)`: `{"title", "swatches": [{"paint": "server" |
//!   "wheel" | ARGB, "name"}], "selected", "custom": {"title", "hint", "colors": [{"argb", "name"}] (by hue, then
//!   shade), "selected": index | null, "focus", "shades"}}` puts the swatch strip in the list's place, focus on
//!   `selected`; Left and Right move, Select on the wheel opens the custom panel (Left/Right the hue, Up/Down the
//!   shade). Events: 7 focus (`text` the swatch's name), 8 a strip swatch chosen (`first`), 9 a custom colour chosen
//!   (`first`), 10 Back closed the chooser; each choice closes it. `bale_ui_settings_accent_back(handle)`: the host's
//!   Back closes the custom panel if open, else the chooser (S_FALSE: neither open).
//!   Optional, still ABI 15: each swatch and custom colour may carry `"sample"` (ARGB, the page gradient's centre it
//!   would give), drawn under the strip and following focus (PM-Settings-3). `bale_ui_settings_set`'s JSON may carry
//!   `"single": true`: one column, no category list (Settings › Accounts); focus stays in the first category's rows,
//!   Left does nothing and Up from the first row leaves.

#![cfg_attr(not(windows), allow(dead_code))]

// Linked for its exports.
use bale_core as _;

#[cfg(windows)]
mod abi;
#[cfg(any(windows, test))]
mod art_json;
#[cfg(any(windows, test))]
mod detail_json;
#[cfg(any(windows, test))]
mod dialog_json;
#[cfg(any(windows, test))]
mod look;
#[cfg(any(windows, test))]
mod panel_json;
#[cfg(any(windows, test))]
mod toast_json;

/// The wire format declares shades per hue. Each hue must fill a complete
/// column, and the wheel needs at least one column to receive focus.
fn valid_custom_grid(wheel: bool, colors: usize, shades: usize) -> bool {
    !wheel || (shades > 0 && colors >= shades && colors.is_multiple_of(shades))
}

/// What became of a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum Reply {
    /// Not one of the page's keys.
    NotHandled = 0,
    /// The page's, edges included, so that XAML moves no focus for it.
    Handled = 1,
    /// Up at the top of the page: the host may take focus.
    LeaveUp = 2,
    /// Back with nothing left to go back to on the page: the host goes back.
    LeaveBack = 3,
}

/// The reply to a press: `changed` is whether it did something on the page.
#[cfg(any(feature = "debug-probes", test))]
fn reply(up: bool, back: bool, changed: bool) -> Reply {
    match (changed, up, back) {
        (false, true, _) => Reply::LeaveUp,
        (false, _, true) => Reply::LeaveBack,
        _ => Reply::Handled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_needs_a_nonempty_rectangular_grid() {
        assert!(!valid_custom_grid(true, 0, 3));
        assert!(!valid_custom_grid(true, 2, 3));
        assert!(!valid_custom_grid(true, 5, 3));
        assert!(!valid_custom_grid(true, 6, 0));
        assert!(valid_custom_grid(true, 6, 3));
        assert!(valid_custom_grid(false, 0, 3));
    }

    #[test]
    fn only_a_press_the_page_had_no_use_for_leaves_it() {
        assert_eq!(reply(true, false, true), Reply::Handled);
        assert_eq!(reply(false, true, true), Reply::Handled);
        assert_eq!(reply(true, false, false), Reply::LeaveUp);
        assert_eq!(reply(false, true, false), Reply::LeaveBack);
        // An edge stays put.
        assert_eq!(reply(false, false, false), Reply::Handled);
    }
}
