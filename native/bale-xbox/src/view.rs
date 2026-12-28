//! The view that the system gives the program: its window, its keys and its life, in the order in which they begin. What the
//! app in C# does at its start (App.xaml.cs) happens here, in the same order.

use std::cell::Cell;

use bale_app::coming_back::Event as SystemEvent;
use bale_native::program::{console, window as pages};
use windows::ApplicationModel::Activation::IActivatedEventArgs;
use windows::ApplicationModel::Core::{
    CoreApplication, CoreApplicationView, IFrameworkView, IFrameworkView_Impl,
    IFrameworkViewSource, IFrameworkViewSource_Impl,
};
use windows::ApplicationModel::Package;
use windows::Foundation::{EventHandler, TypedEventHandler};
use windows::System::Profile::AnalyticsInfo;
use windows::UI::Core::{
    AutomationProviderRequestedEventArgs, BackRequestedEventArgs, CoreProcessEventsOption,
    CoreWindow, CoreWindowActivationState, KeyEventArgs, SystemNavigationManager,
    VisibilityChangedEventArgs, WindowActivatedEventArgs,
};
use windows::UI::ViewManagement::{
    ApplicationView, ApplicationViewBoundsMode, ApplicationViewScaling,
};
use windows_core::{HSTRING, Ref, Result, implement};

use crate::{failure, keys, leaving, log, narrator, thread, window};

/// FFmpegInteropX's, whose libraries the package has.
const WRAPPER: &str = env!("BALE_WRAPPER_VERSION");
const XBOX: &str = "Windows.Xbox";

thread_local! {
    /// The window is there, with everything that hears of it.
    static HAS_BEGUN: Cell<bool> = const { Cell::new(false) };
}

/// Until the program ends.
pub fn run() -> Result<()> {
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
        log::write("start: the view");
        // It says itself when this thread has no queue yet: SetWindow asks again.
        log::or_say("start: the window's thread", thread::is_this_one());
        // One unit of the window is one pixel: the drawing does its own scaling, to the units that the app in C# has.
        let is_off = ApplicationViewScaling::TrySetDisableLayoutScaling(true);
        log::write(&format!("start: layout scaling off: {}", said(is_off)));
        leaving::listen()?;
        view.ok()?
            .Activated(&TypedEventHandler::<_, IActivatedEventArgs>::new(|_, _| {
                thread::guarded("activated", activated);
                Ok(())
            }))?;
        Ok(())
    }

    fn SetWindow(&self, window: Ref<CoreWindow>) -> Result<()> {
        log::write("start: the window");
        thread::is_this_one()?;
        listen(window.ok()?)
    }

    fn Load(&self, _entry: &HSTRING) -> Result<()> {
        Ok(())
    }

    fn Run(&self) -> Result<()> {
        let window = CoreWindow::GetForCurrentThread()?;
        thread::guarded("start", || launched(&window));
        log::write("start: done");
        window
            .Dispatcher()?
            .ProcessEvents(CoreProcessEventsOption::ProcessUntilQuit)?;
        log::write("the window's loop ended");
        // This thread's values (the pages, their devices) must not be destroyed while the process unloads.
        ui::win::end_process(0)
    }

    fn Uninitialize(&self) -> Result<()> {
        Ok(())
    }
}

/// `true`, `false`, or why it isn't known.
fn said(answer: Result<bool>) -> String {
    match answer {
        Ok(is_so) => is_so.to_string(),
        Err(error) => format!("hr=0x{:08X}", error.code().0),
    }
}

// ---- The start

fn launched(core: &CoreWindow) {
    let family = AnalyticsInfo::VersionInfo().and_then(|info| info.DeviceFamily());
    let family = family.unwrap_or_default().to_string();
    let version = Package::Current().and_then(|package| package.Id()?.Version());
    let build = version.map_or(0, |version| version.Build);
    log::write(&format!("Launched {build} on {family}"));
    // Before anything asks what this console is; it logs whether it decodes video in software.
    if !HAS_BEGUN.get() {
        let begun = console::begin(WRAPPER.to_owned());
        if let Err(hr) = begun {
            log::failed_with("this console", hr);
        }
        if family == XBOX {
            use_whole_screen();
        }
        match window::Window::create(core) {
            Ok(()) => {
                HAS_BEGUN.set(true);
                #[cfg(feature = "debug-probes")]
                if let Err(hr) = bale_native::program::debug::start() {
                    log::failed_with("the debug server", hr);
                }
            }
            Err(error) => log::failed("start: the place for the drawing", &error),
        }
    }
    window::start();
    log::or_say("start: the window in front", core.Activate());
    let is_visible = core.Visible().unwrap_or(true);
    pages::system(SystemEvent::Visible { is_visible });
    // The HDMI modes belong to the view, so they are read once the window is active.
    console::launched();
}

/// Draws edge to edge so that artwork reaches the TV's edges; the pages keep text inside the safe area themselves.
fn use_whole_screen() {
    let mode = ApplicationView::GetForCurrentView()
        .and_then(|view| view.SetDesiredBoundsMode(ApplicationViewBoundsMode::UseCoreWindow));
    log::write(&format!("start: whole screen: {}", said(mode)));
}

/// The viewer started Bale: also while it runs. The first time is [`View`]'s own to carry out, right after this.
fn activated() {
    log::write("activated");
    if HAS_BEGUN.get()
        && let Some(core) = log::or_say("activated", CoreWindow::GetForCurrentThread())
    {
        launched(&core);
    }
}

// ---- What the window hears

fn listen(core: &CoreWindow) -> Result<()> {
    core.KeyDown(&TypedEventHandler::new(|_, args: Ref<KeyEventArgs>| {
        keys::key(args.ok()?, true)
    }))?;
    core.KeyUp(&TypedEventHandler::new(|_, args: Ref<KeyEventArgs>| {
        keys::key(args.ok()?, false)
    }))?;
    SystemNavigationManager::GetForCurrentView()?.BackRequested(&EventHandler::new(
        |_, args: Ref<BackRequestedEventArgs>| {
            // Unhandled, the system would close the program at its root.
            args.ok()?.SetHandled(true)?;
            keys::system_back();
            Ok(())
        },
    ))?;
    core.AutomationProviderRequested(&TypedEventHandler::new(
        |core: Ref<CoreWindow>, args: Ref<AutomationProviderRequestedEventArgs>| {
            let args = args.ok()?;
            args.SetAutomationProvider(&narrator::provider(core.ok()?)?)?;
            args.SetHandled(true)
        },
    ))?;
    core.SizeChanged(&TypedEventHandler::new(|_, _| {
        thread::guarded("the window's size", window::resized);
        Ok(())
    }))?;
    core.VisibilityChanged(&TypedEventHandler::new(
        |_, args: Ref<VisibilityChangedEventArgs>| {
            let is_visible = args.ok()?.Visible()?;
            log::write(&format!("visible: {is_visible}"));
            thread::guarded("visible", || {
                pages::system(SystemEvent::Visible { is_visible })
            });
            Ok(())
        },
    ))?;
    core.Activated(&TypedEventHandler::new(
        |_, args: Ref<WindowActivatedEventArgs>| {
            let state = args.ok()?.WindowActivationState()?;
            let is_active = state != CoreWindowActivationState::Deactivated;
            thread::guarded("the window in front", || {
                ui::win::entry::window_active(is_active);
                if is_active {
                    failure::update();
                }
            });
            Ok(())
        },
    ))?;
    Ok(())
}
