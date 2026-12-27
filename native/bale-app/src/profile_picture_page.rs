//! Choose a picture, over the profile editor (ui-pages.md B.2 item 10; TvProfileAvatarPicker.kt): the styles, Shuffle, and
//! the pictures of one style. The profile that is filled in is the household's draft, which only a choice changes: to look
//! at other styles doesn't, and nothing is saved before the editor's Save.

use std::sync::{Arc, LazyLock};

use bale_core::api::{Api, ApiError};
use bale_core::avatar_presets::{self, INITIALS, Preset, STYLES};
use bale_core::household::{Household, ProfileForm};
use bale_core::layout_helpers::accent_ink_on;
use bale_core::layout_tokens::{LayoutPlatform, LayoutTokensTable, compute};
use bale_core::session_memory::Memory;
use serde::Deserialize;
use ui::avatars::{At, COLUMNS};
use ui::avatars_content::{self, Content, Picture, Pill, Places};
use ui::input::Action;

use crate::host::{Attach, Request, Told};
use crate::page::{self, Page};

pub type Event = page::Event<avatars_content::Event, Call>;
pub type Step = page::Step<Draw, Call>;

const TITLE: &str = "Choose a picture";
const SHUFFLE: &str = "Shuffle";
const ROWS: usize = 3;

static TOKENS: LazyLock<LayoutTokensTable> =
    LazyLock::new(|| compute(LayoutPlatform::XBOX).expect("the Xbox has a layout"));

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Start {
    /// The profile to begin with when nothing is filled in yet (debug server).
    pub profile: Option<String>,
    /// Of a made-up household (debug server).
    #[serde(default, rename = "sample")]
    pub is_sample: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    Content(Box<Content>),
    /// Focus there. `picture`: the one that Down from the styles goes to.
    Focus {
        at: At,
        picture: usize,
    },
}

/// The page asks the server nothing.
#[derive(Debug)]
pub enum Call {}

impl page::Call for Call {
    type Answer = ();

    fn name(&self) -> &'static str {
        match *self {}
    }

    fn make(&self, _: Api, _: &Memory) -> Result<(), ApiError> {
        match *self {}
    }
}

pub struct ProfilePicturePage {
    start: Start,
    household: Arc<Household>,
    form: ProfileForm,
    /// The style on screen, and which of its sets of pictures.
    style: String,
    batch: i32,
    presets: Vec<Preset>,
    /// Shuffle is the pill after the last style.
    at: At,
    /// The picture that had focus last, or the current one of a new set.
    last_picture: usize,
    /// The viewer's accent, for the current picture's mark.
    accent: u32,
    is_open: bool,
    /// The page goes back to the editor: who manages the profiles goes on.
    keeps_managing: bool,
    steps: Vec<Step>,
}

impl ProfilePicturePage {
    pub fn new(start: Start, household: Arc<Household>) -> Self {
        Self {
            start,
            household,
            form: ProfileForm::default(),
            style: String::new(),
            batch: 0,
            presets: Vec::new(),
            at: At::Pill(0),
            last_picture: 0,
            accent: 0,
            is_open: false,
            keeps_managing: false,
            steps: Vec::new(),
        }
    }

    fn open(&mut self, attach: &Attach) {
        self.is_open = attach.current;
        self.ask(Request::Page {
            title: TITLE.to_owned(),
        });
        if !attach.current {
            return;
        }
        self.accent = attach.look.accent;
        self.keeps_managing = false;
        self.form = self.household.draft().unwrap_or_else(|| self.first_form());
        self.style = self.form.style().to_owned();
        self.batch = self.form.batch();
        self.show_set();
        self.at = match self.has_pictures() {
            true => At::Picture(self.last_picture),
            false => At::Pill(self.active_pill()),
        };
        self.show();
        self.focus();
    }

    fn first_form(&self) -> ProfileForm {
        let members = self.household.members();
        let profile = self.start.profile.as_deref();
        let member = profile.and_then(|id| members.by_id(id));
        member.map_or_else(ProfileForm::default, ProfileForm::of)
    }

    fn close(&mut self) {
        self.is_open = false;
        if !self.keeps_managing {
            self.household.end_managing();
        }
    }

    // ---- The styles and their pictures

    /// Initials are drawn from the name: there is nothing to choose from.
    fn has_pictures(&self) -> bool {
        self.style != INITIALS
    }

    fn show_set(&mut self) {
        self.presets = avatar_presets::batch(&self.style, self.batch);
        self.last_picture = self.current().unwrap_or_default();
    }

    /// The profile's picture among those on screen.
    fn current(&self) -> Option<usize> {
        let avatar = self.form.avatar();
        let mut presets = self.presets.iter();
        let current = presets.position(|preset| preset.reference() == avatar);
        current.filter(|_| self.has_pictures())
    }

    fn active_pill(&self) -> usize {
        let active = STYLES.iter().position(|style| style.id == self.style);
        active.unwrap_or_default()
    }

    // ---- What the viewer does

    fn is_there(&self, at: At) -> bool {
        match at {
            At::Pill(pill) => pill <= STYLES.len(),
            At::Picture(picture) => picture < self.presets.len(),
        }
    }

    fn moved(&mut self, at: At, name: String) {
        if self.is_there(at) {
            self.keep_place(at);
            self.ask(Request::Focused { index: None, name });
        }
    }

    fn keep_place(&mut self, at: At) {
        self.at = at;
        if let At::Picture(picture) = at {
            self.last_picture = picture;
        }
    }

    fn choose(&mut self, at: At) {
        if !self.is_there(at) {
            return;
        }
        self.keep_place(at);
        match at {
            At::Picture(picture) => {
                self.form.select_picture(&self.presets[picture], self.batch);
                self.take_choice();
                return;
            }
            At::Pill(pill) => match STYLES.get(pill) {
                Some(style) if style.id == INITIALS => {
                    self.form.select_style(INITIALS);
                    self.take_choice();
                    return;
                }
                Some(style) if style.id == self.style => {}
                Some(style) => {
                    style.id.clone_into(&mut self.style);
                    let is_own = style.id == self.form.style();
                    self.batch = if is_own { self.form.batch() } else { 0 };
                    self.show_set();
                }
                None => {
                    self.batch += 1;
                    self.show_set();
                }
            },
        }
        self.show();
        self.put_focus();
    }

    fn take_choice(&mut self) {
        self.household.keep_draft(self.form.clone());
        self.go_back();
    }

    fn go_back(&mut self) {
        self.keeps_managing = true;
        self.ask(Request::GoBack);
    }

    // ---- What is drawn

    fn show(&mut self) {
        let content = Box::new(self.content());
        self.steps.push(Step::Draw(Draw::Content(content)));
    }

    fn put_focus(&mut self) {
        self.steps.push(Step::Draw(Draw::Focus {
            at: self.at,
            picture: self.last_picture,
        }));
    }

    fn focus(&mut self) {
        self.put_focus();
        self.ask(Request::FocusPage);
    }

    fn content(&self) -> Content {
        let has_pictures = self.has_pictures();
        let current = self.current();
        let pictures = self.presets.iter().take(COLUMNS * ROWS).enumerate();
        let pictures = pictures.map(|(index, preset)| {
            let is_current = current == Some(index);
            let number = index + 1;
            let address = preset.picture();
            Picture {
                key: address.map_or_else(String::new, |address| address.url().to_owned()),
                current: is_current,
                name: match is_current {
                    true => format!("Picture {number}, current"),
                    false => format!("Picture {number}"),
                },
            }
        });
        let pills = STYLES.iter().map(|style| Pill {
            label: style.label.to_owned(),
            active: style.id == self.style,
        });
        let has_name = self.form.has_name();
        Content {
            title: TITLE.to_owned(),
            pills: pills.collect(),
            shuffle: has_pictures.then(|| SHUFFLE.to_owned()),
            pictures: match has_pictures {
                true => pictures.collect(),
                false => Vec::new(),
            },
            preview: self.form.picture().map(|own| own.url().to_owned()),
            name: match has_name {
                true => self.form.name.clone(),
                false => "Name".to_owned(),
            },
            placeholder: !has_name,
            mark: self.accent,
            mark_ink: accent_ink_on(self.accent),
            places: places(&TOKENS),
        }
    }

    fn want(&mut self, keys: Vec<String>) {
        let presets = self.presets.iter().filter_map(Preset::picture);
        let known: Vec<_> = presets.chain(self.form.picture()).collect();
        let wanted = keys.into_iter().map(|key| {
            let address = known.iter().find(|address| address.url() == key);
            (key.clone(), address.cloned())
        });
        self.steps.push(Step::Pictures(wanted.collect()));
    }

    fn ask(&mut self, request: Request) {
        self.steps.push(Step::Ask(request));
    }
}

/// Under the title the styles, then three rows of pictures that end on the safe bottom, and the big
/// one on their right.
fn places(tokens: &LayoutTokensTable) -> Places {
    let unit = tokens.unit;
    let left = |column: usize| tokens.poster.first_left + column as f64 * tokens.poster.pitch;
    let size = tokens.poster.width;
    let pills_top = tokens.search_header_top + tokens.page_title.line_height + tokens.gap_medium;
    let top = pills_top + tokens.tab_height + tokens.gap_medium + 2.0 * unit;
    let right = left(COLUMNS - 1) + size;
    let preview = left(COLUMNS);
    let epx = |place: f64| place as f32;
    Places {
        title: (epx(tokens.content_left), epx(tokens.search_header_top)),
        pills: (
            epx(tokens.content_left),
            epx(pills_top),
            epx(right - tokens.content_left),
        ),
        lefts: (0..COLUMNS).map(|column| epx(left(column))).collect(),
        top: epx(top),
        pitch: epx((tokens.safe_bottom - top - size) / (ROWS - 1) as f64),
        size: epx(size),
        preview: (
            epx(preview),
            epx(tokens.content_right - preview),
            epx(80.0 * unit),
        ),
        bottom: epx(tokens.safe_bottom),
        check: epx(12.0 * unit),
    }
}

impl Page for ProfilePicturePage {
    type Drawn = avatars_content::Event;
    type Draw = Draw;
    type Call = Call;

    fn own_bar(&self) -> Option<bool> {
        Some(true)
    }

    fn step(&mut self, event: Event) -> Vec<Step> {
        match event {
            Event::Open { attach, .. } => self.open(&attach),
            Event::Close => self.close(),
            _ if !self.is_open => {}
            Event::Drawn { event, .. } => match event {
                avatars_content::Event::Chosen(at) => self.choose(at),
                avatars_content::Event::Focus(at, name) => self.moved(at, name),
                avatars_content::Event::Want(keys) => self.want(keys),
            },
            Event::Told(Told::Entered | Told::RestoreFocus) => self.focus(),
            _ => {}
        }
        std::mem::take(&mut self.steps)
    }

    fn leave(&mut self, key: Action) -> Option<Vec<Step>> {
        if key != Action::Back {
            return None;
        }
        self.go_back();
        Some(std::mem::take(&mut self.steps))
    }

    fn describe(&self) -> String {
        format!(
            "profile-picture{} style={} batch={} focus={:?}",
            if self.start.is_sample { " sample" } else { "" },
            self.style,
            self.batch,
            self.at,
        )
    }
}

#[cfg(test)]
mod tests;
