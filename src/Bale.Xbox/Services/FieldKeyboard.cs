using Windows.Foundation;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox.Services;

/// <summary>
/// The on-screen keyboard for a page's inline fields: while it is up it shortens the layout they are in, or tells a Rust
/// page how much of the bottom it covers (the page moves its column itself).
/// </summary>
internal sealed class FieldKeyboard
{
    private readonly Grid? _layout;
    private readonly Action<double> _occluded;
    private InputPane? _pane;

    internal FieldKeyboard(Grid layout)
    {
        _layout = layout;
        _occluded = height => layout.Padding = new Thickness(0, 0, 0, height);
    }

    /// <param name="occluded">The keyboard's covered height at the bottom, in view units; 0 when it goes.</param>
    internal FieldKeyboard(Action<double> occluded) => _occluded = occluded;

    internal bool IsVisible { get; private set; }

    /// <summary>What has the typing when XAML focus can't say: a Rust-drawn field's invisible twin (RustTextFields).</summary>
    internal Func<FrameworkElement?>? Typing { get; set; }

    /// <summary>From the page being navigated to until it is left.</summary>
    internal void Attach()
    {
        _pane = InputPane.GetForCurrentView();
        _pane.Showing += OnShowing;
        _pane.Hiding += OnHiding;
    }

    internal void Detach()
    {
        Hide();
        if (_pane is not { } pane) return;
        pane.Showing -= OnShowing;
        pane.Hiding -= OnHiding;
        _pane = null;
    }

    internal void Show() => _pane?.TryShow();

    internal void Hide()
    {
        _pane?.TryHide();
        IsVisible = false;
        _occluded(0);
    }

    /// <summary>A column taller than its space (the keyboard is up) scrolls to the focused control, never sideways.</summary>
    internal static void RevealFocus(ScrollViewer panel, Thickness inset, FrameworkElement? typing = null)
    {
        if (panel.ViewportHeight <= 0
            || (typing ?? FocusManager.GetFocusedElement()) is not FrameworkElement control || control.ActualHeight <= 0
            || !SettingsInput.IsWithin(control, panel)) return;
        var bounds = control.TransformToVisual(panel).TransformBounds(new Rect(0, 0, control.ActualWidth, control.ActualHeight));
        var top = bounds.Top - inset.Top;
        var bottom = bounds.Bottom + inset.Bottom;
        var distance = top < 0 ? top : Math.Max(0, bottom - panel.ViewportHeight);
        var offset = Math.Clamp(panel.VerticalOffset + distance, 0, panel.ScrollableHeight);
        if (Math.Abs(offset - panel.VerticalOffset) > 0.5)
            panel.ChangeView(null, offset, null, disableAnimation: true);
    }

    private void OnShowing(InputPane sender, InputPaneVisibilityEventArgs args)
    {
        IsVisible = true;
        _occluded(args.OccludedRect.Height);
        args.EnsuredFocusedElementInView = true;
        _layout?.UpdateLayout();
        if ((Typing?.Invoke() ?? FocusManager.GetFocusedElement()) is FrameworkElement field)
            field.StartBringIntoView(new BringIntoViewOptions { AnimationDesired = false });
    }

    private void OnHiding(InputPane sender, InputPaneVisibilityEventArgs args)
    {
        IsVisible = false;
        _occluded(0);
    }
}
