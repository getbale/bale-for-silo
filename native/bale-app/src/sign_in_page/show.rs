//! What the drawn page gets: the address form with the phone's card, or the code and the password's form with the code's
//! card.

use bale_core::saved_servers;
use bale_core::server_address::Scheme;
use ui::icon::Icon;
use ui::signin_content::{Button, Card, Code, Content, Gap, Ink, Item, Pill, Placed, Round, Width};
use ui::text_entry::{Caret, Field, Kind, Scope, Spec};

use super::code::{CodeEnd, ServerLogin};
use super::focus::{ADDRESS, At, PASSWORD, PORT, USERNAME};
use super::{Draw, Screen, SignInPage};
use crate::host::Request;

const TITLE: &str = "Connect to your server";
const LEAD: &str = "Type the address you use for Silo. Bale tries a secure connection first.";
const CLEARTEXT_HINT: &str =
    "This address uses unencrypted HTTP. Fine on a trusted home network; avoid it on public Wi-Fi.";
const PHONE_TITLE: &str = "Easier with a phone";
const PHONE_TEXT: &str =
    "Open Silo on a phone or tablet on the same Wi‑Fi and tap Set up. It finishes this for you.";
const PHONE_HINT: &str = "Have Silo on your phone? Open it on the same Wi‑Fi to sign in this Xbox.";
const NO_QR: &str = "Use the address\nand code below";
const QR_NAME: &str = "Scan to sign in on your phone";

// What an empty field shows, and what a screen reader calls it.
const ADDRESS_HINT: &str = "media.example.com";
const PORT_HINT: &str = "Port: auto";
const USERNAME_HINT: &str = "Username or email";
const PASSWORD_HINT: &str = "Password";

/// The items from top to bottom, and the controls that each one has.
#[derive(Default)]
struct Layout {
    items: Vec<Placed>,
    places: Vec<Vec<At>>,
}

impl Layout {
    fn add(&mut self, item: Item, gap: Gap, controls: &[At]) {
        self.add_with_entry(item, gap, controls, None);
    }

    /// `entry`: the control that a move into the row lands on, from wherever.
    fn add_with_entry(&mut self, item: Item, gap: Gap, controls: &[At], entry: Option<usize>) {
        self.items.push(Placed { item, gap, entry });
        self.places.push(controls.to_vec());
    }

    /// A text that isn't always there.
    fn text(&mut self, text: Option<&str>, ink: Ink) {
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            let text = text.to_owned();
            self.add(Item::Text { text, ink }, Gap::S, &[]);
        }
    }
}

fn field(name: &str, width: Width, button: Option<Round>) -> Item {
    Item::Field {
        name: name.to_owned(),
        width,
        button,
    }
}

impl SignInPage {
    pub(super) fn show(&mut self) {
        self.define_fields();
        let layout = match self.screen {
            Screen::Address => self.address_layout(),
            Screen::Code | Screen::Password => self.login_layout(),
        };
        let focused = self.focus_row();
        self.places = layout.places;
        let is_address = self.screen == Screen::Address;
        let content = Content {
            items: layout.items,
            card: is_address.then(|| Card {
                title: PHONE_TITLE.to_owned(),
                text: PHONE_TEXT.to_owned(),
            }),
            code: self.shown_code(),
            ..Content::default()
        };
        self.draw(Draw::Content(Box::new(content)));
        // A control that came or went before it moved it on: focus stays on the control, not on the place.
        if focused.is_some() && self.focus_row() != focused {
            self.draw_focus();
        }
        self.tell_title();
        self.tell_back();
    }

    fn tell_title(&mut self) {
        let title = self.title();
        if title != self.title {
            self.title.clone_from(&title);
            self.ask(Request::Page { title });
        }
    }

    /// The button is there only where Back stays in the app.
    fn tell_back(&mut self) {
        let shown = self.has_code_behind() || self.goes_back();
        if self.shows_back.replace(shown) != Some(shown) {
            self.ask(Request::BackButton { shown });
        }
    }

    fn title(&self) -> String {
        match (&self.login, self.screen) {
            (Some(login), Screen::Code | Screen::Password) => format!("Sign in to {}", login.name),
            _ => TITLE.to_owned(),
        }
    }

    // ---- The text fields

    /// In the order of their places on the page. What was typed comes back with its field.
    fn define_fields(&mut self) {
        let is_busy = self.is_connecting() || self.is_sending();
        let field = |id: &str, scope, icon, hint: &str| Field {
            spec: Spec {
                id: id.to_owned(),
                scope,
                caret: Caret::WithKeyboard,
                enabled: !self.is_sending(),
                opens: !is_busy,
                password: scope == Scope::Password,
                revealed: scope == Scope::Password && self.password.is_revealed,
                ..Spec::default()
            },
            kind: Kind::Pill,
            icon,
            placeholder: hint.to_owned(),
        };
        let fields = match self.screen {
            Screen::Address => {
                let port = || field(PORT, Scope::Number, None, PORT_HINT);
                let port = self.address.shows_advanced.then(port);
                let address = field(ADDRESS, Scope::Url, None, ADDRESS_HINT);
                std::iter::once(address).chain(port).collect()
            }
            Screen::Code => Vec::new(),
            Screen::Password => vec![
                field(USERNAME, Scope::UserName, Some(Icon::User), USERNAME_HINT),
                field(PASSWORD, Scope::Password, Some(Icon::Lock), PASSWORD_HINT),
            ],
        };
        self.fields.define(fields, &mut self.steps);
        for (id, text) in [
            (ADDRESS, &self.texts.address),
            (PORT, &self.texts.port),
            (USERNAME, &self.texts.username),
        ] {
            self.fields.put(id, text, &mut self.steps);
        }
    }

    // ---- The address

    fn address_layout(&self) -> Layout {
        let form = &self.address;
        let mut page = Layout::default();
        page.add(Item::Title(TITLE.to_owned()), Gap::None, &[]);
        page.text(Some(LEAD), Ink::Secondary);
        let address = field(ADDRESS_HINT, Width::Column, None);
        page.add(address, Gap::L, &[At::Address]);
        page.text(form.error.as_deref(), Ink::Destructive);
        let cleartext = self.uses_cleartext().then_some(CLEARTEXT_HINT);
        page.text(cleartext, Ink::Quaternary);
        let buttons = [At::Connect, At::Advanced];
        page.add(self.buttons(&buttons), Gap::L, &buttons);
        if form.shows_advanced {
            self.add_advanced(&mut page);
        }
        if !form.found.is_empty() {
            page.add(Item::Header("FOUND NEARBY".to_owned()), Gap::L, &[]);
        }
        for (index, server) in form.found.iter().enumerate() {
            let row = Item::Row {
                name: server.name.clone(),
                value: saved_servers::authority(&server.address).unwrap_or_default(),
                chevron: true,
            };
            page.add(row, Gap::S, &[At::Nearby(index)]);
        }
        page
    }

    fn add_advanced(&self, page: &mut Layout) {
        let schemes = [Scheme::Auto, Scheme::Https, Scheme::Http];
        let on = schemes.iter().position(|own| *own == self.address.scheme);
        let pills = schemes.map(|scheme| Pill {
            label: scheme_name(scheme).to_owned(),
            checked: scheme == self.address.scheme,
        });
        let pills = Item::Pills(pills.into());
        page.add_with_entry(pills, Gap::M, &schemes.map(At::Scheme), on);
        page.add(field(PORT_HINT, Width::Port, None), Gap::S, &[At::Port]);
    }

    // ---- The code and the password

    fn login_layout(&self) -> Layout {
        let mut page = Layout::default();
        let Some(login) = &self.login else {
            return page;
        };
        let has_form = self.screen == Screen::Password;
        self.add_notices(&mut page, login);
        let gap = if page.items.is_empty() {
            Gap::None
        } else {
            Gap::S
        };
        page.add(Item::Title(self.title()), gap, &[]);
        page.text(Some(&self.instructions(login)), Ink::Secondary);
        if has_form {
            self.add_form(&mut page, login);
        } else {
            page.text(Some(PHONE_HINT), Ink::Quaternary);
        }
        let mut buttons = Vec::with_capacity(4);
        buttons.extend(login.new_code.map(|_| At::NewCode));
        if has_form {
            buttons.push(At::SignIn);
        } else if login.options.password_available {
            buttons.push(At::PasswordPage);
        }
        buttons.push(At::ChangeServer);
        // A move into the row lands on what the form is for.
        let entry = buttons.iter().position(|at| *at == At::SignIn);
        page.add_with_entry(self.buttons(&buttons), Gap::L, &buttons, entry);
        page
    }

    /// Why the viewer has to sign in again, or why the form closed; and that the server is without encryption.
    fn add_notices(&self, page: &mut Layout, login: &ServerLogin) {
        let expired = || {
            let name = &login.name;
            format!("You were signed out of {name}. Sign in again.")
        };
        let told = login.notice.clone();
        if let Some(text) = told.or_else(|| self.is_expired.then(expired)) {
            let alert = String::new();
            page.add(Item::Notice { text, alert }, Gap::None, &[]);
        }
        if !login.address.starts_with("https://") {
            let gap = if page.items.is_empty() {
                Gap::None
            } else {
                Gap::S
            };
            let notice = Item::Notice {
                text: saved_servers::authority(&login.address).unwrap_or_default(),
                alert: "Not encrypted".to_owned(),
            };
            page.add(notice, gap, &[]);
        }
    }

    fn instructions(&self, login: &ServerLogin) -> String {
        match self.screen {
            Screen::Password if login.is_password_only => {
                "This server only supports password sign-in.".to_owned()
            }
            Screen::Password => {
                "Enter your username and password, or scan the code with your phone.".to_owned()
            }
            _ if login.is_declined => "Show a new code to try again.".to_owned(),
            _ => format!(
                "Scan the code with your phone, or go to {} and enter it.",
                login.activate
            ),
        }
    }

    fn add_form(&self, page: &mut Layout, login: &ServerLogin) {
        let username = field(USERNAME_HINT, Width::Column, None);
        page.add(username, Gap::L, &[At::Username]);
        let reveal = Round {
            icon: if self.password.is_revealed {
                Icon::EyeOff
            } else {
                Icon::Eye
            },
            name: self.label(At::Reveal).to_owned(),
        };
        let password = field(PASSWORD_HINT, Width::Password, Some(reveal));
        // A move into the row lands on the field, never on the button beside it.
        page.add_with_entry(password, Gap::S, &[At::Password, At::Reveal], Some(0));
        page.text(self.password.error.as_deref(), Ink::Destructive);
        let provider = login.options.provider_name.as_ref();
        let provider =
            provider.filter(|_| !login.is_password_only && !self.password.hides_provider);
        let hint = provider.map(|name| format!("If you sign in with {name}, use the code."));
        page.text(hint.as_deref(), Ink::Quaternary);
    }

    /// The code's card is beside both pages, but not for a server that has no codes.
    fn shown_code(&self) -> Option<Code> {
        let login = self.login.as_ref()?;
        match self.screen {
            Screen::Address => return None,
            Screen::Password if login.is_password_only => return None,
            Screen::Code | Screen::Password => {}
        }
        let card = &login.card;
        Some(Code {
            qr: card.qr.clone(),
            waiting: card.is_waiting,
            fallback: card.has_no_qr.then(|| NO_QR.to_owned()),
            code: card.code.clone(),
            activate: card.activate.clone(),
            icon: card.end.map(|end| match end {
                CodeEnd::SignedIn => Icon::Check,
                CodeEnd::Failed => Icon::Info,
            }),
            status: card.status.clone(),
            busy: card.end.is_none(),
            mark: self.accent,
            qr_name: QR_NAME.to_owned(),
        })
    }

    // ---- The buttons

    fn buttons(&self, buttons: &[At]) -> Item {
        let buttons = buttons.iter().map(|at| Button {
            label: self.label(*at).to_owned(),
            ready: self.is_ready(*at),
            destructive: false,
        });
        Item::Buttons(buttons.collect())
    }

    fn label(&self, at: At) -> &'static str {
        let new_code = self.login.as_ref().and_then(|login| login.new_code);
        match at {
            // Back stops it.
            At::Connect if self.is_connecting() => "Connecting…",
            At::Connect => "Connect",
            At::Advanced => "Advanced",
            At::NewCode => new_code.unwrap_or_default(),
            At::PasswordPage => "Sign in with a password",
            At::SignIn if self.is_sending() => "Signing in…",
            At::SignIn => "Sign in",
            At::ChangeServer => "Change server",
            At::Reveal if self.password.is_revealed => "Hide password",
            At::Reveal => "Show password",
            _ => "",
        }
    }

    /// It does something now; else it is dimmed.
    fn is_ready(&self, at: At) -> bool {
        match at {
            At::Connect => self.can_connect(),
            At::SignIn => self.can_send_password(),
            At::NewCode => !self.is_sending(),
            _ => true,
        }
    }

    // ---- For the debug server

    /// Without an address, a name or anything of a login.
    pub(super) fn description_for_debugging(&self) -> String {
        let sample = if self.is_sample() { " sample" } else { "" };
        let form = &self.address;
        let state = match (self.screen, &self.login) {
            (Screen::Address, _) | (_, None) => {
                let contract = form.last_contract;
                let contract = contract.map(|contract| format!(" contract={contract:?}"));
                format!(
                    "server{}{}{} found={}{}",
                    if self.is_connecting() {
                        " connecting"
                    } else {
                        ""
                    },
                    if form.asks_for_consent() {
                        " question"
                    } else {
                        ""
                    },
                    if form.shows_advanced { " advanced" } else { "" },
                    form.found.len(),
                    contract.unwrap_or_default(),
                )
            }
            (screen, Some(login)) => format!(
                "{} code={}{}{}",
                if screen == Screen::Code {
                    "code"
                } else {
                    "password"
                },
                login.state(),
                if login.is_password_only {
                    " password-only"
                } else {
                    ""
                },
                if self.is_sending() { " sending" } else { "" },
            ),
        };
        let has_error = match self.screen {
            Screen::Address => form.error.is_some(),
            _ => self.password.error.is_some(),
        };
        let error = if has_error { " error" } else { "" };
        format!("sign-in{sample} {state} focus={:?}{error}", self.at)
    }
}

fn scheme_name(scheme: Scheme) -> &'static str {
    match scheme {
        Scheme::Auto => "Auto",
        Scheme::Https => "HTTPS",
        Scheme::Http => "HTTP",
    }
}
