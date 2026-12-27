using Bale.Xbox.Services;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// What a page shows over the whole screen, the shell's bar too: a part it draws itself (host.rs's <c>OverShell</c>), and a
/// menu under one of its buttons. While the page draws there, Host keeps the focus, so that every key is the page's.
/// </summary>
public sealed partial class RustAppPage
{
    private Grid? _overShell;
    private ContainerVisual? _overShellContainer;
    // Whose focus moves are held back meanwhile.
    private UIElement? _heldFocusRoot;

    /// <summary>Above everything: the shell's own place for it, or this page's when it covers the shell.</summary>
    private Panel OverShellPlace => Inline ? ShellPage.Current!.PageOverlay : Root;

    private void SetOverShell(bool shown)
    {
        HideOverShell();
        if (!shown) return;
        // Transparent, not empty: a pointer can't reach the page under it.
        _overShell = new Grid { Background = new Windows.UI.Xaml.Media.SolidColorBrush(Windows.UI.Colors.Transparent) };
        _overShellContainer = Window.Current.Compositor.CreateContainerVisual();
        ElementCompositionPreview.SetElementChildVisual(_overShell, _overShellContainer);
        _overShell.SizeChanged += (_, _) => GiveOverShell();
        OverShellPlace.Children.Add(_overShell);
        _heldFocusRoot = Window.Current.Content;
        if (_heldFocusRoot is not null) _heldFocusRoot.GettingFocus += HoldFocus;
        GiveOverShell();
    }

    /// <summary>Tells Rust the place and its size.</summary>
    private void GiveOverShell()
    {
        if (_rust is not { } rust || _overShell is not { } place || _overShellContainer is not { } container) return;
        // It is laid out only after this turn.
        var bounds = Window.Current.Bounds;
        var width = place.ActualWidth >= 1 ? place.ActualWidth : bounds.Width;
        var height = place.ActualHeight >= 1 ? place.ActualHeight : bounds.Height;
        if (rust.SetOverShell(container, (float)width, (float)height, PixelScale)) return;
        HideOverShell();
        _entry?.Page.Tell("over_shell_failed");
    }

    private void HideOverShell()
    {
        if (_heldFocusRoot is not null) _heldFocusRoot.GettingFocus -= HoldFocus;
        _heldFocusRoot = null;
        if (_overShell is not { } place) return;
        _overShell = null;
        _rust?.SetOverShell(null, 0, 0, PixelScale);
        ElementCompositionPreview.SetElementChildVisual(place, null);
        (place.Parent as Panel)?.Children.Remove(place);
        _overShellContainer?.Dispose();
        _overShellContainer = null;
    }

    private void HoldFocus(UIElement sender, GettingFocusEventArgs args)
    {
        try
        {
            if (!ReferenceEquals(args.NewFocusedElement, Host) && !args.TrySetNewFocusedElement(Host)) args.Cancel = true;
        }
        catch (Exception ex)
        {
            Log.Error("Rust page over the shell: focus", ex);
        }
    }
}
