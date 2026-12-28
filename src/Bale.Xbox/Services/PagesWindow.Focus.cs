using System.Runtime.InteropServices;
using Bale.Xbox.Controls;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox.Services;

/// <summary>
/// The keys, the focus and Narrator of what Rust draws. One element has XAML's focus for all of it; who of it has the focus is
/// Rust's to know (native/bale-app/src/window/focus.rs). Only the player and this window's own Retry have a focus of their own,
/// and nothing takes it from them, nor from the element, that isn't on screen or lies under something.
/// </summary>
internal static partial class PagesWindow
{
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_window_key(int key, int original, int isDown, int isRepeat);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_app_window_pressed();
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_window_drops_key(int isBack);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_app_window_focus(int hasFocus);

    /// <summary>The element is to take the focus as soon as it can.</summary>
    private static bool _wantsFocus;

    private static PagesElement CreateElement()
    {
        var element = new PagesElement
        {
            HorizontalAlignment = HorizontalAlignment.Stretch,
            VerticalAlignment = VerticalAlignment.Stretch,
            IsTabStop = true,
            UseSystemFocusVisuals = false,
            XYFocusKeyboardNavigation = XYFocusKeyboardNavigationMode.Disabled,
        };
        element.KeyDown += (_, e) => OnKey(e, isDown: true);
        element.KeyUp += (_, e) => OnKey(e, isDown: false);
        element.GotFocus += (_, _) => TellFocus();
        element.LostFocus += (_, _) => TellFocus();
        element.Loaded += (_, _) =>
        {
            if (_wantsFocus) TakeFocus();
        };
        _root!.GettingFocus += GuardFocus;
        return element;
    }

    // Both events come after the change: what counts is where focus is by now.
    private static void TellFocus()
    {
        if (_isOpen) bale_app_window_focus(_element!.HasFocus ? 1 : 0);
#if DEBUG_SERVER
        if (!_element!.HasFocus) DebugNoteReads(isBar: false);
        else if (_element.Reads == DrawnPart.Bar) DebugNoteReads(isBar: true);
#endif
    }

    private static void TakeFocus()
    {
        _wantsFocus = !_element!.Focus(FocusState.Programmatic);
        // GotFocus comes only after this turn: until then nothing on the page would show the focus.
        if (!_wantsFocus) TellFocus();
    }

    /// <summary>The player has the focus while it is on screen, and this window's Retry while it shows; but for what is open over them.</summary>
    private static bool MayHaveFocus(object? element)
    {
        if (ReferenceEquals(element, _element)) return OverlayLayer.HoldsFocus || (_player is null && _failure is null);
        if (OverlayLayer.HoldsFocus || element is not DependencyObject other) return false;
        return IsWithin(other, _failure is null ? _player : _failure);
    }

    private static void GuardFocus(UIElement sender, GettingFocusEventArgs args)
    {
        try
        {
            if (args.NewFocusedElement is null || MayHaveFocus(args.NewFocusedElement)) return;
            if (!MayHaveFocus(_element) || !args.TrySetNewFocusedElement(_element)) args.Cancel = true;
        }
        catch (Exception ex) { Log.Error("the window: focus", ex); }
    }

    private static bool IsWithin(DependencyObject? element, DependencyObject? ancestor)
    {
        if (ancestor is null) return false;
        for (; element is not null; element = Windows.UI.Xaml.Media.VisualTreeHelper.GetParent(element))
            if (ReferenceEquals(element, ancestor)) return true;
        return false;
    }

    // ---- Keys

    /// <summary>A key went down anywhere in the app: Home isn't at rest.</summary>
    internal static void NotePress()
    {
        if (_isOpen) bale_app_window_pressed();
    }

    /// <summary>
    /// While one page fades into another, keys go nowhere: one held or let go then was meant for the page before. Only Back
    /// reaches a player that fades in. Its film starts meanwhile, and would come although the viewer has turned away.
    /// </summary>
    internal static bool DropsKey(bool isBack) => _isOpen && bale_app_window_drops_key(isBack ? 1 : 0) != 0;

    /// <summary>The key goes to the element, and there to what is open over the pages.</summary>
    internal static bool IsForLayer(object source) => _element is { Reads: DrawnPart.Layer } && ReferenceEquals(source, _element);

    /// <summary>LB and RB are the page's own keys; elsewhere they do nothing.</summary>
    internal static bool TakesShoulders(object source) => _element is { Reads: DrawnPart.Page } && ReferenceEquals(source, _element) && PageOnScreen is not null;

    /// <summary>
    /// A Back key that is held does nothing more: not on a page, nor on the shell's. A title's page has always taken it.
    /// </summary>
    internal static bool IgnoresHeldBack => PageOnScreen is { IsTitle: false };

    private static void OnKey(KeyRoutedEventArgs e, bool isDown)
    {
        try
        {
            // What is open over the pages has had it already (App.xaml.cs).
            if (_isOpen && _element!.Reads != DrawnPart.Layer && Key(e, isDown)) e.Handled = true;
        }
        catch (Exception ex) { Log.Error("the window: key", ex); }
    }

    /// <summary>
    /// Gives the key to whoever has the focus; for what is open over the pages before anything else in the window hears of it. The key
    /// itself goes with what it stands for: XAML reads a controller's A as Space and its D-pad as arrows. False: nobody has a use for
    /// it, and a Back key is Bale's own.
    /// </summary>
    internal static bool Key(KeyRoutedEventArgs e, bool isDown)
    {
        var isRepeat = isDown && e.KeyStatus.WasKeyDown;
        var code = bale_app_window_key((int)e.Key, (int)e.OriginalKey, isDown ? 1 : 0, isRepeat ? 1 : 0);
        var reply = (RustUi.KeyReply)(code & 0xFF);
#if DEBUG_SERVER
        if (!isRepeat) DebugNoteKey(e, isDown, reply, code >> 8 & 0xFF, wasDropped: code >> 16 != 0);
#endif
        return reply is RustUi.KeyReply.Handled or RustUi.KeyReply.LeaveUp or RustUi.KeyReply.GoBack;
    }
}
