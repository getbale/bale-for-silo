//! Focus-routing decisions (D-pad moves between zones, rails and grids), ported from
//! `src/Bale.Core/Browse/FocusRouter.cs` and `FocusMap.cs`.
//!
//! Zone ids are UTF-16 code-unit slices (`Vec<u16>`) so comparisons match .NET's ordinal string
//! equality without UTF-8 conversion.

/// UTF-16 code units matching C# `string` ordinal equality.
pub type Id = Vec<u16>;

/// `FocusMap.TopBar` ("top-bar") in UTF-16.
pub const TOP_BAR_ID: &[u16] = &[
    b't' as u16,
    b'o' as u16,
    b'p' as u16,
    b'-' as u16,
    b'b' as u16,
    b'a' as u16,
    b'r' as u16,
];

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FocusZoneLayout {
    #[default]
    Horizontal = 0,
    Vertical = 1,
    Grid = 2,
}

impl FocusZoneLayout {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Vertical,
            2 => Self::Grid,
            _ => Self::Horizontal,
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FocusEntryRule {
    #[default]
    Remembered = 0,
    Selected = 1,
    First = 2,
    Named = 3,
}

impl FocusEntryRule {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Remembered,
            1 => Self::Selected,
            3 => Self::Named,
            _ => Self::First,
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FocusEdgeKind {
    #[default]
    Stop = 0,
    NextZone = 1,
    Named = 2,
}

impl FocusEdgeKind {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::NextZone,
            2 => Self::Named,
            _ => Self::Stop,
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FocusBackDestination {
    #[default]
    Pop = 0,
    Home = 1,
    Exit = 2,
}

impl FocusBackDestination {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Pop,
            1 => Self::Home,
            _ => Self::Exit,
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusInput {
    Left = 0,
    Right = 1,
    Up = 2,
    Down = 3,
    Back = 4,
    Open = 5,
    Restore = 6,
    ItemRemoved = 7,
    None = 8,
    LeftShoulder = 9,
    RightShoulder = 10,
    LeftTrigger = 11,
    RightTrigger = 12,
    PageUp = 13,
    PageDown = 14,
}

impl FocusInput {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Left,
            1 => Self::Right,
            2 => Self::Up,
            3 => Self::Down,
            4 => Self::Back,
            5 => Self::Open,
            6 => Self::Restore,
            7 => Self::ItemRemoved,
            9 => Self::LeftShoulder,
            10 => Self::RightShoulder,
            11 => Self::LeftTrigger,
            12 => Self::RightTrigger,
            13 => Self::PageUp,
            14 => Self::PageDown,
            _ => Self::None,
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FocusRouteKind {
    #[default]
    Stop = 0,
    Move = 1,
    CloseOverlay = 2,
    EnterMenu = 3,
    NamedEdge = 4,
    Pop = 5,
    Home = 6,
    Exit = 7,
}

/// Which edge on `overlay.zone` produced a `NamedEdge` route.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EdgeDirection {
    #[default]
    Left = 0,
    Right = 1,
    Up = 2,
    Down = 3,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FocusEdge {
    pub kind: FocusEdgeKind,
    pub zone_id: Option<Id>,
    pub item: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusAddress {
    pub zone_id: Id,
    pub item: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusZone {
    pub id: Id,
    pub count: i32,
    pub entry_rule: FocusEntryRule,
    pub layout: FocusZoneLayout,
    pub columns: i32,
    pub grid_row_starts: Vec<i32>,
    pub use_grid_page_edges: bool,
    pub remembered: Option<i32>,
    pub selected: Option<i32>,
    pub named_item: Option<i32>,
    pub left: FocusEdge,
    pub right: FocusEdge,
    pub up: FocusEdge,
    pub down: FocusEdge,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusOverlay {
    pub zone: FocusZone,
    pub captures_directions: bool,
    pub return_to: Option<FocusAddress>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusMap {
    pub zones: Vec<FocusZone>,
    pub back: FocusBackDestination,
    pub default_content_zone: Option<Id>,
    pub remembered_content: Option<FocusAddress>,
    pub overlay: Option<FocusOverlay>,
    pub menu_anchor_item: Option<i32>,
    pub back_zone: Option<Id>,
}

/// Zero-allocation routing outcome referencing a zone by index (`>= 0` for `map.zones[i]`,
/// `-1` for `map.overlay.zone`) or an overlay edge direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RouteOutcome {
    pub kind: FocusRouteKind,
    /// `Some((zone_index, item))` where `zone_index >= 0` is an index into `map.zones` and `-1` is `map.overlay.zone`.
    pub target: Option<(i32, i32)>,
    /// For `FocusRouteKind::NamedEdge`, which edge on `map.overlay.zone` holds `EdgeName`.
    pub overlay_edge: Option<EdgeDirection>,
}

impl RouteOutcome {
    const fn stop() -> Self {
        Self {
            kind: FocusRouteKind::Stop,
            target: None,
            overlay_edge: None,
        }
    }

    const fn move_to(zone_index: i32, item: i32) -> Self {
        Self {
            kind: FocusRouteKind::Move,
            target: Some((zone_index, item)),
            overlay_edge: None,
        }
    }

    const fn kind_only(kind: FocusRouteKind) -> Self {
        Self {
            kind,
            target: None,
            overlay_edge: None,
        }
    }
}

impl FocusMap {
    pub fn route(&self, current: Option<(&[u16], i32)>, input: FocusInput) -> RouteOutcome {
        if input == FocusInput::Back {
            return self.back(current);
        }
        if let Some(ref overlay) = self.overlay
            && overlay.captures_directions
        {
            let on_overlay = match current {
                Some((zone_id, _)) => zone_id == overlay.zone.id.as_slice(),
                None => false,
            };
            if matches!(input, FocusInput::Open | FocusInput::Restore) || !on_overlay {
                return if is_focus_input(input) {
                    enter(&overlay.zone, -1, None)
                } else {
                    RouteOutcome::stop()
                };
            }
            let item = current.map(|(_, i)| i).unwrap_or(0);
            let mv = in_zone(&overlay.zone, -1, item, input);
            if mv.kind == FocusRouteKind::Stop
                && let Some((dir, edge)) = edge_of(&overlay.zone, input, item)
                && edge.kind == FocusEdgeKind::Named
            {
                return RouteOutcome {
                    kind: FocusRouteKind::NamedEdge,
                    target: None,
                    overlay_edge: Some(dir),
                };
            }
            return mv;
        }

        let zone_index = current.and_then(|(id, _)| self.index_of(id));
        if matches!(input, FocusInput::Open | FocusInput::Restore) {
            return self.enter_content(true);
        }
        let Some(zone_idx) = zone_index else {
            return if input == FocusInput::ItemRemoved {
                self.enter_content(true)
            } else {
                RouteOutcome::stop()
            };
        };

        let zone = &self.zones[zone_idx];
        let item = current.map(|(_, i)| i).unwrap_or(0);
        if input == FocusInput::ItemRemoved {
            if zone.count > 0 {
                return RouteOutcome::move_to(zone_idx as i32, item.clamp(0, zone.count - 1));
            }
            let next = self.neighbor(zone_idx, 1);
            return if next.kind != FocusRouteKind::Stop {
                next
            } else {
                self.neighbor(zone_idx, -1)
            };
        }

        if !contains(zone, Some(item)) {
            return RouteOutcome::stop();
        }

        if zone.id.as_slice() == TOP_BAR_ID && input == FocusInput::Down {
            return if self.menu_anchor_item == Some(item) {
                RouteOutcome::kind_only(FocusRouteKind::EnterMenu)
            } else {
                self.enter_content(false)
            };
        }

        let inside = in_zone(zone, zone_idx as i32, item, input);
        if inside.kind != FocusRouteKind::Stop {
            return inside;
        }

        let Some((_, edge)) = edge_of(zone, input, item) else {
            return RouteOutcome::stop();
        };
        match edge.kind {
            FocusEdgeKind::NextZone if matches!(input, FocusInput::Up | FocusInput::Down) => {
                self.neighbor(zone_idx, if input == FocusInput::Up { -1 } else { 1 })
            }
            FocusEdgeKind::Named => {
                if let Some(ref target_id) = edge.zone_id
                    && let Some(named) = self.index_of(target_id)
                {
                    enter(&self.zones[named], named as i32, edge.item)
                } else {
                    RouteOutcome::stop()
                }
            }
            _ => RouteOutcome::stop(),
        }
    }

    fn back(&self, current: Option<(&[u16], i32)>) -> RouteOutcome {
        if let Some(ref overlay) = self.overlay {
            let target = overlay.return_to.as_ref().and_then(|addr| {
                let idx = self.index_of(&addr.zone_id)?;
                contains(&self.zones[idx], Some(addr.item)).then_some((idx as i32, addr.item))
            });
            return RouteOutcome {
                kind: FocusRouteKind::CloseOverlay,
                target,
                overlay_edge: None,
            };
        }
        if current.is_some_and(|(id, _)| id == TOP_BAR_ID) {
            let content = self.enter_content(false);
            if content.kind == FocusRouteKind::Move {
                return content;
            }
        }
        if let Some(ref back_zone) = self.back_zone
            && let Some((cur_id, _)) = current
            && cur_id != back_zone.as_slice()
            && let Some(back_idx) = self.index_of(back_zone)
            && self.zones[back_idx].count > 0
        {
            return enter(&self.zones[back_idx], back_idx as i32, None);
        }
        RouteOutcome::kind_only(match self.back {
            FocusBackDestination::Pop => FocusRouteKind::Pop,
            FocusBackDestination::Home => FocusRouteKind::Home,
            FocusBackDestination::Exit => FocusRouteKind::Exit,
        })
    }

    fn enter_content(&self, include_bar: bool) -> RouteOutcome {
        if let Some(ref address) = self.remembered_content
            && let Some(remembered) = self.index_of(&address.zone_id)
        {
            let zone = &self.zones[remembered];
            if zone.count > 0 {
                return if address.item >= 0 && address.item < zone.count {
                    RouteOutcome::move_to(remembered as i32, address.item)
                } else {
                    enter(zone, remembered as i32, None)
                };
            }
        }

        if let Some(ref default_zone) = self.default_content_zone
            && let Some(preferred) = self.index_of(default_zone)
            && self.zones[preferred].count > 0
        {
            return enter(&self.zones[preferred], preferred as i32, None);
        }

        if let Some((idx, zone)) = self
            .zones
            .iter()
            .enumerate()
            .find(|(_, z)| z.count > 0 && z.id.as_slice() != TOP_BAR_ID)
        {
            return enter(zone, idx as i32, None);
        }

        if include_bar
            && let Some((idx, bar)) = self
                .zones
                .iter()
                .enumerate()
                .find(|(_, z)| z.id.as_slice() == TOP_BAR_ID)
        {
            return enter(bar, idx as i32, None);
        }

        RouteOutcome::stop()
    }

    fn neighbor(&self, zone_index: usize, step: isize) -> RouteOutcome {
        let mut next = zone_index as isize + step;
        while next >= 0 && (next as usize) < self.zones.len() {
            let idx = next as usize;
            if self.zones[idx].count > 0 {
                return enter(&self.zones[idx], idx as i32, None);
            }
            next += step;
        }
        RouteOutcome::stop()
    }

    fn index_of(&self, id: &[u16]) -> Option<usize> {
        self.zones.iter().position(|z| z.id.as_slice() == id)
    }
}

fn edge_of(zone: &FocusZone, input: FocusInput, item: i32) -> Option<(EdgeDirection, &FocusEdge)> {
    match input {
        FocusInput::Left => Some((EdgeDirection::Left, &zone.left)),
        FocusInput::Right => Some((EdgeDirection::Right, &zone.right)),
        FocusInput::Up if !zone.use_grid_page_edges || grid_row(zone, item).0 == 0 => {
            Some((EdgeDirection::Up, &zone.up))
        }
        FocusInput::Down if zone.layout != FocusZoneLayout::Grid => {
            Some((EdgeDirection::Down, &zone.down))
        }
        // Only the last row can hand off to Retry. A gap before an intermediate grouped row is a stop.
        FocusInput::Down if zone.use_grid_page_edges && grid_row(zone, item).1 == zone.count => {
            Some((EdgeDirection::Down, &zone.down))
        }
        _ => None,
    }
}

fn is_focus_input(input: FocusInput) -> bool {
    matches!(
        input,
        FocusInput::Left
            | FocusInput::Right
            | FocusInput::Up
            | FocusInput::Down
            | FocusInput::Open
            | FocusInput::Restore
            | FocusInput::ItemRemoved
    )
}

fn in_zone(zone: &FocusZone, zone_index: i32, item: i32, input: FocusInput) -> RouteOutcome {
    if input == FocusInput::ItemRemoved {
        return if zone.count > 0 {
            RouteOutcome::move_to(zone_index, item.clamp(0, zone.count - 1))
        } else {
            RouteOutcome::stop()
        };
    }
    if item < 0 || item >= zone.count {
        return RouteOutcome::stop();
    }
    let target = match (zone.layout, input) {
        (FocusZoneLayout::Grid, _) if zone.use_grid_page_edges => {
            grid_page_target(zone, item, input)
        }
        (
            FocusZoneLayout::Grid,
            FocusInput::Left | FocusInput::Right | FocusInput::Up | FocusInput::Down,
        ) => catalog_grid_move(item, zone.count, zone.columns, input),
        (FocusZoneLayout::Horizontal, FocusInput::Left) => item - 1,
        (FocusZoneLayout::Horizontal, FocusInput::Right) => item + 1,
        (FocusZoneLayout::Vertical, FocusInput::Up) => item - 1,
        (FocusZoneLayout::Vertical, FocusInput::Down) => item + 1,
        _ => item,
    };
    if target != item && target >= 0 && target < zone.count {
        RouteOutcome::move_to(zone_index, target)
    } else {
        RouteOutcome::stop()
    }
}

fn catalog_grid_move(index: i32, count: i32, columns: i32, input: FocusInput) -> i32 {
    if columns <= 0 || index < 0 || index >= count {
        return index;
    }
    let target = match input {
        FocusInput::Left if index % columns > 0 => index - 1,
        FocusInput::Right if index % columns < columns - 1 => index + 1,
        FocusInput::Up => index - columns,
        FocusInput::Down => index + columns,
        _ => index,
    };
    if target >= 0 && target < count {
        target
    } else {
        index
    }
}

fn grid_page_target(zone: &FocusZone, item: i32, input: FocusInput) -> i32 {
    let (start, end) = grid_row(zone, item);
    match input {
        FocusInput::Left if item > start => item - 1,
        FocusInput::Right if item + 1 < end => item + 1,
        FocusInput::Up if start > 0 => {
            let (prev_start, prev_end) = grid_row(zone, start - 1);
            let target = prev_start + item - start;
            if target < prev_end { target } else { item }
        }
        FocusInput::Down if end < zone.count => {
            let (_, next_end) = grid_row(zone, end);
            let target = end + item - start;
            if target < next_end {
                return target;
            }
            if next_end == zone.count || !zone.grid_row_starts.is_empty() {
                next_end - 1
            } else {
                item
            }
        }
        _ => item,
    }
}

fn grid_row(zone: &FocusZone, item: i32) -> (i32, i32) {
    if !zone.grid_row_starts.is_empty() {
        let starts = &zone.grid_row_starts;
        let row = match starts.binary_search(&item) {
            Ok(idx) => idx,
            Err(insert) => insert.saturating_sub(1),
        };
        let end = if row + 1 < starts.len() {
            starts[row + 1]
        } else {
            zone.count
        };
        return (starts[row], end);
    }
    let columns = zone.columns.max(1);
    let start = (item / columns) * columns;
    (start, start + columns.min(zone.count - start))
}

fn enter(zone: &FocusZone, zone_index: i32, item: Option<i32>) -> RouteOutcome {
    if zone.count <= 0 {
        return RouteOutcome::stop();
    }
    if let Some(i) = item
        && contains(zone, Some(i))
    {
        return RouteOutcome::move_to(zone_index, i);
    }
    let mut preferred = match zone.entry_rule {
        FocusEntryRule::Remembered => zone.remembered,
        FocusEntryRule::Selected => zone.selected,
        FocusEntryRule::Named => zone.named_item,
        FocusEntryRule::First => None,
    };
    if zone.entry_rule == FocusEntryRule::Remembered && !contains(zone, preferred) {
        preferred = zone.named_item;
    }
    let target = if contains(zone, preferred) {
        preferred.unwrap_or(0)
    } else {
        0
    };
    RouteOutcome::move_to(zone_index, target)
}

fn contains(zone: &FocusZone, index: Option<i32>) -> bool {
    matches!(index, Some(i) if i >= 0 && i < zone.count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(s: &str) -> Id {
        s.encode_utf16().collect()
    }

    fn zone(name: &str, count: i32) -> FocusZone {
        FocusZone {
            id: id(name),
            count,
            entry_rule: FocusEntryRule::First,
            layout: FocusZoneLayout::Horizontal,
            columns: 1,
            grid_row_starts: Vec::new(),
            use_grid_page_edges: false,
            remembered: None,
            selected: None,
            named_item: None,
            left: FocusEdge::default(),
            right: FocusEdge::default(),
            up: FocusEdge::default(),
            down: FocusEdge::default(),
        }
    }

    fn next_zone_edge() -> FocusEdge {
        FocusEdge {
            kind: FocusEdgeKind::NextZone,
            zone_id: None,
            item: None,
        }
    }

    #[test]
    fn landing_vertical_navigation_skips_empty_zones() {
        let mut bar = zone("top-bar", 4);
        bar.entry_rule = FocusEntryRule::Selected;
        bar.selected = Some(1);
        bar.down = next_zone_edge();

        let mut first = zone("first", 5);
        first.up = next_zone_edge();
        first.down = next_zone_edge();

        let mut empty = zone("empty", 0);
        empty.up = next_zone_edge();
        empty.down = next_zone_edge();

        let mut last = zone("last", 5);
        last.entry_rule = FocusEntryRule::Remembered;
        last.remembered = Some(3);
        last.up = next_zone_edge();
        last.down = next_zone_edge();

        let map = FocusMap {
            zones: vec![bar, first, empty, last],
            back: FocusBackDestination::Exit,
            default_content_zone: None,
            remembered_content: None,
            overlay: None,
            menu_anchor_item: Some(2),
            back_zone: None,
        };

        // Open enters first content zone (not top-bar)
        assert_eq!(
            map.route(None, FocusInput::Open),
            RouteOutcome::move_to(1, 0)
        );
        // Down from first skips empty to last's remembered item
        let first_id = id("first");
        assert_eq!(
            map.route(Some((&first_id, 2)), FocusInput::Down),
            RouteOutcome::move_to(3, 3)
        );
        // Up from first goes to top-bar's selected item
        assert_eq!(
            map.route(Some((&first_id, 2)), FocusInput::Up),
            RouteOutcome::move_to(0, 1)
        );
        // Down from top-bar menu anchor enters menu
        let bar_id = id("top-bar");
        assert_eq!(
            map.route(Some((&bar_id, 2)), FocusInput::Down),
            RouteOutcome::kind_only(FocusRouteKind::EnterMenu)
        );
        // Back from top-bar enters content
        assert_eq!(
            map.route(Some((&bar_id, 1)), FocusInput::Back),
            RouteOutcome::move_to(1, 0)
        );
        // Back from content exits
        assert_eq!(
            map.route(Some((&first_id, 0)), FocusInput::Back),
            RouteOutcome::kind_only(FocusRouteKind::Exit)
        );
    }

    #[test]
    fn sectioned_grid_clamps_down_to_the_last_card_of_a_short_row() {
        let mut grid = zone("cards", 7);
        grid.layout = FocusZoneLayout::Grid;
        grid.use_grid_page_edges = true;
        grid.columns = 3;
        grid.grid_row_starts = vec![0, 3, 5]; // rows: [0,1,2], [3,4], [5,6]
        grid.down = next_zone_edge();

        let mut retry = zone("retry", 1);
        retry.up = next_zone_edge();

        let map = FocusMap {
            zones: vec![grid, retry],
            back: FocusBackDestination::Pop,
            default_content_zone: None,
            remembered_content: None,
            overlay: None,
            menu_anchor_item: None,
            back_zone: None,
        };

        let cards_id = id("cards");
        // Col 2 on row 0 (item 2) -> Down into short row [3,4] lands on 4
        assert_eq!(
            map.route(Some((&cards_id, 2)), FocusInput::Down),
            RouteOutcome::move_to(0, 4)
        );
        // Col 1 on row 0 (item 1) -> Down into row 1 lands on 4
        assert_eq!(
            map.route(Some((&cards_id, 1)), FocusInput::Down),
            RouteOutcome::move_to(0, 4)
        );
        // Row 2 (last row) -> Down hands off to retry
        assert_eq!(
            map.route(Some((&cards_id, 5)), FocusInput::Down),
            RouteOutcome::move_to(1, 0)
        );
    }

    #[test]
    fn capturing_grid_overlay_uses_the_current_row_for_named_edges() {
        let mut grid = zone("menu", 6);
        grid.layout = FocusZoneLayout::Grid;
        grid.use_grid_page_edges = true;
        grid.columns = 3;
        let named = |name| FocusEdge {
            kind: FocusEdgeKind::Named,
            zone_id: Some(id(name)),
            item: None,
        };
        grid.up = named("above");
        grid.down = named("below");
        let mut map = FocusMap {
            zones: vec![],
            back: FocusBackDestination::Pop,
            default_content_zone: None,
            remembered_content: None,
            overlay: Some(FocusOverlay {
                zone: grid,
                captures_directions: true,
                return_to: None,
            }),
            menu_anchor_item: None,
            back_zone: None,
        };
        let menu = id("menu");
        let edge = |direction| RouteOutcome {
            kind: FocusRouteKind::NamedEdge,
            target: None,
            overlay_edge: Some(direction),
        };
        assert_eq!(
            map.route(Some((&menu, 4)), FocusInput::Down),
            edge(EdgeDirection::Down)
        );
        assert_eq!(
            map.route(Some((&menu, 4)), FocusInput::Up),
            RouteOutcome::move_to(-1, 1)
        );
        assert_eq!(
            map.route(Some((&menu, 1)), FocusInput::Up),
            edge(EdgeDirection::Up)
        );
        // No corresponding card in the short first row: stay within the overlay.
        map.overlay.as_mut().unwrap().zone.grid_row_starts = vec![0, 2];
        assert_eq!(
            map.route(Some((&menu, 4)), FocusInput::Up),
            RouteOutcome::stop()
        );
    }

    #[test]
    fn overlay_captures_directions_and_named_edge() {
        let mut overlay_zone = zone("menu", 3);
        overlay_zone.layout = FocusZoneLayout::Vertical;
        overlay_zone.left = FocusEdge {
            kind: FocusEdgeKind::Named,
            zone_id: Some(id("dismiss-left")),
            item: None,
        };

        let map = FocusMap {
            zones: vec![zone("cards", 5)],
            back: FocusBackDestination::Pop,
            default_content_zone: None,
            remembered_content: None,
            overlay: Some(FocusOverlay {
                zone: overlay_zone,
                captures_directions: true,
                return_to: Some(FocusAddress {
                    zone_id: id("cards"),
                    item: 2,
                }),
            }),
            menu_anchor_item: None,
            back_zone: None,
        };

        let menu_id = id("menu");
        // Left on overlay hits named edge
        assert_eq!(
            map.route(Some((&menu_id, 1)), FocusInput::Left),
            RouteOutcome {
                kind: FocusRouteKind::NamedEdge,
                target: None,
                overlay_edge: Some(EdgeDirection::Left),
            }
        );
        // Down moves inside overlay
        assert_eq!(
            map.route(Some((&menu_id, 1)), FocusInput::Down),
            RouteOutcome::move_to(-1, 2)
        );
        // Back closes overlay returning to cards[2]
        assert_eq!(
            map.route(Some((&menu_id, 1)), FocusInput::Back),
            RouteOutcome {
                kind: FocusRouteKind::CloseOverlay,
                target: Some((0, 2)),
                overlay_edge: None,
            }
        );
    }
}
