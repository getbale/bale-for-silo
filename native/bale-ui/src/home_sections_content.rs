//! What Customize Home shows and tells its host, without a call of Windows: `win/home_sections.rs` draws it.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Loading,
    Rest,
    Grabbed,
    /// Saving, resetting, the Add row list loading: keys wait.
    Busy,
    /// A panel or a question is open.
    Panel,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub name: String,
    /// "Server" or "Yours".
    pub tag: String,
    pub count: String,
    pub hidden: bool,
    /// Up to three picture keys.
    pub thumbs: Vec<String>,
    /// What Narrator says.
    pub label: String,
}

/// Where everything is, in epx.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    pub title_top: f32,
    pub pills_top: f32,
    pub pill: f32,
    pub list_top: f32,
    pub hint_top: f32,
    pub card: (f32, f32, f32),
    pub card_gap: f32,
    pub icon: f32,
    pub thumb: (f32, f32, f32),
    pub badge: (f32, f32),
    pub hidden_inset: f32,
    pub hidden_opacity: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub mode: Mode,
    pub title: String,
    pub pills: Vec<String>,
    pub rows: Vec<Row>,
    /// The rows before the hidden group.
    pub visible: usize,
    pub heading: String,
    pub message: Option<String>,
    pub hint: String,
    pub hint_error: bool,
    pub places: Places,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Focus moved: 0 a pill, 1 a row; its index; its name.
    Focus(i32, i32, String),
    Pill(usize),
    /// A row's Select, with the row's top on the page (epx) for a panel that hangs from it.
    Select(usize, f32),
    Options(usize, f32),
    Step(i32),
    Want(String),
}
