//! The provider's own answers, for the test app.

use windows::Win32::System::Variant::{VT_BOOL, VT_BSTR};

use super::*;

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
pub fn dump(ui: &UiThread, drawer: Drawer) -> Result<(Vec<Seen>, i32)> {
    let shared = start(&CoreWindow::GetForCurrentThread()?, ui, drawer)?;
    (drawer.publish)();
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
