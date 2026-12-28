//! The app's view: window, input and life cycle around the Home page.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Instant;

use bale_ui::input::{Action, HoldGate};
use bale_ui::log;
use bale_ui::win::entry;
use bale_ui::win::home::{self, HomeView};
use bale_ui::win::narrator;
use bale_ui::win::{UiThread, ms_since_process_start, sample};
use windows::ApplicationModel::Activation::IActivatedEventArgs;
use windows::ApplicationModel::Core::{
    CoreApplication, CoreApplicationView, IFrameworkView, IFrameworkView_Impl,
    IFrameworkViewSource, IFrameworkViewSource_Impl,
};
use windows::ApplicationModel::SuspendingEventArgs;
use windows::Foundation::{EventHandler, TypedEventHandler};
use windows::Storage::ApplicationData;
use windows::UI::Composition::{CompositionTarget, Compositor};
use windows::UI::Core::{
    AutomationProviderRequestedEventArgs, BackRequestedEventArgs, CoreProcessEventsOption,
    CoreWindow, CoreWindowActivationState, KeyEventArgs, SystemNavigationManager,
    WindowActivatedEventArgs,
};
use windows::UI::ViewManagement::{
    ApplicationView, ApplicationViewBoundsMode, ApplicationViewScaling,
};
use windows_core::{HSTRING, Ref, Result, implement};

/// `Windows.System.VirtualKey` has no name for it.
#[cfg(feature = "debug-server")]
const MEDIA_PLAY_PAUSE: i32 = 179;

/// UI-thread state outside the page.
#[derive(Default)]
struct Input {
    gate: HoldGate,
    /// UI-thread milliseconds of each key that did something.
    times: Vec<f32>,
    /// Kept for the life of the window: dropping it removes the visuals.
    target: Option<CompositionTarget>,
}

thread_local! {
    static INPUT: RefCell<Input> = RefCell::default();
}

/// Handles a key: the window's events and the debug server's commands both come here.
pub fn key(key: i32, repeat: bool) -> bool {
    let started = Instant::now();
    let changed = match entry::key(key, repeat) {
        entry::Key::Taken => return true,
        entry::Key::Edited => home::with("text", HomeView::show_fields).is_some(),
        entry::Key::NotText => {
            let Some(action) = Action::from_key(key) else {
                return false;
            };
            let now = ms_since_process_start() as u64;
            INPUT.with_borrow_mut(|input| input.gate.accept(action, repeat, now))
                && home::with("key", |view| view.input(action)) == Some(true)
        }
    };
    if changed {
        let ms = started.elapsed().as_secs_f32() * 1000.0;
        INPUT.with_borrow_mut(|input| input.times.push(ms));
    }
    true
}

/// UI-thread milliseconds of the keys so far.
#[cfg(feature = "debug-server")]
pub fn key_times() -> Vec<f32> {
    INPUT.with_borrow(|input| input.times.clone())
}

static MAIN_MS: OnceLock<f64> = OnceLock::new();

/// When the app's own code began, in milliseconds since the process was created.
#[cfg(feature = "debug-server")]
pub fn main_ms() -> Option<f64> {
    MAIN_MS.get().copied()
}

pub fn run() -> Result<()> {
    MAIN_MS.get_or_init(ms_since_process_start);
    let source: IFrameworkViewSource = Source.into();
    CoreApplication::Run(&source)
}

#[implement(IFrameworkViewSource)]
struct Source;

impl IFrameworkViewSource_Impl for Source_Impl {
    fn CreateView(&self) -> Result<IFrameworkView> {
        Ok(View.into())
    }
}

#[implement(IFrameworkView)]
struct View;

impl IFrameworkView_Impl for View_Impl {
    fn Initialize(&self, view: Ref<CoreApplicationView>) -> Result<()> {
        match ApplicationData::Current()?.LocalFolder()?.Path() {
            Ok(folder) => {
                let path = PathBuf::from(folder.to_os_string()).join("bale-ui-test.log");
                if let Err(error) = log::open(&path) {
                    log::write(&format!("no log file: {error}"));
                }
            }
            Err(error) => log::write(&format!("no local folder: {error}")),
        }
        // A scale of 1: the page does its own scaling from 960 x 540, in whole pixels.
        let scaling = ApplicationViewScaling::TrySetDisableLayoutScaling(true);
        log::write(&format!("layout scaling off: {scaling:?}"));
        view.ok()?
            .Activated(&TypedEventHandler::<_, IActivatedEventArgs>::new(
                |view: Ref<CoreApplicationView>, _| view.ok()?.CoreWindow()?.Activate(),
            ))?;
        Ok(())
    }

    fn SetWindow(&self, window: Ref<CoreWindow>) -> Result<()> {
        let window = window.ok()?;
        // The whole screen: the page keeps its own safe margins.
        let mode = ApplicationView::GetForCurrentView()?
            .SetDesiredBoundsMode(ApplicationViewBoundsMode::UseCoreWindow);
        log::write(&format!("whole screen: {mode:?}"));
        window.KeyDown(&TypedEventHandler::new(|_, args: Ref<KeyEventArgs>| {
            let args = args.ok()?;
            #[cfg(feature = "debug-server")]
            if args.VirtualKey()?.0 == MEDIA_PLAY_PAUSE && !args.KeyStatus()?.WasKeyDown {
                crate::film::play_pause_key();
                return args.SetHandled(true);
            }
            if key(args.VirtualKey()?.0, args.KeyStatus()?.WasKeyDown) {
                args.SetHandled(true)?;
            }
            Ok(())
        }))?;
        window.SizeChanged(&TypedEventHandler::new(|window: Ref<CoreWindow>, _| {
            let size = size(window.ok()?)?;
            log::write(&format!("window: {size:?}"));
            home::with("resize", |view| view.resize(size));
            #[cfg(feature = "debug-server")]
            crate::film::resize(size);
            Ok(())
        }))?;
        window.Activated(&TypedEventHandler::new(
            |_, args: Ref<WindowActivatedEventArgs>| {
                let state = args.ok()?.WindowActivationState()?;
                entry::window_active(state != CoreWindowActivationState::Deactivated);
                Ok(())
            },
        ))?;
        let ui = UiThread::current()?;
        window.AutomationProviderRequested(&TypedEventHandler::new(
            move |window: Ref<CoreWindow>, args: Ref<AutomationProviderRequestedEventArgs>| {
                let args = args.ok()?;
                args.SetAutomationProvider(&narrator::provider(
                    window.ok()?,
                    &ui,
                    home::NARRATOR,
                )?)?;
                args.SetHandled(true)
            },
        ))?;
        // B also arrives as a key, which the page handles. Unhandled, this would close the app.
        SystemNavigationManager::GetForCurrentView()?.BackRequested(&EventHandler::new(
            |_, args: Ref<BackRequestedEventArgs>| args.ok()?.SetHandled(true),
        ))?;
        Ok(())
    }

    fn Load(&self, _entry: &HSTRING) -> Result<()> {
        Ok(())
    }

    fn Run(&self) -> Result<()> {
        let window = CoreWindow::GetForCurrentThread()?;
        let started = start(&window);
        if let Err(error) = &started {
            log::write(&format!("no page: {error}"));
        }
        window.Activate()?;
        // With no page the app still runs, so the debug server can say why.
        window
            .Dispatcher()?
            .ProcessEvents(CoreProcessEventsOption::ProcessUntilQuit)?;
        log::write("the window's loop ended");
        // This thread's values (the page, its devices) must not be destroyed while the process unloads.
        bale_ui::win::end_process(0)
    }

    fn Uninitialize(&self) -> Result<()> {
        Ok(())
    }
}

/// The window's size. With layout scaling off, its units are physical pixels.
fn size(window: &CoreWindow) -> Result<(f32, f32)> {
    let bounds = window.Bounds()?;
    Ok((bounds.Width.round(), bounds.Height.round()))
}

fn start(window: &CoreWindow) -> Result<()> {
    let ui = UiThread::current()?;
    #[cfg(feature = "debug-server")]
    crate::debug::start(ui.clone());
    let exe = std::env::current_exe()
        .map_err(|error| windows_core::Error::new(windows_core::HRESULT(-1), error.to_string()))?;
    let package = exe.parent().map(PathBuf::from).unwrap_or_default();
    let compositor = Compositor::new()?;
    let root = compositor.CreateContainerVisual()?;
    let target = compositor.CreateTargetForCurrentView()?;
    target.SetRoot(&root)?;
    INPUT.with_borrow_mut(|input| input.target = Some(target));
    let size = size(window)?;
    log::write(&format!("window: {size:?}"));
    let fonts = package.join("Assets").join("Fonts");
    // A film lies under the page.
    #[cfg(feature = "debug-server")]
    let root = crate::film::stage::install(&compositor, &root, size, fonts.clone(), ui.clone())?;
    let view = HomeView::new(
        &compositor,
        &root,
        size,
        &fonts,
        ui.clone(),
        sample::home(&package.join("Assets").join("Pictures"), true),
    )?;
    home::install(view);

    // These may arrive on the UI thread itself.
    let on_ui = ui.clone();
    CoreApplication::Suspending(&EventHandler::new(
        move |_, args: Ref<SuspendingEventArgs>| {
            let deferral = args.ok()?.SuspendingOperation()?.GetDeferral()?;
            let trim = move || {
                log::write("suspending");
                home::with("trim", |view| {
                    view.trim();
                    Ok(())
                });
                log::write(&format!("suspended: {:?}", deferral.Complete()));
            };
            #[cfg(feature = "debug-server")]
            {
                // Closing a film waits for the UI thread, so it needs another one.
                let ui = on_ui.clone();
                std::thread::spawn(move || {
                    if let Err(error) = crate::film::close(&ui) {
                        log::write(&format!("suspending: {error}"));
                    }
                    ui.post(trim);
                });
            }
            #[cfg(not(feature = "debug-server"))]
            on_ui.post(trim);
            Ok(())
        },
    ))?;
    CoreApplication::Resuming(&EventHandler::new(move |_, _| {
        ui.post(|| {
            log::write("resuming");
            home::with("resume", |view| {
                view.check_device();
                Ok(())
            });
        });
        Ok(())
    }))?;
    Ok(())
}
