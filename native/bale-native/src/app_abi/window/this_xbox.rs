//! What the pages get of this Xbox ([`crate::console`]), and what they have made ready on it.

use std::cell::RefCell;

use bale_app::host::{Attach, DecodingMode, Request, Setting, SignInDevice, Told};
use bale_app::navigation::target::Target;
use bale_core::app_storage::{self, device};
use bale_core::av1_decoder::HomeTitle;
use bale_core::catalog::landing::Av1Title;
use ui::log;

use super::{guarded, now, run, session, way, with};
use crate::abi::app_abi::{tell, timers::Waiting};
use crate::console::rest::{self, Rest};
use crate::console::{self, Console};

// ---- What they get

/// What a server gets to know of it.
pub fn sign_in_device() -> Option<SignInDevice> {
    let console = console::here()?;
    let identity = console.identity();
    let identity = identity
        .inspect_err(|code| console.log(&format!("what a server gets to know: 0x{code:08X}")))
        .ok()?;
    let headers = identity.headers().into_iter();
    Some(SignInDevice {
        headers: headers
            .map(|(name, value)| (name.to_owned(), value))
            .collect(),
        name: identity.device_name,
        platform: identity.platform,
    })
}

/// Completes what the host said for a page that comes on screen. The TV can be another one since the last title's.
pub fn complete(attach: &mut Attach) {
    let Some(console) = console::here() else {
        return;
    };
    if let Some(playback) = &mut attach.playback {
        console.refresh_match(tell_display);
        playback.display = console.display_match();
    }
    if let Some(xbox) = &mut attach.on_this_xbox {
        let version = console.identity().ok().and_then(|app| app.client_version);
        xbox.app_version = version.unwrap_or_default();
        xbox.hardware_decoding = decoding_now();
    }
}

fn decoding_now() -> DecodingMode {
    if device::hardware_decoding(app_storage::here()) == device::HARDWARE_ABOVE_1080P {
        DecodingMode::Above1080p
    } else {
        DecodingMode::On
    }
}

/// The display wasn't known yet when the page came on screen. UI thread.
pub fn tell_display(console: &Console) {
    let page = with(|window| window.stage.page().map(|page| page.app)).flatten();
    if let Some(page) = page {
        let display = console.display_match();
        tell(page, Told::Display { display });
    }
}

// ---- What they ask for

/// Does what a page wants of this Xbox. False: it wants something else.
pub fn does(page: u64, is_on_screen: bool, is_current: bool, request: &Request) -> bool {
    match request {
        Request::PrepareAtRest { after_ms, av1 } => {
            if is_on_screen {
                prepare_at_rest(page, *after_ms, av1.clone());
            }
        }
        Request::WarmDecoder { content_id, file } => {
            warm_decoder(page, content_id, file.clone());
        }
        Request::SaveSetting {
            setting: Setting::HardwareDecoding,
            value,
        } => {
            let is_settings =
                way(|way| matches!(way.target(page), Some(Target::Settings))) == Some(true);
            if is_settings && is_current && session::open().is_some() {
                keep_decoding(page, value.as_deref().unwrap_or_default());
            }
        }
        _ => return false,
    }
    true
}

/// A page whose AV1 version the viewer may play has rav1g made ready while they read it.
fn warm_decoder(page: u64, content_id: &str, file: Option<String>) {
    let Some(console) = console::here().filter(|console| !console.is_rav1g_warm()) else {
        return;
    };
    let title = run::with(page, |page| page.handed_title(content_id).cloned()).flatten();
    if let Some(title) = title {
        console.warm_rav1g_for_title(title.versions().to_vec(), file);
    }
}

fn keep_decoding(page: u64, mode: &str) {
    let stores = app_storage::here();
    let kept = device::set_hardware_decoding(stores, mode);
    if let Some(console) = console::here() {
        match &kept {
            Ok(()) => console.refresh_match(tell_display),
            Err(error) => {
                let code = error.0;
                console.log(&format!("Settings: keep hardware_decoding: 0x{code:08X}"));
            }
        }
    }
    let told = Told::SettingKept {
        setting: Setting::HardwareDecoding,
        is_kept: kept.is_ok(),
        value: Some(device::hardware_decoding(stores).to_owned()),
    };
    tell(page, told);
}

// ---- Home at rest

/// What Home wants once it rests. The page on screen has it, one at a time.
struct Resting {
    page: u64,
    rest: Rest,
    av1: Option<Av1Title>,
    timer: Waiting,
}

thread_local! {
    static RESTING: RefCell<Option<Resting>> = const { RefCell::new(None) };
}

/// Once Home rests, the programs that AV1 and the tone map run on the graphics chip are made ahead of the film that will need
/// them. A button counts wherever it was pressed, also in the shell's bar.
fn prepare_at_rest(page: u64, after_ms: u64, av1: Option<Av1Title>) {
    let has_work = |console: &Console| !console.is_rav1g_warm() || console.wants_shaders();
    if !console::here().is_some_and(has_work) {
        return;
    }
    let timer = match Waiting::new(|| _ = guarded("a page at rest", look)) {
        Ok(timer) => timer,
        Err(error) => {
            log::write(&format!("a page at rest: no timer: {error}"));
            return;
        }
    };
    let since_ms = now();
    let rest = Rest { since_ms, after_ms };
    RESTING.set(Some(Resting {
        page,
        rest,
        av1,
        timer,
    }));
    wait();
}

/// Looks again a little later.
fn wait() {
    RESTING.with_borrow_mut(|resting| {
        let started = resting.as_mut().map(|resting| {
            let ticket = resting.timer.ticket + 1;
            resting.timer.start(ticket, rest::LOOKS_EVERY)
        });
        if let Some(Err(error)) = started {
            log::write(&format!("a page at rest: {error}"));
            *resting = None;
        }
    });
}

fn look() {
    let is_reached = RESTING.with_borrow(|resting| {
        let rest = resting.as_ref()?.rest;
        Some(rest.is_reached(now(), rest::last_press()))
    });
    match is_reached {
        Some(true) => {}
        Some(false) => return wait(),
        None => return,
    }
    let Some(resting) = RESTING.take() else {
        return;
    };
    if let Some(console) = console::here() {
        let title = resting.av1.map(|title| HomeTitle {
            resolution: title.resolution,
            hdr: title.hdr,
        });
        console.warm_rav1g_for_home(title);
        console.prepare_shaders();
    }
}

/// The page is not on screen any more, and nothing is made for it.
pub fn page_closes(page: u64) {
    RESTING.with_borrow_mut(|resting| drop(resting.take_if(|resting| resting.page == page)));
}
