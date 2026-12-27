using Bale.Core.Native;
using Bale.Xbox.Controls;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox.Services;

/// <summary>
/// While something over the page has the keys, one element of the layer has XAML's focus and nothing else can take it. What had
/// it before gets it back while that element still has it: hidden first, XAML would hand the focus to the shell's bar.
/// </summary>
internal static unsafe partial class OverlayLayer
{
    private static RustGridHost? _host;
    /// <summary>Whose focus moves are held back meanwhile.</summary>
    private static UIElement? _heldRoot;
    private static Control? _hadFocus;
    /// <summary>
    /// When a Back key closed something as it went down, as it does the PIN pad: a system Back of the same press, right after,
    /// is not for the page.
    /// </summary>
    private static long _usedBackAt = -SamePressMs;
    private const long SamePressMs = 500;

    /// <summary>Something over the page has the keys, or is about to.</summary>
    internal static bool IsOpen => Ask(OverlayAsk.IsOpen()) != 0;

    /// <summary>Back that came without a key of the layer's. False: nothing is open.</summary>
    internal static bool TakesBack() => Ask(OverlayAsk.Back()) != 0 || Environment.TickCount64 - _usedBackAt < SamePressMs;

    /// <summary>The layer's own popup, which is no overlay of its own for the debug server.</summary>
    internal static bool IsPlace(Popup popup) => ReferenceEquals(popup, _popup);

    private static RustGridHost CreateFocusPlace()
    {
        _host = new RustGridHost
        {
            HorizontalAlignment = HorizontalAlignment.Stretch,
            VerticalAlignment = VerticalAlignment.Stretch,
            IsTabStop = true,
            UseSystemFocusVisuals = false,
            XYFocusKeyboardNavigation = XYFocusKeyboardNavigationMode.Disabled,
            Visibility = Visibility.Collapsed,
        };
        _host.PreviewKeyDown += (_, e) => OnKey(e, isDown: true);
        _host.PreviewKeyUp += (_, e) => OnKey(e, isDown: false);
        _host.GotFocus += (_, _) => TellFocus();
        _host.LostFocus += (_, _) => TellFocus();
        return _host;
    }

    // Both events come after the change: what counts is where focus is by now.
    private static void TellFocus() => Ask(OverlayAsk.HasFocus(_host!.FocusState != FocusState.Unfocused));

    private static void TakeFocus(string name)
    {
        if (_host is not { } host) return;
        host.Title = name;
        if (_heldRoot is null)
        {
            _hadFocus = FocusManager.GetFocusedElement() as Control;
            host.Visibility = Visibility.Visible;
            _root!.IsHitTestVisible = _popup!.IsHitTestVisible = true;
            _heldRoot = Window.Current.Content;
            _heldRoot.GettingFocus += KeepFocus;
        }
        FocusRetry.Until(host, () => _heldRoot is null || (host.Focus(FocusState.Programmatic) && host.FocusState != FocusState.Unfocused));
    }

    private static void GiveFocusBack()
    {
        if (_heldRoot is null) return;
        LetFocusGo();
        if (_question?.GiveFocusBack is { } giveBack) giveBack();
        else ReturnFocus();
    }

    private static void ReturnFocus()
    {
        // The page may have put something else in its own place, such as a Retry.
        if (RustAppPage.OnScreen is { } page && (_hadFocus is null || page.IsHost(_hadFocus))) page.TakeFocusBack();
        else _hadFocus?.Focus(FocusState.Programmatic);
    }

    private static void LetFocusGo()
    {
        if (_heldRoot is not null) _heldRoot.GettingFocus -= KeepFocus;
        _heldRoot = null;
    }

    /// <summary>Nothing has the keys any more. Without an answer, focus is still here.</summary>
    private static void LeaveFocusPlace()
    {
        if (_host is not { } host) return;
        LetFocusGo();
        if (host.FocusState != FocusState.Unfocused) ReturnFocus();
        _hadFocus = null;
        host.Clear();
        host.Visibility = Visibility.Collapsed;
        _root!.IsHitTestVisible = _popup!.IsHitTestVisible = false;
    }

    private static void KeepFocus(UIElement sender, GettingFocusEventArgs args)
    {
        try
        {
            if (!args.TrySetNewFocusedElement(_host)) args.Cancel = true;
        }
        catch (Exception ex) { Log.Error("over the pages: focus", ex); }
    }

    /// <summary>The window's own handlers (App.xaml.cs) never see a key in this popup.</summary>
    private static void OnKey(KeyRoutedEventArgs e, bool isDown)
    {
        try
        {
            if (isDown) UiCollection.NoteInput();
            // While one page fades into another, keys go nowhere.
            if (PageFrame.IsTransitioning)
            {
                e.Handled = true;
                return;
            }
            var isRepeat = isDown && e.KeyStatus.WasKeyDown;
            // The key itself: XAML reads a controller's A as Space and its D-pad as arrows.
            var isTaken = bale_app_overlays_key((int)e.OriginalKey, isDown ? 1 : 0, isRepeat ? 1 : 0) != 0;
            if (isTaken && isDown && e.OriginalKey is (VirtualKey.Escape or VirtualKey.GamepadB) && !IsOpen)
                _usedBackAt = Environment.TickCount64;
#if DEBUG_SERVER
            if (!isRepeat)
                DebugNavigationHistory.Shared.Add("key", $"over the page {e.OriginalKey} {(isDown ? "down" : "up")} reply={(isTaken ? "Handled" : "NotHandled")}");
#endif
            if (isTaken || NeverPages(e.Key)) e.Handled = true;
        }
        catch (Exception ex) { Log.Error("over the pages: key", ex); }
    }

    /// <summary>Bumpers, triggers and Page Up/Down page nothing, as everywhere outside a page that has a use for them.</summary>
    private static bool NeverPages(VirtualKey key) => key is VirtualKey.GamepadLeftShoulder or VirtualKey.GamepadRightShoulder
        or VirtualKey.GamepadLeftTrigger or VirtualKey.GamepadRightTrigger or VirtualKey.PageUp or VirtualKey.PageDown;
}
