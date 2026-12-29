//! How the pages are drawn. A page says what changes ([`Page::Draw`]); a [`View`] is a drawn page of native/bale-ui that can
//! do it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bale_app::accounts_page::AccountsPage;
use bale_app::calendar_page::{self, CalendarPage};
use bale_app::card_grid::Draw;
use bale_app::change_account_page::ChangeAccountPage;
use bale_app::detail_cards;
use bale_app::grid_page::GridPage;
use bale_app::home_sections_page::{self, HomeSectionsPage};
use bale_app::landing_cards;
use bale_app::landing_page::LandingPage;
use bale_app::page::Page;
use bale_app::person_page::{self, PersonPage};
use bale_app::profile_editor_page::{self, ProfileEditorPage};
use bale_app::profile_picture_page::{self, ProfilePicturePage};
use bale_app::profiles_page::{self, ProfilesPage};
use bale_app::request_title_page::RequestTitlePage;
use bale_app::requests_page::RequestsPage;
use bale_app::search_page::{self, SearchPage};
use bale_app::settings_page::{self, SettingsPage};
use bale_app::sign_in_page::SignInPage;
use bale_app::title_page::TitlePage;
use ui::avatars_content;
use ui::detail_event::About;
use ui::home_sections::At;
use ui::input::Action;
use ui::win::UiThread;
use ui::win::avatars::{self, AvatarsView};
use ui::win::calendar::{self, CalendarView};
use ui::win::detail::{self, DetailView};
use ui::win::grid::{self, GridView};
use ui::win::home_sections::{self, HomeSectionsView};
use ui::win::landing::{self, LandingView};
use ui::win::profiles::{self, ProfilesView};
use ui::win::settings::{self, SettingsView};
use ui::win::signin::{self, SignInView};
use ui::{
    calendar_content, detail_content, grid_content, home_sections_content, landing_content,
    profiles_content, settings_content, signin_content,
};
use windows::UI::Composition::ContainerVisual;
use windows::Win32::Foundation::E_NOTIMPL;
use windows_core::Result;

use crate::drawn_page::{Host, Kind};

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

    /// The art of the card with focus as it rests, in the window's units: left, top, width and height. None: no card has
    /// focus.
    fn focused_art(&self) -> Option<[f32; 4]> {
        None
    }

    /// Where the page's text fields lie, in their order: left, top, width and height in epx. None: that one doesn't show.
    fn field_places(&self) -> Vec<Option<[f32; 4]>> {
        Vec::new()
    }

    /// The on-screen keyboard covers this much of the bottom, in epx; 0: it is down. For a page whose fields can lie there.
    fn set_keyboard(&mut self, _covered: f32) -> Result<()> {
        Ok(())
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

    fn focused_art(&self) -> Option<[f32; 4]> {
        self.focused_art()
    }

    fn picture(&mut self, key: &str, path: Option<PathBuf>, cached: bool) -> Result<()> {
        self.picture(key, path, cached)
    }

    fn field_places(&self) -> Vec<Option<[f32; 4]>> {
        vec![self.field_place()]
    }

    fn place(told: &Self::Told) -> usize {
        use grid_content::Event::{Activate, Focus, Request, RequestFocus};
        match told {
            Activate { .. } | Focus { .. } | Request { .. } | RequestFocus { .. } => {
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

    fn focused_art(&self) -> Option<[f32; 4]> {
        self.focused_art()
    }

    /// It always fades in: a card is drawn before its art is known.
    fn picture(&mut self, key: &str, path: Option<PathBuf>, _cached: bool) -> Result<()> {
        self.picture(key, path)
    }

    fn set_over_shell(&mut self, place: Option<OverShell>) -> Result<()> {
        self.set_over_shell(place)
    }
}

/// It shows no title.
impl View for LandingView {
    type Told = landing_content::Event;
    const KIND: Kind = Kind::Landing;

    fn install(host: &Host, _: String, says: Says<Self::Told>) -> Result<()> {
        landing::install(Self::new(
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
        landing::with(what, work)
    }

    fn focused_art(&self) -> Option<[f32; 4]> {
        self.focused_art()
    }

    fn picture(&mut self, key: &str, path: Option<PathBuf>, cached: bool) -> Result<()> {
        self.picture(key, path, cached)
    }

    fn place(told: &Self::Told) -> usize {
        use landing_content::Event::{Activate, Focus};
        match told {
            Activate { .. } | Focus { .. } => {
                Self::with("slot", |view| Ok(view.return_slot())).unwrap_or_default()
            }
            _ => 0,
        }
    }
}

/// It shows no title: the page has one of its own.
impl View for DetailView {
    type Told = detail_content::Event;
    const KIND: Kind = Kind::Detail;

    fn install(host: &Host, _: String, says: Says<Self::Told>) -> Result<()> {
        detail::install(Self::new(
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
        detail::with(what, work)
    }

    fn focused_art(&self) -> Option<[f32; 4]> {
        self.focused_art()
    }

    fn picture(&mut self, key: &str, path: Option<PathBuf>, cached: bool) -> Result<()> {
        self.picture(key, path, cached)
    }

    fn place(told: &Self::Told) -> usize {
        use detail_content::Event::{Card, Focus};
        match told {
            Card(subject) | Focus(subject) => match subject.about {
                About::Card { slot, .. } => slot,
                _ => 0,
            },
            _ => 0,
        }
    }
}

/// Its titles are part of what it shows.
impl View for ProfilesView {
    type Told = profiles_content::Event;
    const KIND: Kind = Kind::Profiles;

    fn install(host: &Host, _: String, says: Says<Self::Told>) -> Result<()> {
        profiles::install(Self::new(
            &host.compositor,
            &host.root,
            host.size,
            host.assets,
            UiThread::current()?,
            says,
        )?);
        Ok(())
    }

    fn with<T>(what: &str, work: impl FnOnce(&mut Self) -> Result<T>) -> Option<T> {
        profiles::with(what, work)
    }

    fn picture(&mut self, key: &str, path: Option<PathBuf>, _cached: bool) -> Result<()> {
        self.picture(key, path)
    }
}

/// Its titles are part of what it shows.
impl View for SignInView {
    type Told = signin_content::Event;
    const KIND: Kind = Kind::SignIn;

    fn install(host: &Host, _: String, says: Says<Self::Told>) -> Result<()> {
        let mut view = Self::new(
            &host.compositor,
            &host.root,
            host.size,
            &fonts(host.assets),
            UiThread::current()?,
            says,
        )?;
        view.set_over(&host.over);
        signin::install(view);
        Ok(())
    }

    fn with<T>(what: &str, work: impl FnOnce(&mut Self) -> Result<T>) -> Option<T> {
        signin::with(what, work)
    }

    fn picture(&mut self, key: &str, path: Option<PathBuf>, _cached: bool) -> Result<()> {
        self.picture(key, path)
    }

    fn field_places(&self) -> Vec<Option<[f32; 4]>> {
        self.field_places()
    }

    fn set_keyboard(&mut self, covered: f32) -> Result<()> {
        self.set_keyboard(covered)
    }
}

/// Its title is part of what it shows.
impl View for AvatarsView {
    type Told = avatars_content::Event;
    const KIND: Kind = Kind::Pictures;

    fn install(host: &Host, _: String, says: Says<Self::Told>) -> Result<()> {
        avatars::install(Self::new(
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
        avatars::with(what, work)
    }

    fn picture(&mut self, key: &str, path: Option<PathBuf>, _cached: bool) -> Result<()> {
        self.picture(key, path)
    }
}

fn fonts(assets: &Path) -> PathBuf {
    assets.join("Fonts")
}

/// It has no pictures; the title it draws is part of what it shows.
impl View for SettingsView {
    type Told = settings_content::Event;
    const KIND: Kind = Kind::Settings;

    fn install(host: &Host, _: String, says: Says<Self::Told>) -> Result<()> {
        settings::install(Self::new(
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
        settings::with(what, work)
    }

    fn picture(&mut self, _: &str, _: Option<PathBuf>, _: bool) -> Result<()> {
        Ok(())
    }
}

/// The title it draws is part of what it shows.
impl View for HomeSectionsView {
    type Told = home_sections_content::Event;
    const KIND: Kind = Kind::HomeSections;

    fn install(host: &Host, _: String, says: Says<Self::Told>) -> Result<()> {
        home_sections::install(Self::new(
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
        home_sections::with(what, work)
    }

    fn picture(&mut self, key: &str, path: Option<PathBuf>, _: bool) -> Result<()> {
        self.picture(key, path)
    }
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
            Draw::TimeCards => {
                view.time_cards();
                Ok(())
            }
            Draw::PressCard => view.input(Action::Select).map(drop),
        }
    }
}

impl Screen for LandingPage {
    type View = LandingView;

    fn title(&self) -> String {
        String::new()
    }

    fn draw(view: &mut LandingView, draw: landing_cards::Draw) -> Result<()> {
        draw_landing(view, draw)
    }
}

impl Screen for RequestsPage {
    type View = LandingView;

    fn title(&self) -> String {
        String::new()
    }

    fn draw(view: &mut LandingView, draw: landing_cards::Draw) -> Result<()> {
        draw_landing(view, draw)
    }
}

impl Screen for TitlePage {
    type View = DetailView;

    fn title(&self) -> String {
        String::new()
    }

    fn draw(view: &mut DetailView, draw: detail_cards::Draw) -> Result<()> {
        draw_detail(view, draw)
    }
}

impl Screen for RequestTitlePage {
    type View = DetailView;

    fn title(&self) -> String {
        String::new()
    }

    fn draw(view: &mut DetailView, draw: detail_cards::Draw) -> Result<()> {
        draw_detail(view, draw)
    }
}

impl Screen for SettingsPage {
    type View = SettingsView;

    fn title(&self) -> String {
        String::new()
    }

    fn draw(view: &mut SettingsView, draw: settings_page::Draw) -> Result<()> {
        draw_settings(view, draw)
    }
}

impl Screen for AccountsPage {
    type View = SettingsView;

    fn title(&self) -> String {
        String::new()
    }

    fn draw(view: &mut SettingsView, draw: settings_page::Draw) -> Result<()> {
        draw_settings(view, draw)
    }
}

impl Screen for ChangeAccountPage {
    type View = SettingsView;

    fn title(&self) -> String {
        String::new()
    }

    fn draw(view: &mut SettingsView, draw: settings_page::Draw) -> Result<()> {
        draw_settings(view, draw)
    }
}

impl Screen for HomeSectionsPage {
    type View = HomeSectionsView;

    fn title(&self) -> String {
        String::new()
    }

    fn draw(view: &mut HomeSectionsView, draw: home_sections_page::Draw) -> Result<()> {
        use home_sections_page::Draw;
        match draw {
            Draw::Content(content) => view.set(content),
            Draw::Focus(At::Pill(pill)) => view.focus(false, pill),
            Draw::Focus(At::Row(row)) => view.focus(true, row),
        }
    }
}

impl Screen for ProfilesPage {
    type View = ProfilesView;

    fn title(&self) -> String {
        String::new()
    }

    fn draw(view: &mut ProfilesView, draw: profiles_page::Draw) -> Result<()> {
        use profiles_page::Draw;
        use ui::profiles::At;
        match draw {
            Draw::Content(content) => view.set(content),
            Draw::Focus(tile) => view.focus(At::Tile(tile)),
            Draw::FocusButton { button, tile } => {
                view.focus_button(button, tile.unwrap_or(usize::MAX))
            }
        }
    }
}

impl Screen for ProfileEditorPage {
    type View = SignInView;

    fn title(&self) -> String {
        String::new()
    }

    fn draw(view: &mut SignInView, draw: profile_editor_page::Draw) -> Result<()> {
        draw_form(view, draw)
    }
}

impl Screen for SignInPage {
    type View = SignInView;

    fn title(&self) -> String {
        String::new()
    }

    fn draw(view: &mut SignInView, draw: profile_editor_page::Draw) -> Result<()> {
        draw_form(view, draw)
    }
}

/// Sign-in, and the page to fill in a profile, which is drawn like it.
fn draw_form(view: &mut SignInView, draw: profile_editor_page::Draw) -> Result<()> {
    use profile_editor_page::Draw;
    match draw {
        Draw::Content(content) => view.set(*content),
        Draw::Focus { item, index } => view.focus(item, index),
        Draw::OpenChoice(choices) => view.open_choice_over(choices),
        Draw::Check(checks) => view.update_choice(Some(checks)),
        Draw::CloseChoice => view.close_choice(),
    }
}

impl Screen for ProfilePicturePage {
    type View = AvatarsView;

    fn title(&self) -> String {
        String::new()
    }

    fn draw(view: &mut AvatarsView, draw: profile_picture_page::Draw) -> Result<()> {
        use profile_picture_page::Draw;
        match draw {
            Draw::Content(content) => view.set(*content),
            Draw::Focus { at, picture } => view.focus(at, Some(picture)),
        }
    }
}

/// Settings, and the pages that are drawn like it.
fn draw_settings(view: &mut SettingsView, draw: settings_page::Draw) -> Result<()> {
    use settings_page::Draw;
    match draw {
        Draw::Content(content) => view.set(content),
        Draw::Focus { category, row } => view.focus(category, row),
        Draw::Choices(choices) => view.open_choice(choices),
        Draw::Accent(chooser) => view.open_accent(chooser),
    }
}

fn draw_detail(view: &mut DetailView, draw: detail_cards::Draw) -> Result<()> {
    use detail_cards::Draw;
    match draw {
        Draw::Page { page, focus } => view.set_page(*page, focus),
        Draw::Top {
            hero,
            actions,
            focus,
        } => view.set_top(*hero, actions, focus),
        Draw::State(state) => view.set_state(state),
        Draw::TimeCards => {
            view.time_cards();
            Ok(())
        }
        Draw::PressCard => view.input(Action::Select, false).map(drop),
    }
}

fn draw_landing(view: &mut LandingView, draw: landing_cards::Draw) -> Result<()> {
    use landing_cards::Draw;
    match draw {
        Draw::Rows {
            rows,
            badges,
            focus,
        } => view.set_rows(rows, badges, focus),
        Draw::State(state) => view.set_state(state),
        Draw::Hero(hero) => view.set_hero(
            &hero.id,
            Some(hero.metadata),
            hero.ratings,
            Some((hero.details, hero.credit)),
            hero.logo,
        ),
        Draw::FocusCard { row, column } => view.focus_card(row, column),
        Draw::TimeCards => {
            view.time_cards();
            Ok(())
        }
        Draw::PressCard => view.input(Action::Select).map(drop),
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
        Draw::Requests(titles) => view.set_requests(titles),
        Draw::FocusItem(index) => view.focus_item(index),
        Draw::FocusControl(index) => view.focus_control(index),
        Draw::FocusPerson(index) => view.focus_person(index),
        Draw::FocusRequest { index, slot } => view.focus_request(index, slot),
        Draw::FocusBody => view.focus_body(),
        Draw::TimeCards => {
            view.time_cards();
            Ok(())
        }
        Draw::PressCard => view.input(Action::Select).map(drop),
    }
}
