using Bale.Core.Native;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox.Services;

/// <summary>
/// While something over the pages has the keys, the element of all that is drawn has XAML's focus, and nothing else can take it
/// (PagesWindow.Focus.cs). What had it before, in the player, gets it back.
/// </summary>
internal static unsafe partial class OverlayLayer
{
    private static Control? _hadFocus;

    /// <summary>Something over the pages has the focus.</summary>
    internal static bool HoldsFocus { get; private set; }

    /// <summary>Something over the page has the keys, or is about to.</summary>
    internal static bool IsOpen => Ask(OverlayAsk.IsOpen()) != 0;

    /// <summary>The window gives its element the focus, once this has said whose it is.</summary>
    private static void TakeFocus(string name)
    {
        _element!.Layer.Title = name;
        if (HoldsFocus) return;
        // Whether the element had it for a page is Rust's to know.
        _hadFocus = FocusManager.GetFocusedElement() is Control had && !ReferenceEquals(had, _element) ? had : null;
        HoldsFocus = true;
    }

    private static void GiveFocusBack()
    {
        if (!HoldsFocus) return;
        HoldsFocus = false;
        _hadFocus?.Focus(FocusState.Programmatic);
    }

    /// <summary>Nothing has the keys any more. Without an answer, focus is still here.</summary>
    private static void LeaveFocus()
    {
        GiveFocusBack();
        _hadFocus = null;
        _element!.Layer.Reset();
    }

    /// <summary>A key while something over the pages has the focus. Nothing else in the window hears of it, but for a Back that isn't taken.</summary>
    internal static void OnKey(KeyRoutedEventArgs e, bool isDown)
    {
        try
        {
            if (PagesWindow.Key(e, isDown) || NeverPages(e.Key)) e.Handled = true;
        }
        catch (Exception ex) { Log.Error("over the pages: key", ex); }
    }

    /// <summary>Bumpers, triggers and Page Up/Down page nothing, as everywhere outside a page that has a use for them.</summary>
    private static bool NeverPages(VirtualKey key) => key is VirtualKey.GamepadLeftShoulder or VirtualKey.GamepadRightShoulder
        or VirtualKey.GamepadLeftTrigger or VirtualKey.GamepadRightTrigger or VirtualKey.PageUp or VirtualKey.PageDown;
}
