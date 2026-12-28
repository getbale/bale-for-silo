//! The UI Automation provider: how Narrator reads the page.
//!
//! A provider holds an id and looks it up in the newest [`Tree`] for every answer, on whichever thread UI Automation
//! asks; nothing here waits for the UI thread. A provider whose card is gone finds no node, and says so.
//!
//! The system's UI Automation library is loaded when first needed and only by name: a console without a function of
//! it runs the app all the same.
#![expect(
    non_upper_case_globals,
    reason = "patterns name the system's constants"
)]

use std::cell::OnceCell;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use windows::UI::Core::CoreWindow;
use windows::Win32::Foundation::E_ACCESSDENIED;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayDestroy, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_BOOL, VT_BSTR, VT_I4};
use windows::Win32::UI::Accessibility::{
    IInvokeProvider, IInvokeProvider_Impl, IRawElementProviderFragment,
    IRawElementProviderFragment_Impl, IRawElementProviderFragmentRoot,
    IRawElementProviderFragmentRoot_Impl, IRawElementProviderSimple,
    IRawElementProviderSimple_Impl, IValueProvider, IValueProvider_Impl, NavigateDirection,
    NavigateDirection_FirstChild, NavigateDirection_LastChild, NavigateDirection_NextSibling,
    NavigateDirection_Parent, NavigateDirection_PreviousSibling, ProviderOptions,
    ProviderOptions_ServerSideProvider, UIA_AutomationFocusChangedEventId,
    UIA_AutomationIdPropertyId, UIA_ButtonControlTypeId, UIA_CONTROLTYPE_ID,
    UIA_ControlTypePropertyId, UIA_E_ELEMENTNOTAVAILABLE, UIA_EVENT_ID, UIA_EditControlTypeId,
    UIA_HasKeyboardFocusPropertyId, UIA_InvokePatternId, UIA_IsContentElementPropertyId,
    UIA_IsControlElementPropertyId, UIA_IsEnabledPropertyId, UIA_IsKeyboardFocusablePropertyId,
    UIA_IsPasswordPropertyId, UIA_ListControlTypeId, UIA_ListItemControlTypeId,
    UIA_MenuItemControlTypeId, UIA_NamePropertyId, UIA_PATTERN_ID, UIA_PROPERTY_ID,
    UIA_PaneControlTypeId, UIA_TabItemControlTypeId, UIA_ToolBarControlTypeId, UIA_ValuePatternId,
    UiaAppendRuntimeId, UiaRect,
};
use windows_core::{
    BOOL, BSTR, HRESULT, IInspectable, IUnknown, IUnknownImpl, Interface, PCWSTR, Result,
    implement, s, w,
};

use super::home::{self, HomeView};
use super::system::UiThread;
use crate::access::{Place, ROOT, Role, Step, Tree};
use crate::log;

/// What UI Automation's threads share with the UI thread.
struct Shared {
    tree: Mutex<Tree>,
    ui: UiThread,
    root: OnceLock<Agile<IRawElementProviderFragmentRoot>>,
    host: Option<Agile<IRawElementProviderSimple>>,
}

/// An interface used from any thread.
struct Agile<T>(T);

// SAFETY: only made of the root provider, which is this module's own and free-threaded (COM's atomic count, and a
// mutex over all it reads), and of the window's host provider, which UI Automation itself calls from its threads.
unsafe impl<T> Send for Agile<T> {}
// SAFETY: as above.
unsafe impl<T> Sync for Agile<T> {}

thread_local! {
    /// Set once something asked for the provider: until then the page keeps no tree.
    static SHARED: OnceCell<Arc<Shared>> = const { OnceCell::new() };
}

fn shared() -> Option<Arc<Shared>> {
    SHARED.with(|shared| shared.get().cloned())
}

/// Whether the page should publish its tree.
pub fn wanted() -> bool {
    shared().is_some()
}

/// The page's provider, for the window's `AutomationProviderRequested`.
pub fn provider(window: &CoreWindow, ui: &UiThread) -> Result<IInspectable> {
    let shared = start(window, ui)?;
    shared.root()?.cast()
}

fn start(window: &CoreWindow, ui: &UiThread) -> Result<Arc<Shared>> {
    if let Some(shared) = shared() {
        return Ok(shared);
    }
    log::write("the UI Automation provider is asked for");
    let host = window
        .AutomationHostProvider()
        .and_then(|host| host.cast::<IRawElementProviderSimple>());
    if let Err(error) = &host {
        log::write(&format!("no host provider: {error}"));
    }
    let shared = Arc::new(Shared {
        tree: Mutex::default(),
        ui: ui.clone(),
        root: OnceLock::new(),
        host: host.ok().map(Agile),
    });
    let root: IRawElementProviderFragmentRoot = Root {
        shared: shared.clone(),
    }
    .into();
    let _ = shared.root.set(Agile(root));
    SHARED.with(|slot| {
        let _ = slot.set(shared.clone());
    });
    // Ask for the functions now, so the log says early if one is missing.
    api();
    home::with("narrator", |view| {
        view.publish();
        Ok(())
    });
    Ok(shared)
}

/// Replaces the tree, and tells UI Automation when focus is elsewhere.
pub fn publish(tree: Tree) {
    let Some(shared) = shared() else {
        return;
    };
    let focus = tree.focus;
    let before = std::mem::replace(&mut *shared.tree(), tree);
    if focus == before.focus {
        return;
    }
    let Some(api) = api() else {
        return;
    };
    // SAFETY: the functions are UI Automation's own, with its signatures; the provider lives through the call. The
    // tree is not locked, so a provider asked from inside the call can answer.
    let raised = unsafe {
        if !(api.listening)().as_bool() {
            return;
        }
        shared
            .fragment(focus)
            .and_then(|fragment| fragment.cast::<IRawElementProviderSimple>())
            .and_then(|simple| (api.raise)(simple.as_raw(), UIA_AutomationFocusChangedEventId).ok())
    };
    if let Err(error) = raised {
        log::write(&format!("focus event failed: {error}"));
    }
}

struct Api {
    raise: unsafe extern "system" fn(*mut c_void, UIA_EVENT_ID) -> HRESULT,
    listening: unsafe extern "system" fn() -> BOOL,
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        // SAFETY: the library stays loaded, and the two names have these documented signatures.
        unsafe {
            let library = LoadLibraryExW(
                w!("uiautomationcore.dll"),
                None,
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
            .inspect_err(|error| log::write(&format!("no UI Automation library: {error}")))
            .ok()?;
            let raise = GetProcAddress(library, s!("UiaRaiseAutomationEvent"));
            let listening = GetProcAddress(library, s!("UiaClientsAreListening"));
            let (Some(raise), Some(listening)) = (raise, listening) else {
                log::write("UI Automation lacks a function: no focus events");
                return None;
            };
            Some(Api {
                raise: std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    unsafe extern "system" fn(*mut c_void, UIA_EVENT_ID) -> HRESULT,
                >(raise),
                listening: std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    unsafe extern "system" fn() -> BOOL,
                >(listening),
            })
        }
    })
    .as_ref()
}

/// The answer of a provider whose thing is gone.
fn gone() -> windows_core::Error {
    windows_core::Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}

/// No error, and nothing: a null pointer to the caller.
fn nothing() -> windows_core::Error {
    windows_core::Error::empty()
}

impl Shared {
    fn tree(&self) -> MutexGuard<'_, Tree> {
        self.tree.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn root(&self) -> Result<IRawElementProviderFragmentRoot> {
        self.root
            .get()
            .map(|root| root.0.clone())
            .ok_or_else(nothing)
    }

    fn fragment(self: &Arc<Self>, id: u32) -> Result<IRawElementProviderFragment> {
        if id == ROOT {
            return self.root()?.cast();
        }
        Ok(Element {
            shared: self.clone(),
            id,
        }
        .into())
    }

    fn exists(&self, id: u32) -> Result<()> {
        self.tree().node(id).map(|_| ()).ok_or_else(gone)
    }

    fn property(&self, id: u32, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let tree = self.tree();
        let node = tree.node(id).ok_or_else(gone)?;
        Ok(match property {
            UIA_NamePropertyId => VARIANT::from(node.name.as_str()),
            UIA_AutomationIdPropertyId => VARIANT::from(format!("{:?}{id}", node.role).as_str()),
            UIA_ControlTypePropertyId => VARIANT::from(control_type(node.role).0),
            UIA_IsEnabledPropertyId
            | UIA_IsControlElementPropertyId
            | UIA_IsContentElementPropertyId => VARIANT::from(true),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(Place::of(id).is_some()),
            UIA_HasKeyboardFocusPropertyId => VARIANT::from(tree.focus == id),
            UIA_IsPasswordPropertyId => VARIANT::from(node.password),
            _ => VARIANT::default(),
        })
    }

    fn navigate(
        self: &Arc<Self>,
        id: u32,
        direction: NavigateDirection,
    ) -> Result<IRawElementProviderFragment> {
        let step = match direction {
            NavigateDirection_Parent => Step::Parent,
            NavigateDirection_NextSibling => Step::Next,
            NavigateDirection_PreviousSibling => Step::Previous,
            NavigateDirection_FirstChild => Step::First,
            NavigateDirection_LastChild => Step::Last,
            _ => return Err(nothing()),
        };
        self.exists(id)?;
        let found = self.tree().step(id, step);
        self.fragment(found.ok_or_else(nothing)?)
    }

    fn frame(&self, id: u32) -> Result<UiaRect> {
        let tree = self.tree();
        let frame = tree.node(id).ok_or_else(gone)?.frame;
        Ok(UiaRect {
            left: frame.left.into(),
            top: frame.top.into(),
            width: frame.width.into(),
            height: frame.height.into(),
        })
    }

    /// Moves focus to a thing on the UI thread, and then presses it if asked to.
    fn go_to(&self, id: u32, press: bool) -> Result<()> {
        self.exists(id)?;
        let place = Place::of(id).ok_or_else(nothing)?;
        self.ui.post(move || {
            home::with("narrator", |view| view.go_to(place, press));
        });
        Ok(())
    }
}

fn control_type(role: Role) -> UIA_CONTROLTYPE_ID {
    match role {
        Role::Page => UIA_PaneControlTypeId,
        Role::Bar => UIA_ToolBarControlTypeId,
        Role::Button => UIA_ButtonControlTypeId,
        Role::List => UIA_ListControlTypeId,
        Role::Item => UIA_ListItemControlTypeId,
        Role::Edit => UIA_EditControlTypeId,
        Role::Tab => UIA_TabItemControlTypeId,
        Role::MenuRow => UIA_MenuItemControlTypeId,
    }
}

#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IRawElementProviderFragmentRoot
)]
struct Root {
    shared: Arc<Shared>,
}

impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn GetPatternProvider(&self, _pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        Err(nothing())
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        self.shared.property(ROOT, property)
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        let host = self.shared.host.as_ref().map(|host| host.0.clone());
        host.ok_or_else(nothing)
    }
}

impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        self.shared.navigate(ROOT, direction)
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        // The window's.
        Ok(std::ptr::null_mut())
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        self.shared.frame(ROOT)
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        self.shared.root()
    }
}

impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let id = self.shared.tree().at(x as f32, y as f32);
        self.shared.fragment(id)
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let focus = self.shared.tree().focus;
        self.shared.exists(focus)?;
        self.shared.fragment(focus)
    }
}

#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IInvokeProvider,
    IValueProvider
)]
struct Element {
    shared: Arc<Shared>,
    id: u32,
}

impl IRawElementProviderSimple_Impl for Element_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        let role = self
            .shared
            .tree()
            .node(self.id)
            .map(|node| node.role)
            .ok_or_else(gone)?;
        let pressable = Place::of(self.id).is_some() && role != Role::Edit;
        match pattern {
            UIA_InvokePatternId if pressable => Ok(self.to_interface::<IInvokeProvider>().into()),
            UIA_ValuePatternId if role == Role::Edit => {
                Ok(self.to_interface::<IValueProvider>().into())
            }
            _ => Err(nothing()),
        }
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        self.shared.property(self.id, property)
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        Err(nothing())
    }
}

impl IRawElementProviderFragment_Impl for Element_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        self.shared.navigate(self.id, direction)
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        let id = [UiaAppendRuntimeId as i32, self.id as i32];
        // SAFETY: the array has room for the two 4-byte integers put in it; ownership passes to the caller only on success.
        unsafe {
            let array = SafeArrayCreateVector(VT_I4, 0, id.len() as u32);
            if array.is_null() {
                return Err(nothing());
            }
            for (index, value) in (0i32..).zip(&id) {
                if let Err(error) =
                    SafeArrayPutElement(array, &index, std::ptr::from_ref(value).cast())
                {
                    let _ = SafeArrayDestroy(array);
                    return Err(error);
                }
            }
            Ok(array)
        }
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        self.shared.frame(self.id)
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        self.shared.go_to(self.id, false)
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        self.shared.root()
    }
}

impl IInvokeProvider_Impl for Element_Impl {
    fn Invoke(&self) -> Result<()> {
        self.shared.go_to(self.id, true)
    }
}

impl IValueProvider_Impl for Element_Impl {
    fn SetValue(&self, value: &PCWSTR) -> Result<()> {
        self.shared.exists(self.id)?;
        let Some(Place::Field(field)) = Place::of(self.id) else {
            return Err(gone());
        };
        let text = if value.is_null() {
            String::new()
        } else {
            // SAFETY: UI Automation passes a string that ends in a zero.
            unsafe { value.to_string() }.map_err(|_| nothing())?
        };
        self.shared.ui.post(move || {
            home::with("narrator", |view| view.set_field(field, &text));
        });
        Ok(())
    }

    fn Value(&self) -> Result<BSTR> {
        let tree = self.shared.tree();
        let node = tree.node(self.id).ok_or_else(gone)?;
        if node.password {
            return Err(E_ACCESSDENIED.into());
        }
        Ok(BSTR::from(node.value.as_str()))
    }

    fn IsReadOnly(&self) -> Result<BOOL> {
        self.shared.exists(self.id).map(|()| false.into())
    }
}

/// What the provider says about one thing.
#[derive(Clone, Debug)]
pub struct Seen {
    pub depth: usize,
    pub control_type: i32,
    pub name: String,
    pub focused: bool,
    pub focusable: bool,
    pub password: bool,
    /// The Value pattern's answer, if there is the pattern.
    pub value: Option<std::result::Result<String, String>>,
    pub invokable: bool,
    pub frame: [f64; 4],
}

/// The tree as the provider's own interfaces tell it, and what a provider for nothing answers.
pub fn dump(ui: &UiThread) -> Result<(Vec<Seen>, i32)> {
    let shared = start(&CoreWindow::GetForCurrentThread()?, ui)?;
    home::with("narrator", |view: &mut HomeView| {
        view.publish();
        Ok(())
    });
    let root = shared.root()?;
    let mut seen = Vec::new();
    let mut waiting = vec![(0, root.cast::<IRawElementProviderFragment>()?)];
    while let Some((depth, fragment)) = waiting.pop() {
        seen.push(look(depth, &fragment)?);
        // SAFETY: calls on this module's own live providers.
        unsafe {
            // Siblings go under the children on the stack, so the list comes out in reading order.
            if depth > 0
                && let Ok(next) = fragment.Navigate(NavigateDirection_NextSibling)
            {
                waiting.push((depth, next));
            }
            if let Ok(child) = fragment.Navigate(NavigateDirection_FirstChild) {
                waiting.push((depth + 1, child));
            }
        }
    }
    let none = shared.fragment(u32::MAX)?;
    // SAFETY: as above.
    let answer = unsafe { none.BoundingRectangle() };
    Ok((seen, answer.err().map_or(0, |error| error.code().0)))
}

fn look(depth: usize, fragment: &IRawElementProviderFragment) -> Result<Seen> {
    let simple: IRawElementProviderSimple = fragment.cast()?;
    // SAFETY: calls on this module's own live providers; each variant is read as the type it says it holds.
    unsafe {
        let get = |property| simple.GetPropertyValue(property);
        let flag = |property| -> Result<bool> {
            let variant = get(property)?;
            let inner = &variant.Anonymous.Anonymous;
            Ok(inner.vt == VT_BOOL && inner.Anonymous.boolVal.as_bool())
        };
        let name = get(UIA_NamePropertyId)?;
        let inner = &name.Anonymous.Anonymous;
        let name = if inner.vt == VT_BSTR {
            inner.Anonymous.bstrVal.to_string()
        } else {
            String::new()
        };
        let kind = get(UIA_ControlTypePropertyId)?;
        let inner = &kind.Anonymous.Anonymous;
        let control_type = if inner.vt == VT_I4 {
            inner.Anonymous.lVal
        } else {
            0
        };
        let value = simple
            .GetPatternProvider(UIA_ValuePatternId)
            .and_then(|pattern| pattern.cast::<IValueProvider>())
            .ok()
            .map(|pattern| match pattern.Value() {
                Ok(value) => Ok(value.to_string()),
                Err(error) => Err(error.to_string()),
            });
        let frame = fragment.BoundingRectangle()?;
        Ok(Seen {
            depth,
            control_type,
            name,
            focused: flag(UIA_HasKeyboardFocusPropertyId)?,
            focusable: flag(UIA_IsKeyboardFocusablePropertyId)?,
            password: flag(UIA_IsPasswordPropertyId)?,
            value,
            invokable: simple.GetPatternProvider(UIA_InvokePatternId).is_ok(),
            frame: [frame.left, frame.top, frame.width, frame.height],
        })
    }
}
