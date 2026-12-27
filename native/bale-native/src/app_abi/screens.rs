//! How the pages are drawn. A page says what changes ([`Page::Draw`]); a [`View`] is a drawn page of native/bale-ui that can
//! do it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bale_app::calendar_page::{self, CalendarPage};
use bale_app::card_grid::Draw;
use bale_app::grid_page::GridPage;
use bale_app::page::Page;
use bale_app::person_page::{self, PersonPage};
use bale_app::search_page::{self, SearchPage};
use ui::win::UiThread;
use ui::win::calendar::{self, CalendarView};
use ui::win::grid::{self, GridView};
use ui::{calendar_content, grid_content};
use windows::UI::Composition::ContainerVisual;
use windows::Win32::Foundation::E_NOTIMPL;
use windows_core::Result;

use super::super::{Host, Kind};

/// Gets what a drawn page tells, on the UI thread and never inside a call to it.
pub type Says<Told> = Arc<dyn Fn(Told) + Send + Sync>;

/// A container over the shell, and its size in pixels.
pub type OverShell = (ContainerVisual, (f32, f32));

/// A page with what it is drawn by.
pub trait Screen: Page<Drawn = <Self::View as View>::Told> {
    type View: View;

    /// The title the drawn page opens with.
    fn title(&self) -> String;

    fn draw(view: &mut Self::View, draw: Self::Draw) -> Result<()>;
}

/// A drawn page. There is one of them at a time.
pub trait View: 'static {
    type Told;
    const KIND: Kind;

    /// Makes it the drawn page.
    fn install(host: &Host, title: String, says: Says<Self::Told>) -> Result<()>;

    /// Works on it. It may be gone afterwards: one that panics is closed.
    fn with<T>(what: &str, work: impl FnOnce(&mut Self) -> Result<T>) -> Option<T>;

    fn picture(&mut self, key: &str, path: Option<PathBuf>, cached: bool) -> Result<()>;

    /// Where the focused card rests, when `told` is about a card.
    fn place(_told: &Self::Told) -> usize {
        0
    }

    /// Where it draws what lies over the shell; None takes the place back. Few pages have something there.
    fn set_over_shell(&mut self, _place: Option<OverShell>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}

impl View for GridView {
    type Told = grid_content::Event;
    const KIND: Kind = Kind::Grid;

    fn install(host: &Host, title: String, says: Says<Self::Told>) -> Result<()> {
        grid::install(Self::new(
            &host.compositor,
            &host.root,
            host.size,
            &fonts(host.assets),
            UiThread::current()?,
            title,
            says,
        )?);
        Ok(())
    }

    fn with<T>(what: &str, work: impl FnOnce(&mut Self) -> Result<T>) -> Option<T> {
        grid::with(what, work)
    }

    fn picture(&mut self, key: &str, path: Option<PathBuf>, cached: bool) -> Result<()> {
        self.picture(key, path, cached)
    }

    fn place(told: &Self::Told) -> usize {
        use grid_content::Event::{Activate, Focus};
        match told {
            Activate { .. } | Focus { .. } => {
                Self::with("line", |view| Ok(view.return_slot())).unwrap_or_default()
            }
            _ => 0,
        }
    }
}

impl View for CalendarView {
    type Told = calendar_content::Event;
    const KIND: Kind = Kind::Calendar;

    /// It has no title to draw.
    fn install(host: &Host, _title: String, says: Says<Self::Told>) -> Result<()> {
        calendar::install(Self::new(
            &host.compositor,
            &host.root,
            host.size,
            &fonts(host.assets),
            UiThread::current()?,
            says,
        )?);
        Ok(())
    }

    fn with<T>(what: &str, work: impl FnOnce(&mut Self) -> Result<T>) -> Option<T> {
        calendar::with(what, work)
    }

    /// It always fades in: a card is drawn before its art is known.
    fn picture(&mut self, key: &str, path: Option<PathBuf>, _cached: bool) -> Result<()> {
        self.picture(key, path)
    }

    fn set_over_shell(&mut self, place: Option<OverShell>) -> Result<()> {
        self.set_over_shell(place)
    }
}

fn fonts(assets: &Path) -> PathBuf {
    assets.join("Fonts")
}

impl Screen for GridPage {
    type View = GridView;

    fn title(&self) -> String {
        self.source().title().to_owned()
    }

    fn draw(view: &mut GridView, draw: Draw) -> Result<()> {
        draw_grid(view, draw)
    }
}

impl Screen for PersonPage {
    type View = GridView;

    fn title(&self) -> String {
        person_page::HEADING.to_owned()
    }

    fn draw(view: &mut GridView, draw: Draw) -> Result<()> {
        draw_grid(view, draw)
    }
}

impl Screen for SearchPage {
    type View = GridView;

    fn title(&self) -> String {
        search_page::TITLE.to_owned()
    }

    fn draw(view: &mut GridView, draw: Draw) -> Result<()> {
        draw_grid(view, draw)
    }
}

impl Screen for CalendarPage {
    type View = CalendarView;

    fn title(&self) -> String {
        String::new()
    }

    fn draw(view: &mut CalendarView, draw: calendar_page::Draw) -> Result<()> {
        use calendar_page::Draw;
        match draw {
            Draw::Header { content, slide } => view.set(content, slide),
            Draw::Day(day) => view.set_day(day),
            Draw::Picker(picker) => view.set_picker(picker.map(|picker| *picker)),
            Draw::Focus(at, card) => view.focus(at, card),
        }
    }
}

fn draw_grid(view: &mut GridView, draw: Draw) -> Result<()> {
    match draw {
        Draw::Header(header) => view.set_header(header),
        Draw::State(state) => view.set_state(state),
        Draw::Action(label) => view.set_action(label.map(str::to_owned)),
        Draw::More(more) => view.set_more(more),
        Draw::Items {
            drawn,
            append,
            focus,
        } => view.set_items(drawn.items, drawn.badges, drawn.sections, append, focus),
        Draw::Card { index, item } => view.set_card(index, item),
        Draw::Person(person) => view.set_person(person),
        Draw::People(people) => view.set_people(people),
        Draw::FocusItem(index) => view.focus_item(index),
        Draw::FocusControl(index) => view.focus_control(index),
        Draw::FocusPerson(index) => view.focus_person(index),
        Draw::FocusBody => view.focus_body(),
    }
}
