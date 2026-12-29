//! The UI Automation provider: how Narrator reads what is drawn. Whoever draws it publishes a [`Tree`], and says what can be done
//! with the things in it ([`Drawer`]).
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
use std::mem::ManuallyDrop;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use windows::UI::Core::CoreWindow;
use windows::Win32::Foundation::E_ACCESSDENIED;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayDestroy, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::{
    Assertive, IInvokeProvider, IInvokeProvider_Impl, IRawElementProviderFragment,
    IRawElementProviderFragment_Impl, IRawElementProviderFragmentRoot,
    IRawElementProviderFragmentRoot_Impl, IRawElementProviderSimple,
    IRawElementProviderSimple_Impl, ISelectionItemProvider, ISelectionItemProvider_Impl,
    IValueProvider, IValueProvider_Impl, NavigateDirection, NavigateDirection_FirstChild,
    NavigateDirection_LastChild, NavigateDirection_NextSibling, NavigateDirection_Parent,
    NavigateDirection_PreviousSibling, Off, Polite, ProviderOptions,
    ProviderOptions_ServerSideProvider, UIA_AutomationFocusChangedEventId,
    UIA_AutomationIdPropertyId, UIA_AutomationPropertyChangedEventId, UIA_ButtonControlTypeId,
    UIA_CONTROLTYPE_ID, UIA_ClassNamePropertyId, UIA_ControlTypePropertyId,
    UIA_E_ELEMENTNOTAVAILABLE, UIA_E_ELEMENTNOTENABLED, UIA_EVENT_ID, UIA_EditControlTypeId,
    UIA_GroupControlTypeId, UIA_HasKeyboardFocusPropertyId, UIA_InvokePatternId,
    UIA_IsContentElementPropertyId, UIA_IsControlElementPropertyId, UIA_IsEnabledPropertyId,
    UIA_IsKeyboardFocusablePropertyId, UIA_IsPasswordPropertyId, UIA_ListControlTypeId,
    UIA_ListItemControlTypeId, UIA_LiveRegionChangedEventId, UIA_LiveSettingPropertyId,
    UIA_MenuItemControlTypeId, UIA_NamePropertyId, UIA_PATTERN_ID, UIA_PROPERTY_ID,
    UIA_PaneControlTypeId, UIA_PositionInSetPropertyId, UIA_SelectionItemPatternId,
    UIA_SizeOfSetPropertyId, UIA_TabItemControlTypeId, UIA_TextControlTypeId,
    UIA_ToolBarControlTypeId, UIA_ValuePatternId, UIA_ValueValuePropertyId, UiaAppendRuntimeId,
    UiaRect,
};
use windows_core::{
    BOOL, BSTR, HRESULT, IInspectable, IUnknown, IUnknownImpl, Interface, PCWSTR, Result,
    implement, s, w,
};

#[cfg(feature = "debug-probes")]
mod dump;
#[cfg(feature = "debug-probes")]
pub use dump::{Seen, dump};

use super::system::UiThread;
use crate::access::{ROOT, Role, Step, Tree};
use crate::log;

/// Whoever draws what is read. Nothing of it is asked before something reads.
#[derive(Clone, Copy)]
pub struct Drawer {
    /// Publishes the tree as it is now, and each one from now on. UI thread, as everything but the two questions.
    pub publish: fn(),
    /// Whether the focus can go to the thing with this id.
    pub can_focus: fn(u32) -> bool,
    /// Whether it can be pressed.
    pub can_press: fn(u32) -> bool,
    /// Moves the focus to it, and then presses it if asked to.
    pub go_to: fn(u32, bool),
    /// Replaces the text of a field.
    pub set_text: fn(u32, &str),
}

/// What UI Automation's threads share with the UI thread.
struct Shared {
    drawer: Drawer,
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
pub fn provider(window: &CoreWindow, ui: &UiThread, drawer: Drawer) -> Result<IInspectable> {
    let shared = start(window, ui, drawer)?;
    shared.root()?.cast()
}

fn start(window: &CoreWindow, ui: &UiThread, drawer: Drawer) -> Result<Arc<Shared>> {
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
        drawer,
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
    (drawer.publish)();
    Ok(shared)
}

/// What a screen reader hears of a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The focus is on the thing with this id.
    Focus(u32),
    /// The text of a field is another one.
    Text {
        id: u32,
        before: String,
        after: String,
    },
    /// What says something by itself ([`Node::live`](crate::access::Node::live)) says this now.
    Live(u32),
}

/// Replaces the tree, and tells UI Automation when focus is elsewhere.
pub fn publish(tree: Tree) {
    let focus = tree.focus;
    let Some(before) = replace(tree) else {
        return;
    };
    if focus != before.focus {
        tell(&[Event::Focus(focus)]);
    }
}

/// The tree from now on. Gives the one before; None: nobody reads.
pub fn replace(tree: Tree) -> Option<Tree> {
    Some(std::mem::replace(&mut *shared()?.tree(), tree))
}

/// Tells UI Automation what happened, in the tree as it is now.
pub fn tell(events: &[Event]) {
    let (Some(shared), Some(api)) = (shared(), api()) else {
        return;
    };
    // SAFETY: UI Automation's own function, with its signature.
    if events.is_empty() || !unsafe { (api.listening)() }.as_bool() {
        return;
    }
    for event in events {
        if let Err(error) = shared.raise(api, event) {
            log::write(&format!("a Narrator event failed: {error}"));
        }
    }
}

type Raise = unsafe extern "system" fn(*mut c_void, UIA_EVENT_ID) -> HRESULT;
/// The caller keeps both values, which go by reference on x64.
type RaiseChanged = unsafe extern "system" fn(
    *mut c_void,
    UIA_PROPERTY_ID,
    ManuallyDrop<VARIANT>,
    ManuallyDrop<VARIANT>,
) -> HRESULT;

struct Api {
    raise: Raise,
    raise_changed: Option<RaiseChanged>,
    listening: unsafe extern "system" fn() -> BOOL,
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        // SAFETY: the library stays loaded, and the names have these documented signatures.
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
            let raise_changed =
                GetProcAddress(library, s!("UiaRaiseAutomationPropertyChangedEvent"));
            Some(Api {
                raise: std::mem::transmute::<unsafe extern "system" fn() -> isize, Raise>(raise),
                raise_changed: raise_changed.map(|raise| {
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, RaiseChanged>(raise)
                }),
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

/// A field that takes no text now.
const UIA_E_ELEMENTNOTENABLED_ERROR: HRESULT = HRESULT(UIA_E_ELEMENTNOTENABLED as i32);

/// No error, and nothing: a null pointer to the caller.
fn nothing() -> windows_core::Error {
    windows_core::Error::empty()
}

impl Shared {
    /// The tree is not locked, so a provider asked from inside the call can answer.
    fn raise(self: &Arc<Self>, api: &Api, event: &Event) -> Result<()> {
        let (id, kind) = match event {
            Event::Focus(id) => (*id, UIA_AutomationFocusChangedEventId),
            Event::Live(id) => (*id, UIA_LiveRegionChangedEventId),
            Event::Text { id, .. } => (*id, UIA_AutomationPropertyChangedEventId),
        };
        let provider: IRawElementProviderSimple = self.fragment(id)?.cast()?;
        if let Event::Text { before, after, .. } = event {
            let Some(raise) = api.raise_changed else {
                return Ok(());
            };
            let [before, after] = [before, after].map(|text| VARIANT::from(text.as_str()));
            // SAFETY: UI Automation's own function, with its signature. The provider and both values live through the call: the
            // copies are never dropped, and it keeps none of them.
            return unsafe {
                raise(
                    provider.as_raw(),
                    UIA_ValueValuePropertyId,
                    ManuallyDrop::new(std::ptr::read(&raw const before)),
                    ManuallyDrop::new(std::ptr::read(&raw const after)),
                )
            }
            .ok();
        }
        // SAFETY: as above.
        unsafe { (api.raise)(provider.as_raw(), kind) }.ok()
    }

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
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from((self.drawer.can_focus)(id)),
            UIA_ClassNamePropertyId if !node.class.is_empty() => VARIANT::from(node.class),
            UIA_LiveSettingPropertyId => VARIANT::from(match node.live {
                None => Off.0,
                Some(false) => Polite.0,
                Some(true) => Assertive.0,
            }),
            UIA_HasKeyboardFocusPropertyId => VARIANT::from(tree.focus == id),
            UIA_IsPasswordPropertyId => VARIANT::from(node.password),
            // Without these a screen reader counts what is there itself.
            UIA_PositionInSetPropertyId => count(node.place.map(|(place, _)| place)),
            UIA_SizeOfSetPropertyId => count(node.place.map(|(_, of)| of)),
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

    fn go_to(&self, id: u32, press: bool) -> Result<()> {
        self.exists(id)?;
        if !(self.drawer.can_focus)(id) {
            return Err(nothing());
        }
        let go_to = self.drawer.go_to;
        self.ui.post(move || go_to(id, press));
        Ok(())
    }
}

fn count(number: Option<usize>) -> VARIANT {
    let number = number.and_then(|number| i32::try_from(number).ok());
    number.map_or_else(VARIANT::default, VARIANT::from)
}

fn control_type(role: Role) -> UIA_CONTROLTYPE_ID {
    match role {
        Role::Page => UIA_PaneControlTypeId,
        Role::Bar => UIA_ToolBarControlTypeId,
        Role::Group => UIA_GroupControlTypeId,
        Role::Text => UIA_TextControlTypeId,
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
    ISelectionItemProvider,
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
        let pressable = role != Role::Edit && (self.shared.drawer.can_press)(self.id);
        match pattern {
            UIA_InvokePatternId if pressable => Ok(self.to_interface::<IInvokeProvider>().into()),
            UIA_SelectionItemPatternId if role == Role::Tab => {
                Ok(self.to_interface::<ISelectionItemProvider>().into())
            }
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

/// It says which tab is the current one. Another is picked with the keys.
impl ISelectionItemProvider_Impl for Element_Impl {
    fn Select(&self) -> Result<()> {
        Ok(())
    }

    fn AddToSelection(&self) -> Result<()> {
        Ok(())
    }

    fn RemoveFromSelection(&self) -> Result<()> {
        Ok(())
    }

    fn IsSelected(&self) -> Result<BOOL> {
        let tree = self.shared.tree();
        let node = tree.node(self.id).ok_or_else(gone)?;
        Ok(node.selected.into())
    }

    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        let parent = self.shared.tree().step(self.id, Step::Parent);
        self.shared.fragment(parent.ok_or_else(gone)?)?.cast()
    }
}

impl IValueProvider_Impl for Element_Impl {
    fn SetValue(&self, value: &PCWSTR) -> Result<()> {
        self.shared.exists(self.id)?;
        if self.IsReadOnly()?.as_bool() {
            return Err(UIA_E_ELEMENTNOTENABLED_ERROR.into());
        }
        let text = if value.is_null() {
            String::new()
        } else {
            // SAFETY: UI Automation passes a string that ends in a zero.
            unsafe { value.to_string() }.map_err(|_| nothing())?
        };
        let (set_text, id) = (self.shared.drawer.set_text, self.id);
        self.shared.ui.post(move || set_text(id, &text));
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
        let tree = self.shared.tree();
        let node = tree.node(self.id).ok_or_else(gone)?;
        Ok(node.read_only.into())
    }
}
