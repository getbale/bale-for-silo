//! A page's menu (ui-components.md B.3 item 3): rows to choose from, over the page. The page says what each level of it has;
//! it closes when the page says so, and not by itself.

use bale_core::layout_helpers::NativeOverlayMenuLayout;
use ui::input::{Action, Press};
use ui::panel::{Content, Row};

use super::layout::TOKENS;
use super::menu_places::{MENU_SCRIM, Spot, heading_height, menu_padding, menu_panel, row_height};
use super::open::{Asker, What};
use super::{Overlays, Step, Window};
use crate::card_menu::{CardAction, Entry};
use crate::host::{Menu, MenuRow, Told};

/// Where a menu that a page asks for opens.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    /// Known from what the page says.
    At(Spot),
    /// Over this button of the page, which only its drawing can find.
    Over { button: usize },
}

pub struct OpenMenu {
    menu: Menu,
    place: Place,
    spot: Spot,
    /// What the rows of a card's menu do. None: a page's own menu.
    card_actions: Option<Vec<CardAction>>,
}

/// A menu whose button is being found ([`Step::FindButton`]).
pub struct Waiting {
    number: u64,
    asker: Asker,
    menu: Menu,
}

impl Waiting {
    pub(super) fn is_of(&self, asker: Asker) -> bool {
        self.asker == asker
    }
}

impl OpenMenu {
    pub(super) fn of_card(entries: &[Entry], spot: Spot) -> Self {
        let row = |entry: &Entry| MenuRow {
            title: entry.label.into(),
            ..MenuRow::default()
        };
        let menu = Menu {
            rows: entries.iter().map(row).collect(),
            ..Menu::default()
        };
        Self {
            menu,
            place: Place::At(spot),
            spot,
            card_actions: Some(entries.iter().map(|entry| entry.action).collect()),
        }
    }

    pub(super) fn is_of_card(&self) -> bool {
        self.card_actions.is_some()
    }

    /// What a screen reader calls it.
    pub(super) fn name(&self) -> &str {
        self.menu.title.as_deref().unwrap_or("Card actions")
    }

    /// Left goes back from a level that the title leads back from, or closes the menu.
    fn takes_left(&self) -> bool {
        self.menu.drill_in || self.menu.closes_on_left
    }

    fn can_choose(&self, row: usize) -> bool {
        self.menu.rows.get(row).is_some_and(is_choice)
    }

    /// The row that the menu opens on: the one the page names, or the first that can be chosen.
    fn first_row(&self) -> usize {
        if self.can_choose(self.menu.focus) {
            return self.menu.focus;
        }
        self.menu.rows.iter().position(is_choice).unwrap_or(0)
    }

    pub(super) fn content(&self, accent: u32) -> Content {
        let tokens = &*TOKENS;
        let panel = self.panel();
        let is_capped = panel.is_capped != 0;
        let small = |value: f64| value as f32;
        Content {
            title: self.menu.title.as_deref().unwrap_or_default().to_owned(),
            drill_in: self.menu.drill_in,
            rows: self.menu.rows.iter().map(row).collect(),
            focus: self.first_row(),
            divider_before: self.menu.divider_before,
            accent,
            scrim: if self.spot.is_beside_rows() {
                0.0
            } else {
                MENU_SCRIM
            },
            panel: [panel.left, panel.top, panel.width, panel.height].map(small),
            rows_height: small(panel.rows_height),
            capped: is_capped,
            show_header: self.menu.title.is_some() || is_capped,
            pad: small(menu_padding(self.spot)),
            gap_s: small(tokens.gap_small),
            gap_m: small(tokens.gap_medium),
            radius: small(tokens.panel_radius),
            header_h: small(tokens.menu_header_height),
            header_top: small(tokens.menu_header_top_inset),
            icon_size: small(tokens.button_icon_size),
            one_line_h: small(row_height(self.spot, false, false)),
            two_line_h: small(row_height(self.spot, false, true)),
            group_h: small(heading_height()),
        }
    }

    fn panel(&self) -> NativeOverlayMenuLayout {
        let height = |row: &MenuRow| row_height(self.spot, row.heading, value(row).is_some());
        let heights: Vec<f64> = self.menu.rows.iter().map(height).collect();
        let has_divider = self.menu.divider_before > 0;
        menu_panel(self.spot, &heights, self.menu.title.is_some(), has_divider)
    }
}

fn is_choice(row: &MenuRow) -> bool {
    !row.disabled && !row.heading
}

/// What is blank has no line.
fn value(row: &MenuRow) -> Option<&String> {
    row.value.as_ref().filter(|value| !value.trim().is_empty())
}

fn row(row: &MenuRow) -> Row {
    Row {
        label: row.title.clone(),
        value: value(row).cloned(),
        drill_in: row.drill_in,
        selected: row.selected,
        enabled: !row.disabled,
        muted: row.muted,
        heading: row.heading,
        destructive: row.destructive,
    }
}

fn place_of(menu: &Menu) -> Place {
    if let Some(button) = menu.button {
        return Place::Over { button };
    }
    Place::At(match (menu.beside_rows, menu.anchor) {
        (Some(top), _) => Spot::BesideRows { top },
        (None, Some([_, top, _, height])) => Spot::Under {
            bottom: top + height,
        },
        (None, None) => Spot::under_title_line(),
    })
}

/// The open menu is the page's that asked.
impl Overlays {
    pub(super) fn ask_for_menu(&mut self, number: u64, asker: Asker, menu: Menu) -> Vec<Step> {
        match place_of(&menu) {
            Place::At(spot) => self.show_menu(number, asker, menu, spot),
            Place::Over { button } => {
                self.waiting_menu = Some(Waiting {
                    number,
                    asker,
                    menu,
                });
                vec![Step::FindButton { number, button }]
            }
        }
    }

    /// [`Step::FindButton`]'s answer: for the menu that waits for it, or for the open one in a window of another size.
    pub(super) fn button_found(&mut self, number: u64, place: Option<[f32; 4]>) -> Vec<Step> {
        let spot = self
            .window
            .zip(place)
            .map(|(window, place)| over(window, place));
        if let Some(waiting) = self
            .waiting_menu
            .take_if(|waiting| waiting.number == number)
        {
            let Waiting { asker, menu, .. } = waiting;
            return match spot {
                Some(spot) => self.show_menu(number, asker, menu, spot),
                None => tell(asker, Told::MenuFailed),
            };
        }
        if let (Some(What::Menu(menu)), Some(spot)) = (self.open_as(number), spot) {
            menu.spot = spot;
            return self.redraw_menu();
        }
        Vec::new()
    }

    fn show_menu(&mut self, number: u64, asker: Asker, menu: Menu, spot: Spot) -> Vec<Step> {
        let place = place_of(&menu);
        let has_rows = !menu.rows.is_empty();
        let menu = OpenMenu {
            menu,
            place,
            spot,
            card_actions: None,
        };
        let steps = self.show(number, asker, What::Menu(menu));
        if has_rows { steps } else { self.menu_failed() }
    }

    /// It can't be drawn (behavior-spec ST-6a). The page has the focus again when it hears of it.
    pub(super) fn menu_failed(&mut self) -> Vec<Step> {
        let Some(asker) = self.open.as_ref().map(|open| open.asker) else {
            return Vec::new();
        };
        let told = if self.is_card_menu_open() {
            Told::CardMenuLeft
        } else {
            Told::MenuFailed
        };
        let mut steps = self.close();
        steps.extend(self.say_it_did_not_open());
        steps.extend(tell(asker, told));
        steps
    }

    /// The same rows, as they are now. The focus stays.
    pub(super) fn update_menu(&mut self, asker: Asker, rows: Vec<MenuRow>) -> Vec<Step> {
        let Some(menu) = self.menu_of(asker) else {
            return Vec::new();
        };
        if menu.menu.rows.len() != rows.len() {
            return Vec::new();
        }
        menu.menu.rows = rows;
        self.redraw_menu()
    }

    pub(super) fn close_menu(&mut self, asker: Asker) -> Vec<Step> {
        self.waiting_menu.take_if(|waiting| waiting.is_of(asker));
        self.coming_card.take_if(|coming| coming.is_of(asker));
        if self.menu_of(asker).is_some() {
            self.close()
        } else {
            Vec::new()
        }
    }

    fn menu_of(&mut self, asker: Asker) -> Option<&mut OpenMenu> {
        let open = self.open.as_mut().filter(|open| open.asker == asker)?;
        match &mut open.what {
            What::Menu(menu) => Some(menu),
            _ => None,
        }
    }

    fn redraw_menu(&self) -> Vec<Step> {
        let Some(What::Menu(menu)) = self.open.as_ref().map(|open| &open.what) else {
            return Vec::new();
        };
        vec![Step::DrawMenu(Box::new(menu.content(self.accent)))]
    }

    /// The window has another size: the button may be somewhere else.
    pub(super) fn find_button_again(&self) -> Option<Step> {
        let open = self.open.as_ref()?;
        match &open.what {
            What::Menu(OpenMenu {
                place: Place::Over { button },
                ..
            }) => Some(Step::FindButton {
                number: open.number,
                button: *button,
            }),
            _ => None,
        }
    }

    /// Left, where it leads back. None: the key is the drawing's.
    pub(super) fn key_for_menu(&self, press: Press) -> Option<Vec<Step>> {
        let open = self.open.as_ref()?;
        let What::Menu(menu) = &open.what else {
            return None;
        };
        if !menu.takes_left() || Action::from_key(press.key) != Some(Action::Left) {
            return None;
        }
        Some(if press.is_down && !press.is_repeat {
            tell(open.asker, Told::MenuLeft)
        } else {
            Vec::new()
        })
    }

    pub(super) fn row_chosen(&mut self, row: usize) -> Vec<Step> {
        let Some(open) = &self.open else {
            return Vec::new();
        };
        let asker = open.asker;
        match &open.what {
            What::Menu(menu) if menu.can_choose(row) => match &menu.card_actions {
                Some(actions) => {
                    let action = actions.get(row).copied();
                    let mut steps = self.close();
                    steps.extend(
                        action
                            .map(|action| Told::CardChosen { action })
                            .into_iter()
                            .flat_map(|told| tell(asker, told)),
                    );
                    steps
                }
                None => tell(asker, Told::MenuChosen { row }),
            },
            _ => Vec::new(),
        }
    }
}

pub(super) fn tell(asker: Asker, told: Told) -> Vec<Step> {
    match asker {
        Asker::Page(app) => vec![Step::Tell { app, told }],
        Asker::Host => Vec::new(),
    }
}

/// The button's place comes in parts of the page's width.
fn over(window: Window, [_, top, _, height]: [f32; 4]) -> Spot {
    Spot::Button {
        bottom: (top + height) * window.width,
    }
}
