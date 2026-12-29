//! Opens and closes what the way between the pages puts on screen. What leaves stays drawn until the fade to the next is over,
//! but nothing of it is open any more: it can't take keys or focus, nor change what the next one shows. Only the shell's bar
//! lives on until then, and goes to rest while it fades.

use bale_app::host::{Attach, Request, Told};
use bale_app::in_session::household;
use bale_app::navigation::target::Target;
use bale_app::navigation::{Event, Screen};
use bale_app::window::host::{Ask, Holder};
use ui::log;
use windows::UI::Composition::ContainerVisual;

use super::stage::{PagePlace, ScreenPlace, ShellPlace, Size};
use super::{
    ask, connection, fades, focus, ground, happen, is_failure, kept_settings, session, this_xbox,
    way, with,
};
use crate::abi::app_abi::run;
use crate::abi::app_abi::{draw_over_shell, open, tell};
use crate::abi::{self as drawn_page, Ground, player, set_accent, to_host_units};

// ---- From one screen to the next

/// Shows this in the place of what is on screen.
pub fn show(screen: Screen, is_back: bool, is_at_once: bool) {
    fades::end_all();
    leave_screen();
    if let Screen::Shell { .. } = screen {
        close_covered_shell();
    }
    let is_seen = is_at_once;
    let put = with(|window| {
        let place = match screen {
            Screen::Player => ScreenPlace::Player(None),
            Screen::Page(app) => ScreenPlace::Page(Box::new(window.page_place(app)?)),
            Screen::Shell { shell, under } => {
                let mut place = ShellPlace::new(&window.compositor, shell)?;
                if let Some(page) = under {
                    place.put(window.page_place(page)?)?;
                }
                ScreenPlace::Shell(Box::new(place))
            }
        };
        window.stage.put(place, is_seen)
    });
    if put.is_none_or(|put| is_failure("no place for a screen", put)) {
        ask(&Ask::CannotDraw { page: None });
        return;
    }
    let holder = match screen {
        Screen::Player => {
            ask(&Ask::PlayerComes);
            None
        }
        Screen::Page(app) => {
            open_page(app);
            Some(Holder::Page)
        }
        Screen::Shell { shell, under } => {
            open_shell(shell);
            match under {
                Some(page) => {
                    open_page(page);
                    Some(Holder::Page)
                }
                None => Some(Holder::Bar),
            }
        }
    };
    focus::screen_comes(holder);
    if is_at_once {
        fades::end_all();
    } else {
        fades::begin(false, is_back);
    }
}

/// Shows this under the shell's bar, in the place of the page that is there.
pub fn show_under_bar(app: u64) {
    fades::end(true);
    let left = with(|window| {
        let page = window.stage.shell()?.page.as_ref()?;
        Some((page.app, page.handle))
    });
    let left = left.flatten();
    if let Some((app, handle)) = left {
        run::left(app);
        close_page(app, handle);
        focus::page_goes();
    }
    let put = with(|window| {
        let place = window.page_place(app)?;
        if left.is_some() {
            place.hide()?;
        }
        match window.stage.shell_mut() {
            Some(shell) => shell.put(place),
            None => Ok(()),
        }
    });
    if put.is_none_or(|put| is_failure("no place for a page", put)) {
        return;
    }
    open_page(app);
    fades::begin_under_bar(left.is_some());
}

/// The viewer leaves what is on screen, which stays drawn.
fn leave_screen() {
    let screen = with(|window| {
        let is_player = window.stage.has_player();
        let shell = window.stage.shell();
        let shell = shell.map(|shell| (shell.app, shell.handle.is_some()));
        let page = window.stage.page().map(|page| (page.app, page.handle));
        (is_player, shell, page)
    });
    let Some((is_player, shell, page)) = screen else {
        return;
    };
    let shell_app = shell.map(|(app, _)| app);
    if let Some(app) = shell_app.or(page.map(|(app, _)| app)) {
        run::left(app);
    }
    if let Some((app, false)) = shell {
        // A bar that is drawn is closed when it has faded out.
        closed(app);
    }
    if let Some((app, handle)) = page {
        close_page(app, handle);
    }
    focus::screen_leaves();
    if is_player {
        player::leaves_screen();
        ask(&Ask::PlayerLeaves);
    }
}

/// Closes the bar of a shell that is still fading out: there is one at a time.
fn close_covered_shell() {
    let shell = with(|window| match &mut window.stage.screen {
        Some(ScreenPlace::Shell(shell)) => Some((shell.app, shell.handle.take())),
        _ => None,
    });
    if let Some((app, Some(handle))) = shell.flatten() {
        drawn_page::close(handle, true);
        closed(app);
    }
}

/// Closes what a screen still had open when its fade was over.
pub fn end(screen: ScreenPlace) {
    match screen {
        ScreenPlace::Shell(shell) => {
            if let Some(handle) = shell.handle {
                drawn_page::close(handle, false);
                closed(shell.app);
            }
        }
        ScreenPlace::Page(_) => {}
        ScreenPlace::Player(_) => _ = ask(&Ask::PlayerIsGone),
    }
}

fn close_page(app: u64, handle: Option<u64>) {
    this_xbox::page_closes(app);
    set_over_shell(app, false);
    if let Some(handle) = handle {
        drawn_page::close(handle, true);
    }
    with(|window| {
        if let Some(page) = window.stage.page_mut() {
            page.handle = None;
        }
    });
    closed(app);
}

/// It is not on screen any more.
fn closed(app: u64) {
    ask(&Ask::Closed { page: app });
    kept_settings::page_closes(app);
}

// ---- Opening

/// Opens a page in its place, which is on screen.
fn open_page(app: u64) {
    let container = with(|window| {
        let page = window.stage.page().filter(|page| page.app == app)?;
        Some(page.clear())
    });
    let (handle, is_failed) = match container.flatten() {
        Some(Ok(container)) => match open_in(app, &container) {
            Some(opened) => opened,
            None => return,
        },
        Some(Err(error)) => {
            log::write(&format!("the window: no place for a page: {error}"));
            ask(&Ask::CannotDraw { page: Some(app) });
            return;
        }
        None => return,
    };
    with(|window| {
        if let Some(page) = window.stage.page_mut() {
            page.handle = Some(handle);
        }
    });
    ground::show();
    focus::page_opened(app, handle);
    if !is_failed {
        happen(Event::Opened { page: app });
    }
}

fn open_shell(app: u64) {
    let place = with(|window| Some(window.stage.shell()?.bar.clone())).flatten();
    let Some(place) = place else {
        return;
    };
    let Some((handle, _)) = open_in(app, &place) else {
        return;
    };
    with(|window| {
        if let Some(shell) = window.stage.shell_mut() {
            shell.handle = Some(handle);
        }
    });
}

/// The handle, and whether the page itself couldn't be drawn, which it says. None: not even that can be, and the host has to.
fn open_in(app: u64, container: &ContainerVisual) -> Option<(u64, bool)> {
    let opened = try_open_in(app, container);
    if opened.is_none() {
        ask(&Ask::CannotDraw { page: Some(app) });
    }
    opened
}

fn try_open_in(app: u64, container: &ContainerVisual) -> Option<(u64, bool)> {
    let attach = attach(app)?;
    let ground = with(|window| {
        let size = window.size;
        (window.compositor.clone(), size, window.assets.clone())
    });
    let (compositor, size, assets) = ground?;
    let ground = Ground {
        compositor,
        container: container.clone(),
        size: size.pixels(),
        scale: size.scale,
        assets: &assets,
    };
    let opened = open(app, &ground, attach)
        .inspect_err(|error| log::write(&format!("the window: nothing drawn: {error}")))
        .ok()?;
    if let Some(argb) = with(|window| window.highlight).flatten() {
        set_accent(opened.0, argb);
    }
    Some(opened)
}

/// What the page gets as it comes on screen: of this Xbox and the host, and of the way here.
fn attach(app: u64) -> Option<Box<Attach>> {
    let target = way(|way| way.target(app).cloned()).flatten()?;
    if matches!(target, Target::Title(_)) {
        player::outside::forget_saved_tracks();
    }
    let mut attach = kept_settings::attach(app, &target)?;
    let viewer = session::viewer();
    let visit = way(|way| way.visit(app, viewer.as_ref()))?;
    visit.complete(&mut attach);
    if let Some(session) = run::session_of(app) {
        let sessions = session::sessions();
        household::attach(
            &target,
            &mut attach,
            &session,
            &sessions,
            &session::device(),
        );
    }
    this_xbox::complete(&mut attach);
    if let Some(xbox) = &mut attach.on_this_xbox {
        xbox.connection = connection::shown();
    }
    Some(attach)
}

/// Retry: a page that couldn't be drawn opens again.
pub fn open_again(app: u64) {
    let page = with(|window| {
        let page = window.stage.page_mut()?;
        (page.app == app).then(|| page.handle.take())
    });
    let Some(handle) = page.flatten() else {
        return;
    };
    this_xbox::page_closes(app);
    if let Some(handle) = handle {
        drawn_page::close(handle, false);
    }
    closed(app);
    open_page(app);
    super::enter_again(app);
}

/// The host's Retry, when nothing at all could be drawn: whatever is not open on screen opens again.
pub fn open_all_again() {
    let missing = with(|window| {
        let shell = window.stage.shell();
        let shell = shell.filter(|shell| shell.handle.is_none());
        let page = window.stage.page().filter(|page| page.handle.is_none());
        (shell.map(|shell| shell.app), page.map(|page| page.app))
    });
    let Some((shell, page)) = missing else {
        return;
    };
    if let Some(shell) = shell {
        open_shell(shell);
    }
    if let Some(page) = page {
        open_page(page);
    }
    match page {
        Some(page) => super::enter_again(page),
        None => focus::take(Holder::Bar),
    }
}

// ---- What a page draws over the shell

/// The page on screen asks for its place over the shell's bar, or gives it back.
fn set_over_shell(app: u64, is_shown: bool) {
    let was_shown = with(|window| {
        let was_shown = window.focus.is_over_shell();
        window.focus.set_over_shell(false);
        was_shown
    });
    if was_shown == Some(true) {
        is_failure("over the shell", draw_over_shell(app, None));
        with(|window| {
            if let Some(shell) = window.stage.shell() {
                is_failure("over the shell", shell.clear_over());
            }
        });
    }
    if !is_shown {
        return;
    }
    let place = with(|window| window.over_shell(app)).flatten();
    let is_drawn = place.is_some_and(|place| {
        let drawn = place.and_then(|place| draw_over_shell(app, Some(place)));
        !is_failure("over the shell", drawn)
    });
    if is_drawn {
        with(|window| window.focus.set_over_shell(true));
    } else {
        tell(app, Told::OverShellFailed);
    }
}

impl super::Window {
    fn page_place(&self, app: u64) -> windows_core::Result<PagePlace> {
        let target = way(|way| way.target(app).cloned()).flatten();
        let has_gradient = target.as_ref().is_some_and(Target::has_gradient);
        PagePlace::new(&self.compositor, app, has_gradient, self.size)
    }

    /// A place over everything of the shell for the page under its bar, with its size in pixels.
    fn over_shell(&self, app: u64) -> Option<windows_core::Result<(ContainerVisual, (f32, f32))>> {
        let shell = self.stage.shell()?;
        shell.page.as_ref().filter(|page| page.app == app)?;
        let place = || {
            let root = self.compositor.CreateContainerVisual()?;
            to_host_units(&root, self.size.scale)?;
            shell.over.Children()?.InsertAtTop(&root)?;
            Ok((root, self.size.pixels()))
        };
        Some(place())
    }
}

/// The window has another size, or its pixels have.
pub fn resize(size: Size) {
    let handles = with(|window| {
        if window.size == size {
            return Vec::new();
        }
        window.size = size;
        is_failure("another size", window.stage.resize(size));
        window.stage.handles()
    });
    for handle in handles.unwrap_or_default() {
        _ = drawn_page::resize(handle, (size.width, size.height), size.scale);
    }
    let page = with(|window| {
        let is_over = window.focus.is_over_shell();
        window.stage.page().filter(|_| is_over).map(|page| page.app)
    });
    if let Some(page) = page.flatten() {
        set_over_shell(page, true);
    }
    ground::show();
}

/// Whether the request is one for the window itself, which it does then.
pub fn does(app: u64, request: &Request) -> bool {
    match request {
        Request::FocusPage => focus::of(app),
        Request::OpenAgain => open_again(app),
        Request::OverShell { shown } => set_over_shell(app, *shown),
        _ => return false,
    }
    true
}
