//! The Home page: a top bar, the hero of the focused card and a stack of rails. It draws what `focus::Page` says and
//! keeps visuals and surfaces only for the rows and cards near focus ([`Page::realised_rows`], [`Rail::realised`]).
//!
//! There is one view, owned by the UI thread ([`install`], [`with`]), because the callbacks the system takes (timers,
//! animation ends, dispatched work) must be `Send` and so cannot hold it.
//!
//! [`Rail::realised`]: crate::rail::Rail::realised

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use windows::Foundation::{Rect, TypedEventHandler};
use windows::System::{DispatcherQueue, DispatcherQueueTimer};
use windows::UI::Composition::{
    CompositionScopedBatch, Compositor, ContainerVisual, ShapeVisual, SpriteVisual, Visual,
};
use windows_core::{Interface, Result};
use windows_future::AsyncActionCompletedHandler;
use windows_numerics::Vector2;

use super::entry;
use super::gfx::{Drawn, EdgeFade, Graphics, point};
use super::motion::Motion;
use super::narrator;
use super::pictures::Loader;
use super::search::SearchView;
use super::system::{GpuMemory, Memory, UiThread, ms_since_process_start};
use super::text::{Font, Text};
use crate::access::{BAR, Frame, Place, RESULTS, ROOT, Role, Tree, result_id, row_id};
use crate::focus::{Outcome, Page, Zone};
use crate::icon::Icon;
use crate::input::Action;
use crate::layout::{Layout, Slots, TextSize, XBOX, color, scale_for, timing};
use crate::log;

/// The UI thread's share of a turn given to uploading pictures before input gets another look.
const UPLOAD_BUDGET: Duration = Duration::from_millis(4);
/// The hero title's size on landings (Inter Tight Black, two lines in the logo slot).
const TITLE: TextSize = TextSize {
    size: 28.0,
    line: 32.0,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Poster,
    Wide,
}

#[derive(Clone, Debug)]
pub struct Card {
    pub title: String,
    pub metadata: String,
    pub synopsis: String,
    pub cast: String,
    pub picture: PathBuf,
    pub backdrop: PathBuf,
    /// Watched share, 0 to 1.
    pub progress: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub title: String,
    pub shape: Shape,
    pub cards: Vec<Card>,
}

#[derive(Clone, Debug)]
pub struct Tab {
    pub icon: Icon,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct Content {
    pub rows: Vec<Row>,
    /// The top bar's tabs.
    pub tabs: Vec<Tab>,
    pub selected_tab: usize,
    /// The titles the Search page filters; with none, the host has no text entry and the Search tab does nothing.
    pub search: Option<Vec<String>>,
}

/// Milestones in milliseconds since the process started.
#[derive(Clone, Copy, Debug, Default)]
pub struct Startup {
    /// The page's visuals, texts included, were made.
    pub page_built: Option<f64>,
    /// The compositor had taken the page.
    pub first_commit: Option<f64>,
    /// The last picture on screen was uploaded.
    pub pictures_uploaded: Option<f64>,
    /// The compositor had taken the pictures too.
    pub all_pictures: Option<f64>,
}

/// Where focus and the scroll targets are.
#[derive(Clone, Debug)]
pub struct Where {
    pub zone: Zone,
    pub row: usize,
    pub column: usize,
    pub tab: usize,
    pub title: String,
    /// The focused row's and the page's scroll targets, in epx.
    pub rail_offset: f32,
    pub page_offset: f32,
    /// Pictures asked for and not shown yet.
    pub pending: usize,
    pub realised_rows: Vec<usize>,
    pub realised_cards: usize,
    /// The Search page's fields, while it is open.
    pub fields: Option<entry::Fields>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Card(usize, usize),
    Backdrop(usize, usize),
}

/// Content that crossfades: the newest layer on top, older ones until the fade has ended.
struct Fading {
    parent: ContainerVisual,
    layers: Vec<(u64, ContainerVisual, Vec<Drawn>)>,
    batch: Option<CompositionScopedBatch>,
}

struct CardView {
    visual: ContainerVisual,
    art: ContainerVisual,
    picture: Option<Drawn>,
    caption: Drawn,
    request: Option<u64>,
}

struct RowView {
    visual: ContainerVisual,
    strip: ContainerVisual,
    /// Two rings taking turns: the new one fades in while the old one fades out.
    rings: [ShapeVisual; 2],
    ring: usize,
    focused: Option<usize>,
    cards: BTreeMap<usize, CardView>,
    _heading: Drawn,
}

struct TabView {
    pill: SpriteVisual,
    icon: Drawn,
    mark: SpriteVisual,
    cursor: ShapeVisual,
}

struct Bar {
    tabs: Vec<TabView>,
    _wordmark: Drawn,
    _profile: Drawn,
}

/// The visuals of a page, dropped and rebuilt as one (a resize, a lost device).
struct Scene {
    layout: Layout,
    scale: f32,
    stage: ContainerVisual,
    search: Option<SearchView>,
    backdrop: Fading,
    hero: Fading,
    rows_scroll: ContainerVisual,
    _edges: Vec<EdgeFade>,
    rows: BTreeMap<usize, RowView>,
    bar: Bar,
    /// The hero's text is for this card.
    shown: Option<(usize, usize)>,
    /// The backdrop on its way, and the one it is for.
    backdrop_request: Option<u64>,
    backdrop_for: Option<(usize, usize)>,
}

pub struct HomeView {
    gfx: Graphics,
    motion: Motion,
    loader: Loader,
    ui: UiThread,
    content: Content,
    page: Page,
    /// The host's focus is on the page: the cursor and ring show.
    active: bool,
    /// The Search page is open over Home.
    searching: bool,
    root: ContainerVisual,
    window: (f32, f32),
    scene: Option<Scene>,
    requests: HashMap<u64, Target>,
    dwell: DispatcherQueueTimer,
    /// The newest move's animations. When they end, the rows and cards that scrolled away are dropped.
    move_batch: Option<CompositionScopedBatch>,
    generation: u64,
    startup: Startup,
    pictures_settled: bool,
    /// While commits are timed: when the last one was taken, and the times between them.
    commits: Option<(Option<Instant>, Vec<f32>)>,
    rebuilding: bool,
}

thread_local! {
    static VIEW: RefCell<Option<HomeView>> = const { RefCell::new(None) };
}

/// Makes `view` the page of this thread.
pub fn install(view: HomeView) {
    VIEW.set(Some(view));
}

/// Ends the page of this thread, and takes its visuals out of the host's.
pub fn uninstall() {
    // Dropped outside the borrow: the page's last calls may come back here.
    let view = VIEW.with(|slot| slot.try_borrow_mut().ok().and_then(|mut slot| slot.take()));
    if catch_unwind(AssertUnwindSafe(|| drop(view))).is_err() {
        log::write("closing the page panicked");
    }
}

/// Whether this thread has a page.
pub fn installed() -> bool {
    VIEW.with(|slot| slot.try_borrow().is_ok_and(|slot| slot.is_some()))
}

/// Runs `work` on the page of this thread. A failure is logged, and rebuilds the page when the device is lost. A panic
/// ends the page alone, where the build unwinds: the host of the DLL must survive it.
pub fn with<R>(what: &str, work: impl FnOnce(&mut HomeView) -> Result<R>) -> Option<R> {
    catch_unwind(AssertUnwindSafe(|| run(what, work))).unwrap_or_else(|_| {
        log::write(&format!("{what} panicked: closing the page"));
        uninstall();
        None
    })
}

fn run<R>(what: &str, work: impl FnOnce(&mut HomeView) -> Result<R>) -> Option<R> {
    VIEW.with(|slot| {
        let Ok(mut slot) = slot.try_borrow_mut() else {
            log::write(&format!("{what}: the page is busy"));
            return None;
        };
        let view = slot.as_mut()?;
        match work(view) {
            Ok(value) => Some(value),
            Err(error) => {
                log::write(&format!("{what} failed: {error}"));
                view.recover();
                None
            }
        }
    })
}

impl Drop for HomeView {
    fn drop(&mut self) {
        if let Err(error) = self.clear() {
            log::write(&format!("closing the page: {error}"));
        }
    }
}

impl HomeView {
    /// `window`: its size in physical pixels. `fonts`: the folder of the packaged fonts.
    pub fn new(
        compositor: &Compositor,
        root: &ContainerVisual,
        window: (f32, f32),
        fonts: &std::path::Path,
        ui: UiThread,
        content: Content,
    ) -> Result<Self> {
        let dwell = DispatcherQueue::GetForCurrentThread()?.CreateTimer()?;
        dwell.SetInterval(Duration::from_millis(timing::HERO_DWELL).into())?;
        dwell.SetIsRepeating(false)?;
        dwell.Tick(&TypedEventHandler::new(|_, _| {
            with("hero", HomeView::show_hero);
            Ok(())
        }))?;
        let notify = ui.clone();
        let loader = Loader::new(move || {
            notify.post_idle(|| {
                with("pictures", HomeView::show_pictures);
            });
        })
        .map_err(|error| {
            windows_core::Error::new(windows::Win32::Foundation::E_FAIL, error.to_string())
        })?;
        let page = Page::new(&[], 0, 0);
        let mut view = Self {
            gfx: Graphics::new(compositor, fonts)?,
            motion: Motion::new(compositor)?,
            loader,
            ui,
            content,
            page,
            active: true,
            searching: false,
            root: root.clone(),
            window,
            scene: None,
            requests: HashMap::new(),
            dwell,
            move_batch: None,
            generation: 0,
            startup: Startup::default(),
            pictures_settled: false,
            commits: None,
            rebuilding: false,
        };
        let layout = Layout::new(XBOX);
        let rows: Vec<_> = view
            .content
            .rows
            .iter()
            .map(|row| {
                let slots = slots(&layout, row.shape);
                let height = layout.row_height(slots) + layout.gap_m;
                (slots.count, row.cards.len(), height)
            })
            .collect();
        view.page = Page::new(&rows, view.content.tabs.len(), view.content.selected_tab);
        view.build()?;
        view.startup.page_built = Some(ms_since_process_start());
        view.on_commit(|startup| &mut startup.first_commit)?;
        Ok(view)
    }

    /// Handles a key. False when nothing changed (an edge).
    pub fn input(&mut self, action: Action) -> Result<bool> {
        let changed = self.act(action)?;
        if changed {
            self.publish();
        }
        Ok(changed)
    }

    fn act(&mut self, action: Action) -> Result<bool> {
        if self.searching {
            return self.search_input(action);
        }
        match self.page.apply(action) {
            Outcome::Selected if self.on_search_tab() => {
                self.searching = true;
                entry::open(&self.ui);
                entry::focus(Some(entry::SEARCH));
                self.show_search()?;
                Ok(true)
            }
            Outcome::Nothing => Ok(false),
            Outcome::Selected => self.pulse().map(|()| true),
            Outcome::Moved => self.after_move().map(|()| true),
        }
    }

    fn on_search_tab(&self) -> bool {
        self.content.search.is_some()
            && self.page.zone() == Zone::Bar
            && self.content.tabs[self.page.tab()].icon == Icon::Search
    }

    /// A key on the Search page that is not for its active field.
    fn search_input(&mut self, action: Action) -> Result<bool> {
        let active = entry::fields().active.unwrap_or(entry::SEARCH);
        match action {
            Action::Back => {
                entry::focus(None);
                self.searching = false;
                if let Some(scene) = &mut self.scene {
                    if let Some(search) = scene.search.take() {
                        self.root.Children()?.Remove(&search.root)?;
                    }
                    scene.stage.SetIsVisible(true)?;
                }
                self.show_bar()?;
                Ok(true)
            }
            Action::Up if active > 0 => self.focus_field(active - 1).map(|()| true),
            Action::Down if active + 1 < entry::FIELDS => {
                self.focus_field(active + 1).map(|()| true)
            }
            _ => Ok(false),
        }
    }

    fn focus_field(&mut self, field: usize) -> Result<()> {
        entry::focus(Some(field));
        self.show_fields()
    }

    /// Puts the Search page up in Home's place, under the bar.
    fn show_search(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let search = SearchView::new(&self.gfx, &scene.layout, scene.scale)?;
        self.root
            .Children()?
            .InsertAbove(&search.root, &scene.stage)?;
        scene.search = Some(search);
        scene.stage.SetIsVisible(false)?;
        self.show_bar()?;
        self.show_fields()
    }

    /// Draws the Search page's fields as they are now.
    pub fn show_fields(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let Some(search) = &mut scene.search else {
            return Ok(());
        };
        search.show(
            &self.gfx,
            &self.motion,
            &scene.layout,
            scene.scale,
            &entry::fields(),
            self.content.search.as_deref().unwrap_or_default(),
        )?;
        entry::layout_changed();
        self.publish();
        Ok(())
    }

    /// Puts focus where a screen reader wants it, and presses what is there if asked.
    pub fn go_to(&mut self, place: Place, press: bool) -> Result<()> {
        let moved = match place {
            Place::Field(field) if self.searching && field < entry::FIELDS => {
                return self.focus_field(field);
            }
            Place::Card(row, column) if !self.searching => self.page.focus_card(row, column),
            Place::Tab(tab) if !self.searching => self.page.focus_tab(tab),
            _ => false,
        };
        if !moved {
            return Ok(());
        }
        self.after_move()?;
        self.publish();
        if press {
            self.input(Action::Select)?;
        }
        Ok(())
    }

    /// Replaces a field's text, as a screen reader does.
    pub fn set_field(&mut self, field: usize, text: &str) -> Result<()> {
        if !self.searching || field >= entry::FIELDS {
            return Ok(());
        }
        entry::focus(Some(field));
        entry::set_text(text);
        self.show_fields()
    }

    /// Gives Narrator the page as it is, once Narrator has asked for it.
    pub fn publish(&self) {
        if narrator::wanted()
            && let Some(scene) = &self.scene
        {
            narrator::publish(self.access(scene));
        }
    }

    fn access(&self, scene: &Scene) -> Tree {
        let (layout, page) = (&scene.layout, &self.page);
        let px = |epx: f32| (epx * scene.scale).round();
        let frame = |left, top, width, height| Frame {
            left: px(left),
            top: px(top),
            width: px(width),
            height: px(height),
        };
        let boxed = |r: Rect| Frame {
            left: r.X,
            top: r.Y,
            width: r.Width,
            height: r.Height,
        };
        let full = layout.content_right - layout.content_left;
        let mut tree = Tree::default();
        let name = if self.searching { "Search" } else { "Home" };
        let window = Frame {
            left: 0.0,
            top: 0.0,
            width: self.window.0,
            height: self.window.1,
        };
        tree.add(0, ROOT, Role::Page, name, window);

        let bar = frame(layout.content_left, layout.bar_top, full, layout.bar_height);
        tree.add(ROOT, BAR, Role::Bar, "Navigation", bar);
        let pitch = layout.bar_height + layout.gap_s;
        for (index, tab) in self.content.tabs.iter().enumerate() {
            let left = bar_left(layout, self.content.tabs.len()) + index as f32 * pitch;
            let place = frame(left, layout.bar_top, layout.bar_height, layout.bar_height);
            tree.add(BAR, Place::Tab(index).id(), Role::Button, &tab.name, place);
        }

        if self.searching {
            let fields = entry::fields();
            if let Some(search) = &scene.search {
                for (field, name) in [(entry::SEARCH, "Search"), (entry::PASSWORD, "Password")] {
                    let place = boxed(search.field_box(field, layout, scene.scale));
                    let id = Place::Field(field).id();
                    tree.add(ROOT, id, Role::Edit, name, place);
                    if let Some(node) = tree.nodes.last_mut() {
                        node.password = field == entry::PASSWORD;
                        if !node.password {
                            node.value.clone_from(&fields.text);
                        }
                    }
                }
                let results: Vec<_> = search.results().collect();
                let around = results
                    .first()
                    .map_or(Frame::default(), |(_, first)| Frame {
                        height: first.Height * results.len() as f32,
                        ..boxed(*first)
                    });
                tree.add(ROOT, RESULTS, Role::List, "Results", around);
                for (index, (title, place)) in results.into_iter().enumerate() {
                    tree.add(RESULTS, result_id(index), Role::Item, title, boxed(place));
                }
            }
            tree.focus = Place::Field(fields.active.unwrap_or(entry::SEARCH)).id();
            return tree;
        }

        for (&row, view) in &scene.rows {
            let data = &self.content.rows[row];
            let slots = slots(layout, data.shape);
            let top = layout.first_row_line + page.top(row) - page.offset();
            let height = layout.row_height(slots);
            let place = frame(layout.content_left, top, full, height);
            tree.add(ROOT, row_id(row), Role::List, &data.title, place);
            let scrolled = rail_offset(layout, page, row, data.shape);
            for &column in view.cards.keys() {
                let left = slots.left + column as f32 * slots.pitch - scrolled;
                let place = frame(left, top + layout.heading_to_art, slots.width, slots.height);
                let name = format!(
                    "{}, {} of {}",
                    data.cards[column].title,
                    column + 1,
                    data.cards.len()
                );
                tree.add(
                    row_id(row),
                    Place::Card(row, column).id(),
                    Role::Item,
                    &name,
                    place,
                );
            }
        }
        tree.focus = match page.card() {
            Some((row, column)) => Place::Card(row, column).id(),
            None => Place::Tab(page.tab()).id(),
        };
        tree
    }

    fn show_bar(&self) -> Result<()> {
        let Some(scene) = &self.scene else {
            return Ok(());
        };
        let page = &self.page;
        if self.searching {
            return scene.bar.show(&self.motion, None, page.tab());
        }
        let focused = (self.active && page.zone() == Zone::Bar).then(|| page.tab());
        scene.bar.show(&self.motion, focused, page.selected_tab())
    }

    /// Shows or hides the cursor and ring, as the host's focus comes to the page or leaves it.
    pub fn set_active(&mut self, active: bool) -> Result<()> {
        if active == self.active {
            return Ok(());
        }
        self.active = active;
        self.move_to_targets(true)
    }

    pub fn resize(&mut self, window: (f32, f32)) -> Result<()> {
        if window == self.window {
            return Ok(());
        }
        self.window = window;
        self.build()
    }

    /// Draws everything again on a new device.
    pub fn rebuild(&mut self) -> Result<()> {
        self.rebuilding = false;
        // Dropped first: its surfaces belong to the old device.
        self.clear()?;
        self.gfx.recreate_device()?;
        self.build()
    }

    /// After a suspension the device may be gone.
    pub fn check_device(&mut self) {
        self.recover();
    }

    pub fn trim(&self) {
        self.gfx.trim();
    }

    pub fn startup(&self) -> Startup {
        self.startup
    }

    pub fn memory(&self) -> Memory {
        self.gfx.memory()
    }

    pub fn gpu_memory(&self) -> Result<GpuMemory> {
        self.gfx.gpu_memory()
    }

    pub fn place(&self) -> Where {
        let (row, column) = self.page.hero();
        let layout = Layout::new(XBOX);
        let content = &self.content.rows[row];
        let scene = self.scene.as_ref();
        Where {
            zone: self.page.zone(),
            row,
            column,
            tab: self.page.tab(),
            title: content.cards[column].title.clone(),
            rail_offset: rail_offset(&layout, &self.page, row, content.shape),
            page_offset: self.page.offset(),
            pending: self.requests.len(),
            realised_rows: scene.map_or(Vec::new(), |s| s.rows.keys().copied().collect()),
            fields: self.searching.then(entry::fields),
            realised_cards: scene.map_or(0, |s| s.rows.values().map(|r| r.cards.len()).sum()),
        }
    }

    /// Asks for commits back to back until [`Self::commit_times`] takes the times between them.
    pub fn start_commit_times(&mut self) -> Result<()> {
        self.commits = Some((None, Vec::new()));
        self.next_commit()
    }

    /// The milliseconds between the commits since [`Self::start_commit_times`].
    pub fn commit_times(&mut self) -> Vec<f32> {
        self.commits.take().map_or(Vec::new(), |(_, times)| times)
    }

    fn next_commit(&self) -> Result<()> {
        let commit = self.gfx.compositor.RequestCommitAsync()?;
        let ui = self.ui.clone();
        commit.SetCompleted(&AsyncActionCompletedHandler::new(move |_, _| {
            let now = Instant::now();
            ui.post(move || {
                with("commit", |view| {
                    let Some((last, times)) = &mut view.commits else {
                        return Ok(());
                    };
                    if let Some(last) = last.replace(now) {
                        times.push(now.saturating_duration_since(last).as_secs_f32() * 1000.0);
                    }
                    view.next_commit()
                });
            });
            Ok(())
        }))
    }

    fn recover(&mut self) {
        if !self.rebuilding && self.gfx.is_lost() {
            log::write("graphics device lost: rebuilding the page");
            self.rebuilding = true;
            self.ui.post_idle(|| {
                with("rebuild", HomeView::rebuild);
            });
        }
    }

    /// Notes, in `field`, when the changes made so far reach the screen's compositor.
    fn on_commit(&self, field: fn(&mut Startup) -> &mut Option<f64>) -> Result<()> {
        let commit = self.gfx.compositor.RequestCommitAsync()?;
        let ui = self.ui.clone();
        commit.SetCompleted(&AsyncActionCompletedHandler::new(move |_, _| {
            let now = ms_since_process_start();
            ui.post(move || {
                with("startup", |view| {
                    field(&mut view.startup).get_or_insert(now);
                    log::write(&format!("startup: {:?}", view.startup));
                    // The pictures that waited for the first commit.
                    view.show_pictures()
                });
            });
            Ok(())
        }))
    }

    fn clear(&mut self) -> Result<()> {
        for id in std::mem::take(&mut self.requests).into_keys() {
            self.loader.cancel(id);
        }
        self.dwell.Stop()?;
        self.move_batch = None;
        self.generation += 1;
        self.root.Children()?.RemoveAll()?;
        self.scene = None;
        Ok(())
    }

    fn build(&mut self) -> Result<()> {
        self.clear()?;
        let layout = Layout::new(XBOX);
        let scale = scale_for(self.window, &XBOX);
        let px = |epx: f32| (epx * scale).round();
        let compositor = self.gfx.compositor.clone();
        let (width, height) = self.window;
        let root = self.root.Children()?;
        root.InsertAtTop(&self.gfx.fill(color::PAGE, width, height)?)?;
        // Everything of Home but the bar, hidden while the Search page is open.
        let stage = compositor.CreateContainerVisual()?;
        root.InsertAtTop(&stage)?;
        let children = stage.Children()?;

        // B.1 item 3: the backdrop, then its horizontal and vertical scrims.
        let b = layout.backdrop;
        let backdrop = Fading::new(&compositor)?;
        backdrop.parent.SetOffset(point(px(b.left), 0.0))?;
        children.InsertAtTop(&backdrop.parent)?;
        let page_at = |alpha| color::with_alpha(color::PAGE, alpha);
        let across = |x: f32| (x - b.left) / b.width;
        let scrim = self.gfx.gradient(
            &[
                (0.0, page_at(1.0)),
                (across(b.middle_x), page_at(color::SCRIM_MIDDLE)),
                (across(b.clear_x), page_at(0.0)),
            ],
            false,
            px(b.width),
            px(b.height),
        )?;
        scrim.SetOffset(point(px(b.left), 0.0))?;
        children.InsertAtTop(&scrim)?;
        let fall = b.height - b.clear_y;
        let scrim = self.gfx.gradient(
            &[
                (0.0, page_at(0.0)),
                ((b.row_y - b.clear_y) / fall, page_at(color::SCRIM_ROW)),
                (1.0, page_at(1.0)),
            ],
            true,
            px(b.width),
            px(fall),
        )?;
        scrim.SetOffset(point(px(b.left), px(b.clear_y)))?;
        children.InsertAtTop(&scrim)?;

        let hero = Fading::new(&compositor)?;
        children.InsertAtTop(&hero.parent)?;

        // The rows scroll under a clip on the first-row line. Between the safe edges they are drawn directly; in the
        // two margins a picture of the same visuals is drawn through a mask (§2.3 rule 4), so what is behind the
        // rows shows through as they fade. Only the margins need an offscreen surface that way.
        let line = px(layout.first_row_line);
        let (left, right) = (px(layout.safe_left), px(layout.safe_right));
        let rows_clip = compositor.CreateContainerVisual()?;
        rows_clip.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        rows_clip.SetClip(&compositor.CreateInsetClipWithInsets(
            left,
            line,
            width - right,
            0.0,
        )?)?;
        // The picture's source: no transform or clip of its own.
        let rows_host = compositor.CreateContainerVisual()?;
        let rows_scroll = compositor.CreateContainerVisual()?;
        rows_host.Children()?.InsertAtTop(&rows_scroll)?;
        rows_clip.Children()?.InsertAtTop(&rows_host)?;
        children.InsertAtTop(&rows_clip)?;
        let mut edges = Vec::new();
        for (from, to, rises) in [(0.0, left, true), (right, width, false)] {
            let size = Vector2 {
                X: to - from,
                Y: height - line,
            };
            let edge = self
                .gfx
                .edge_fade(&rows_host.cast()?, point(from, line), size, rises)?;
            children.InsertAtTop(&edge.visual)?;
            edges.push(edge);
        }

        let bar = self.build_bar(&layout, scale)?;
        self.scene = Some(Scene {
            layout,
            scale,
            stage,
            search: None,
            backdrop,
            hero,
            rows_scroll,
            _edges: edges,
            rows: BTreeMap::new(),
            bar,
            shown: None,
            backdrop_request: None,
            backdrop_for: None,
        });
        self.realise()?;
        self.trim_rows()?;
        self.move_to_targets(false)?;
        self.show_hero()?;
        if self.searching {
            self.show_search()?;
        }
        self.publish();
        Ok(())
    }

    fn build_bar(&self, layout: &Layout, scale: f32) -> Result<Bar> {
        let px = |epx: f32| (epx * scale).round();
        let children = self.root.Children()?;
        let gfx = &self.gfx;
        let (top, side) = (px(layout.bar_top), px(layout.bar_height));
        let circle = gfx.rounded_clip(side, side, side / 2.0)?;

        let wordmark = gfx.text(&Text {
            text: "BALE",
            font: Font::Bold,
            size: layout.body.size * scale,
            line: px(layout.bar_height),
            color: color::PRIMARY,
            max_width: px(layout.content_right),
            max_lines: 1,
            spacing: 4.0 * scale,
        })?;
        let icon_size = px(layout.top_bar_icon);
        let icon_inset = ((side - icon_size) / 2.0).round();
        wordmark.place(px(layout.content_left), top)?;
        children.InsertAtTop(&wordmark.visual)?;

        let mut left = bar_left(layout, self.content.tabs.len());
        let mut tabs = Vec::new();
        for tab in &self.content.tabs {
            let x = px(left);
            let pill = gfx.fill(color::BAR_PILL, side, side)?;
            pill.SetClip(&circle)?;
            pill.SetOffset(point(x, top))?;
            children.InsertAtTop(&pill)?;
            let icon = gfx.icon(tab.icon, icon_size, color::PRIMARY)?;
            icon.place(x + icon_inset, top + icon_inset)?;
            children.InsertAtTop(&icon.visual)?;
            // The current page's accent bar: as wide as the icon's ink, between it and the pill's bottom.
            let (width, height) = (
                px(layout.top_bar_icon * 16.0 / 24.0),
                px(layout.top_bar_mark_height),
            );
            let ink =
                (layout.bar_height - layout.top_bar_icon) / 2.0 + layout.top_bar_icon * 22.0 / 24.0;
            let mark = gfx.fill(color::ACCENT, width, height)?;
            mark.SetOpacity(0.0)?;
            mark.SetClip(&gfx.rounded_clip(width, height, height / 2.0)?)?;
            let y = px((ink + layout.bar_height - layout.top_bar_mark_height) / 2.0);
            mark.SetOffset(point(x + ((side - width) / 2.0).round(), top + y))?;
            children.InsertAtTop(&mark)?;
            let cursor = gfx.outline(side, side, side / 2.0, px(layout.top_bar_cursor))?;
            cursor.SetOffset(point(x, top))?;
            cursor.SetOpacity(0.0)?;
            children.InsertAtTop(&cursor)?;
            tabs.push(TabView {
                pill,
                icon,
                mark,
                cursor,
            });
            left += layout.bar_height + layout.gap_s;
        }

        // The profile button: there is no avatar here.
        let x = px(layout.content_right) - side;
        let pill = gfx.fill(color::BAR_PILL, side, side)?;
        pill.SetClip(&circle)?;
        pill.SetOffset(point(x, top))?;
        children.InsertAtTop(&pill)?;
        let profile = gfx.icon(Icon::User, icon_size, color::PRIMARY)?;
        profile.place(x + icon_inset, top + icon_inset)?;
        children.InsertAtTop(&profile.visual)?;
        Ok(Bar {
            tabs,
            _wordmark: wordmark,
            _profile: profile,
        })
    }

    fn after_move(&mut self) -> Result<()> {
        // The cards at the target exist before anything moves; those left behind stay until it has ended.
        self.realise()?;
        self.move_to_targets(true)?;
        let hero = self.page.hero();
        if self.scene.as_ref().is_some_and(|s| s.shown != Some(hero)) {
            // TM-5: the hero waits until focus rests.
            self.dwell.Stop()?;
            self.dwell.Start()?;
        }
        Ok(())
    }

    /// Scrolls, rings, captions and the bar to where the page model is.
    fn move_to_targets(&mut self, animate: bool) -> Result<()> {
        self.generation += 1;
        let generation = self.generation;
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let (page, motion, content) = (&self.page, &self.motion, &self.content);
        let (active, searching) = (self.active, self.searching);
        let (layout, scale) = (scene.layout, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        let y = px(layout.first_row_line - page.offset());
        if !animate {
            scene.rows_scroll.SetOffset(point(0.0, y))?;
        }
        let mut start = || -> Result<()> {
            if animate {
                motion.slide_y(&scene.rows_scroll.cast::<Visual>()?, y, timing::SCROLL)?;
            }
            for (&row, view) in &mut scene.rows {
                let shape = content.rows[row].shape;
                let x = -px(rail_offset(&layout, page, row, shape));
                if animate {
                    motion.slide_x(&view.strip.cast()?, x, timing::SCROLL)?;
                } else {
                    view.strip.SetOffset(point(x, px(layout.heading_to_art)))?;
                }
                let focused = page
                    .card()
                    .filter(|card| active && card.0 == row)
                    .map(|card| card.1);
                view.set_focus(motion, &layout, shape, scale, focused)?;
            }
            if searching {
                return scene.bar.show(motion, None, page.tab());
            }
            let tab = (active && page.zone() == Zone::Bar).then(|| page.tab());
            scene.bar.show(motion, tab, page.selected_tab())
        };
        if !animate {
            return start();
        }
        self.move_batch = Some(motion.batch(start, move || {
            with("trim", |view| {
                if view.generation == generation {
                    view.trim_rows()?;
                    view.publish();
                }
                Ok(())
            });
        })?);
        Ok(())
    }

    /// Adds the rows and cards the page's target shows or may show next.
    fn realise(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let (gfx, page, content) = (&self.gfx, &self.page, &self.content);
        let (layout, scale) = (scene.layout, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        for row in page.realised_rows() {
            let data = &content.rows[row];
            let slots = slots(&layout, data.shape);
            let view = match scene.rows.entry(row) {
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::btree_map::Entry::Vacant(entry) => {
                    let view = RowView::new(gfx, &layout, scale, data)?;
                    view.visual.SetOffset(point(0.0, px(page.top(row))))?;
                    let x = -px(rail_offset(&layout, page, row, data.shape));
                    view.strip.SetOffset(point(x, px(layout.heading_to_art)))?;
                    scene.rows_scroll.Children()?.InsertAtTop(&view.visual)?;
                    entry.insert(view)
                }
            };
            let distance = row.abs_diff(page.row()) as u32;
            let on_screen = page.rail(row).on_screen();
            for column in page.rail(row).realised() {
                if view.cards.contains_key(&column) {
                    continue;
                }
                let card = &data.cards[column];
                let mut card_view = CardView::new(gfx, &layout, scale, slots, card)?;
                // Beside the strip's start by whole pixels, so every card rests on the pixel grid.
                let x = px(slots.left + column as f32 * slots.pitch);
                card_view.visual.SetOffset(point(x, 0.0))?;
                view.strip.Children()?.InsertAtTop(&card_view.visual)?;
                let priority = 2 * distance + u32::from(!on_screen.contains(&column)) + 1;
                let size = (px(slots.width) as u32, px(slots.height) as u32);
                let id = self.loader.request(&card.picture, size, false, priority);
                self.requests.insert(id, Target::Card(row, column));
                card_view.request = Some(id);
                view.cards.insert(column, card_view);
            }
            for ring in &view.rings {
                // Kept above the cards added since.
                view.strip.Children()?.Remove(ring)?;
                view.strip.Children()?.InsertAtTop(ring)?;
            }
        }
        Ok(())
    }

    /// Drops the rows and cards that are no longer near the target.
    fn trim_rows(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let rows: BTreeSet<_> = self.page.realised_rows().collect();
        let mut dropped = Vec::new();
        let gone: Vec<_> = scene
            .rows
            .keys()
            .copied()
            .filter(|row| !rows.contains(row))
            .collect();
        for row in gone {
            if let Some(view) = scene.rows.remove(&row) {
                scene.rows_scroll.Children()?.Remove(&view.visual)?;
                dropped.extend(view.cards.into_values().filter_map(|card| card.request));
            }
        }
        for (&row, view) in &mut scene.rows {
            let keep = self.page.rail(row).realised();
            let gone: Vec<_> = view
                .cards
                .keys()
                .copied()
                .filter(|column| !keep.contains(column))
                .collect();
            for column in gone {
                if let Some(card) = view.cards.remove(&column) {
                    view.strip.Children()?.Remove(&card.visual)?;
                    dropped.extend(card.request);
                }
            }
        }
        for id in dropped {
            self.loader.cancel(id);
            self.requests.remove(&id);
        }
        Ok(())
    }

    /// Shows the hero of the card focus rests on: its text at once, its backdrop when decoded.
    fn show_hero(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let (row, column) = self.page.hero();
        if scene.shown == Some((row, column)) {
            return Ok(());
        }
        let (layout, scale) = (scene.layout, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        let card = &self.content.rows[row].cards[column];
        let (left, width) = (px(layout.content_left), px(layout.synopsis_width));
        let body = |text, color, lines| Text {
            text,
            font: Font::Regular,
            size: layout.body.size * scale,
            line: px(layout.body.line),
            color,
            max_width: width,
            max_lines: lines,
            spacing: 0.0,
        };
        let title = self.gfx.text(&Text {
            font: Font::Title,
            size: TITLE.size * scale,
            line: px(TITLE.line),
            max_width: px(layout.logo_width),
            ..body(&card.title, color::PRIMARY, 2)
        })?;
        title.place(
            left,
            px(layout.logo.bottom) - (title.height - 2 * title.inset) as f32,
        )?;
        let mut drawn = vec![title];
        for (text, top) in [
            (
                body(&card.metadata, color::SECONDARY, 1),
                layout.metadata.top,
            ),
            (body(&card.synopsis, color::PRIMARY, 2), layout.synopsis.top),
            (body(&card.cast, color::QUATERNARY, 1), layout.details.top),
        ] {
            let line = self.gfx.text(&text)?;
            line.place(left, px(top))?;
            drawn.push(line);
        }
        scene
            .hero
            .show(&self.gfx, &self.motion, drawn, true, timing::FOCUS, |id| {
                with("hero fade", |view| match &mut view.scene {
                    Some(scene) => scene.hero.ended(id),
                    None => Ok(()),
                });
            })?;
        scene.shown = Some((row, column));

        if let Some(id) = scene.backdrop_request.take() {
            self.loader.cancel(id);
            self.requests.remove(&id);
        }
        if scene.backdrop_for != Some((row, column)) {
            let size = (
                px(layout.backdrop.width) as u32,
                px(layout.backdrop.height) as u32,
            );
            let id = self.loader.request(&card.backdrop, size, true, 0);
            self.requests.insert(id, Target::Backdrop(row, column));
            scene.backdrop_request = Some(id);
        }
        Ok(())
    }

    /// Uploads decoded pictures, a few milliseconds at a time.
    fn show_pictures(&mut self) -> Result<()> {
        if self.startup.first_commit.is_none() {
            // Uploading now would delay the page itself: changes reach the compositor when the thread is idle.
            return Ok(());
        }
        let started = Instant::now();
        while let Some((id, picture)) = self.loader.take_finished() {
            let target = self.requests.remove(&id);
            match (target, picture) {
                // No longer wanted.
                (None, _) => {}
                (Some(target), Err(error)) => {
                    log::write(&format!("picture of {target:?}: {error}"));
                }
                (Some(target), Ok(pixels)) => {
                    let drawn = self.gfx.picture(&pixels)?;
                    self.show_picture(target, id, drawn)?;
                }
            }
            if started.elapsed() > UPLOAD_BUDGET {
                self.ui.post_idle(|| {
                    with("pictures", HomeView::show_pictures);
                });
                break;
            }
        }
        if !self.pictures_settled && self.visible_pictures_shown() {
            self.pictures_settled = true;
            self.startup.pictures_uploaded = Some(ms_since_process_start());
            self.on_commit(|startup| &mut startup.all_pictures)?;
        }
        Ok(())
    }

    fn show_picture(&mut self, target: Target, id: u64, drawn: Drawn) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        match target {
            Target::Card(row, column) => {
                let card = scene
                    .rows
                    .get_mut(&row)
                    .and_then(|view| view.cards.get_mut(&column))
                    .filter(|card| card.request == Some(id));
                if let Some(card) = card {
                    card.request = None;
                    // Above the panel fill, under the progress bar.
                    let children = card.art.Children()?;
                    let fill = children.First()?.Current()?;
                    drawn.visual.SetOpacity(0.0)?;
                    children.InsertAbove(&drawn.visual, &fill)?;
                    self.motion
                        .fade(&drawn.visual.cast()?, 1.0, timing::FOCUS)?;
                    card.picture = Some(drawn);
                }
            }
            Target::Backdrop(row, column) => {
                if scene.backdrop_request == Some(id) {
                    scene.backdrop_request = None;
                    scene.backdrop_for = Some((row, column));
                    scene.backdrop.show(
                        &self.gfx,
                        &self.motion,
                        vec![drawn],
                        false,
                        timing::BACKDROP,
                        |id| {
                            with("backdrop fade", |view| match &mut view.scene {
                                Some(scene) => scene.backdrop.ended(id),
                                None => Ok(()),
                            });
                        },
                    )?;
                }
            }
        }
        Ok(())
    }

    /// Whether the focused row's cards on screen and the backdrop are drawn.
    fn visible_pictures_shown(&self) -> bool {
        let Some(scene) = &self.scene else {
            return false;
        };
        let row = self.page.row();
        scene.backdrop_for == Some(self.page.hero())
            && scene.rows.get(&row).is_some_and(|view| {
                self.page
                    .rail(row)
                    .on_screen()
                    .all(|column| view.cards.get(&column).is_some_and(|c| c.picture.is_some()))
            })
    }

    fn pulse(&self) -> Result<()> {
        let (Some(scene), Some((row, column))) = (&self.scene, self.page.card()) else {
            return Ok(());
        };
        let slots = slots(&scene.layout, self.content.rows[row].shape);
        let Some(card) = scene.rows.get(&row).and_then(|v| v.cards.get(&column)) else {
            return Ok(());
        };
        let size = Vector2 {
            X: slots.width * scene.scale,
            Y: slots.height * scene.scale,
        };
        self.motion.pulse(&card.art.cast()?, size, timing::FOCUS)
    }
}

impl Fading {
    fn new(compositor: &Compositor) -> Result<Self> {
        Ok(Self {
            parent: compositor.CreateContainerVisual()?,
            layers: Vec::new(),
            batch: None,
        })
    }

    /// Fades `drawn` in over what is shown; `out` fades that out as well (text, which the new layer doesn't cover).
    /// The first content appears at once. `ended` gets the new layer's id on the UI thread.
    fn show(
        &mut self,
        gfx: &Graphics,
        motion: &Motion,
        drawn: Vec<Drawn>,
        out: bool,
        ms: u64,
        ended: impl Fn(u64) + Send + 'static,
    ) -> Result<()> {
        let layer = gfx.compositor.CreateContainerVisual()?;
        for item in &drawn {
            layer.Children()?.InsertAtTop(&item.visual)?;
        }
        self.parent.Children()?.InsertAtTop(&layer)?;
        let id = self.layers.last().map_or(0, |(id, ..)| id + 1);
        if !self.layers.is_empty() {
            layer.SetOpacity(0.0)?;
            let old = &self.layers;
            self.batch = Some(motion.batch(
                || {
                    motion.fade(&layer.cast()?, 1.0, ms)?;
                    if out {
                        for (_, visual, _) in old {
                            motion.fade(&visual.cast()?, 0.0, ms)?;
                        }
                    }
                    Ok(())
                },
                move || ended(id),
            )?);
        }
        self.layers.push((id, layer, drawn));
        Ok(())
    }

    /// Layer `id` is fully shown: the ones under it go.
    fn ended(&mut self, id: u64) -> Result<()> {
        // A layer whose own fade-in was replaced by a fade-out ends too; only the newest covers the others.
        if self.layers.last().is_none_or(|(newest, ..)| *newest != id) {
            return Ok(());
        }
        let parent = self.parent.Children()?;
        for (_, visual, _) in self.layers.drain(..self.layers.len() - 1) {
            parent.Remove(&visual)?;
        }
        Ok(())
    }
}

impl RowView {
    fn new(gfx: &Graphics, layout: &Layout, scale: f32, row: &Row) -> Result<Self> {
        let px = |epx: f32| (epx * scale).round();
        let visual = gfx.compositor.CreateContainerVisual()?;
        let heading = gfx.text(&Text {
            text: &row.title,
            font: Font::Semibold,
            size: layout.heading.size * scale,
            line: px(layout.heading.line),
            color: color::PRIMARY,
            max_width: px(layout.content_right - layout.content_left),
            max_lines: 1,
            spacing: 0.0,
        })?;
        heading.place(px(layout.content_left), 0.0)?;
        visual.Children()?.InsertAtTop(&heading.visual)?;
        let strip = gfx.compositor.CreateContainerVisual()?;
        visual.Children()?.InsertAtTop(&strip)?;
        let slots = slots(layout, row.shape);
        let reach = px(layout.focus_reach);
        let ring = || -> Result<ShapeVisual> {
            let ring = gfx.outline(
                px(slots.width) + 2.0 * reach,
                px(slots.height) + 2.0 * reach,
                px(slots.radius) + reach,
                px(layout.focus_line),
            )?;
            ring.SetOpacity(0.0)?;
            strip.Children()?.InsertAtTop(&ring)?;
            Ok(ring)
        };
        Ok(Self {
            rings: [ring()?, ring()?],
            visual,
            strip,
            ring: 0,
            focused: None,
            cards: BTreeMap::new(),
            _heading: heading,
        })
    }

    /// Moves the ring and the bright caption to `focused`.
    fn set_focus(
        &mut self,
        motion: &Motion,
        layout: &Layout,
        shape: Shape,
        scale: f32,
        focused: Option<usize>,
    ) -> Result<()> {
        if self.focused == focused {
            return Ok(());
        }
        let px = |epx: f32| (epx * scale).round();
        if let Some(old) = self.focused {
            motion.fade(&self.rings[self.ring].cast()?, 0.0, timing::FOCUS)?;
            if let Some(card) = self.cards.get(&old) {
                motion.fade(
                    &card.caption.visual.cast()?,
                    color::TERTIARY_OPACITY,
                    timing::FOCUS,
                )?;
            }
        }
        if let Some(new) = focused {
            self.ring ^= 1;
            let ring = &self.rings[self.ring];
            let slots = slots(layout, shape);
            let reach = px(layout.focus_reach);
            let x = px(slots.left + new as f32 * slots.pitch);
            ring.SetOffset(point(x - reach, -reach))?;
            motion.fade(&ring.cast()?, 1.0, timing::FOCUS)?;
            if let Some(card) = self.cards.get(&new) {
                motion.fade(&card.caption.visual.cast()?, 1.0, timing::FOCUS)?;
            }
        }
        self.focused = focused;
        Ok(())
    }
}

impl CardView {
    fn new(
        gfx: &Graphics,
        layout: &Layout,
        scale: f32,
        slots: &Slots,
        card: &Card,
    ) -> Result<Self> {
        let px = |epx: f32| (epx * scale).round();
        let (width, height) = (px(slots.width), px(slots.height));
        let visual = gfx.compositor.CreateContainerVisual()?;
        let art = gfx.compositor.CreateContainerVisual()?;
        art.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        art.SetClip(&gfx.rounded_clip(width, height, px(slots.radius))?)?;
        art.Children()?
            .InsertAtBottom(&gfx.fill(color::PANEL, width, height)?)?;
        if let Some(progress) = card.progress {
            let inset = px(layout.gap_m);
            let (track, bar) = (width - 2.0 * inset, px(layout.progress_height));
            for (fill, wide) in [
                (color::TRACK, track),
                (color::ACCENT, (track * progress.clamp(0.0, 1.0)).round()),
            ] {
                let part = gfx.fill(fill, wide, bar)?;
                part.SetClip(&gfx.rounded_clip(wide, bar, bar / 2.0)?)?;
                part.SetOffset(point(inset, height - inset))?;
                art.Children()?.InsertAtTop(&part)?;
            }
        }
        visual.Children()?.InsertAtTop(&art)?;
        let caption = gfx.text(&Text {
            text: &card.title,
            font: Font::Regular,
            size: layout.body.size * scale,
            line: px(layout.body.line),
            color: color::PRIMARY,
            max_width: width,
            max_lines: 1,
            spacing: 0.0,
        })?;
        caption.place(0.0, height + px(layout.gap_s))?;
        caption.visual.SetOpacity(color::TERTIARY_OPACITY)?;
        visual.Children()?.InsertAtTop(&caption.visual)?;
        Ok(Self {
            visual,
            art,
            picture: None,
            caption,
            request: None,
        })
    }
}

impl Bar {
    /// B.4 Top bar's two looks, the cursor on the focused tab, and the accent bar under the current page's.
    fn show(&self, motion: &Motion, focused: Option<usize>, current: usize) -> Result<()> {
        let on = |yes: bool| f32::from(u8::from(yes));
        for (index, tab) in self.tabs.iter().enumerate() {
            let is_current = index == current;
            let pill = match (is_current, focused.is_some()) {
                (true, true) => 0.90,
                (true, false) => 0.45,
                (false, true) => 0.70,
                (false, false) => 0.35,
            };
            let ink = if is_current || focused.is_some() {
                1.0
            } else {
                0.35
            };
            motion.fade(&tab.pill.cast()?, pill, timing::BAR)?;
            motion.fade(&tab.icon.visual.cast()?, ink, timing::BAR)?;
            motion.fade(&tab.mark.cast()?, on(is_current), timing::BAR)?;
            motion.fade(
                &tab.cursor.cast()?,
                on(focused == Some(index)),
                timing::FOCUS,
            )?;
        }
        Ok(())
    }
}

/// The left edge of the tabs, which are centred on the screen.
fn bar_left(layout: &Layout, tabs: usize) -> f32 {
    let count = tabs as f32;
    let width = count * layout.bar_height + (count - 1.0).max(0.0) * layout.gap_s;
    (layout.platform.width - width) / 2.0
}

fn slots(layout: &Layout, shape: Shape) -> &Slots {
    match shape {
        Shape::Poster => &layout.poster,
        Shape::Wide => &layout.wide,
    }
}

/// How far row `row` is scrolled, in epx.
fn rail_offset(layout: &Layout, page: &Page, row: usize, shape: Shape) -> f32 {
    page.rail(row).first() as f32 * slots(layout, shape).pitch
}
