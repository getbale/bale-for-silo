#if DEBUG_SERVER
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Controls;

/// <summary>
/// Under the debug switch `rust-dialogs`, native/bale-ui draws confirmations, the synopsis reader and link dialogs
/// in their own slot over whatever page is open: the
/// scrim, the card and the buttons. The XAML dialog stays open and invisible and keeps the rest: Back on release,
/// the outside-tap dismiss, the focus boundary and what each button does (a chosen button runs its click handler).
/// Focus starts on the button the dialog asks for: the safe one (Cancel, Stay) on a dialog that destroys something.
/// </summary>
public sealed partial class SkylineModalDialog
{
    private RustGridHost? _rustHost;
    private ContainerVisual? _rustContainer;
    private Brush? _rustBackground;
    private DebugRustDialog? _rust;
    private Button[] _rustButtons = [];
    private readonly Dictionary<Button, string> _rustLabels = [];
    private bool _rustEnabledHooked;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    internal bool RustShown => _rust is { IsOpen: true };

    /// <summary>Returns to the opener before the Rust host is collapsed on dismissal.</summary>
    internal void SetRustReturnFocus(Action? returnFocus)
    {
        if (RustShown) _rustReturnFocus = returnFocus;
    }

    /// <summary>A link dialog's body for the Rust dialog (LinkQrDialog sets it before showing): the QR code as SVG and
    /// the address, and the address's width as XAML wraps it (its widest line). A dialog with another body stays XAML.</summary>
    internal (string Svg, string Address, double Width)? RustQr { get; set; }

    /// <summary>The labels as shown, read before the V2 look replaces each button's content.</summary>
    private void RememberRustLabels(Button[] buttons)
    {
        _rustLabels.Clear();
        foreach (var button in buttons) _rustLabels[button] = button.Content as string ?? string.Empty;
    }

    /// <summary>Opens the Rust dialog for what <see cref="ShowModal"/> just set up and gives it focus; false when the
    /// switch is off, the dialog has a custom body, or the DLL can't.</summary>
    private bool OpenRust()
    {
        CloseRust();
        if (!DebugRustDialogs.Enabled || BodyContent is not null && RustQr is null || CustomInitialFocus is not null || _scrollMessageWithDirections && _rustReader is null)
            return false;
        var buttons = VisibleButtons();
        if (buttons.Length is 0 or > 3) return false;
        if (_rustHost is null)
        {
            _rustHost = new RustGridHost
            {
                HorizontalAlignment = HorizontalAlignment.Stretch,
                VerticalAlignment = VerticalAlignment.Stretch,
                IsTabStop = true,
                UseSystemFocusVisuals = false,
                XYFocusKeyboardNavigation = XYFocusKeyboardNavigationMode.Disabled,
                Visibility = Visibility.Collapsed,
            };
            _rustHost.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
            _rustHost.KeyDown += (_, e) =>
            {
                if (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown) == DebugRustUi.KeyReply.Handled) e.Handled = true;
            };
            _rustHost.KeyUp += (_, e) =>
            {
                if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
            };
            _rustHost.GotFocus += (_, _) => _rust?.SetFocused(true);
            _rustHost.LostFocus += (_, _) => _rust?.SetFocused(false);
            ModalLayer.Children.Add(_rustHost);
        }
        if (!_rustEnabledHooked)
        {
            _rustEnabledHooked = true;
            SecondaryButton.IsEnabledChanged += (_, _) => SendRust();
        }
        var bounds = Window.Current.Bounds;
        var width = ModalLayer.ActualWidth >= 1 ? ModalLayer.ActualWidth : bounds.Width;
        var height = ModalLayer.ActualHeight >= 1 ? ModalLayer.ActualHeight : bounds.Height;
        var compositor = Window.Current.Compositor;
        _rustContainer = compositor.CreateContainerVisual();
        _rust = DebugRustDialog.Open(compositor, _rustContainer, (float)width, (float)height, PixelScale, OnRustEvent);
        if (_rust is null)
        {
            _rustContainer.Dispose();
            _rustContainer = null;
            return false;
        }
        _rustButtons = buttons;
        DebugRustDialog.Host = _rustHost;
        _rustHost.Title = TitleText.Text;
        _rustHost.IsHitTestVisible = _rustReader is null;
        _rustHost.Visibility = Visibility.Visible;
        ElementCompositionPreview.SetElementChildVisual(_rustHost, _rustContainer);
        // The scrim and the card are Rust's; the XAML card stays laid out for the router, unseen and untouchable.
        _rustBackground = ModalLayer.Background;
        ModalLayer.Background = _rustReader is null ? null : new SolidColorBrush(Windows.UI.Colors.Transparent);
        DialogCard.Opacity = 0;
        DialogCard.IsHitTestVisible = _rustReader is not null;
        Application.Current.Suspending += OnRustSuspending;
        Application.Current.Resuming += OnRustResuming;
        SendRust();
        var host = _rustHost;
        FocusRetry.Until(this, () => !IsOpen || !RustShown || (host.Focus(FocusState.Programmatic) && host.FocusState != FocusState.Unfocused));
        return true;
    }

    private void CloseRust()
    {
        if (_rustHost is null) return;
        Application.Current.Suspending -= OnRustSuspending;
        Application.Current.Resuming -= OnRustResuming;
        ElementCompositionPreview.SetElementChildVisual(_rustHost, null);
        _rust?.Dispose();
        _rust = null;
        if (ReferenceEquals(DebugRustDialog.Host, _rustHost)) DebugRustDialog.Host = null;
        _rustContainer?.Dispose();
        _rustContainer = null;
        _rustHost.Clear();
        _rustHost.Visibility = Visibility.Collapsed;
        _rustButtons = [];
        if (_rustBackground is not null) ModalLayer.Background = _rustBackground;
        _rustBackground = null;
        DialogCard.Opacity = 1;
        DialogCard.IsHitTestVisible = true;
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    private void SendRust()
    {
        if (_rust is not { } rust || _rustButtons.Length == 0) return;
        var tokens = LayoutV2.Tokens;
        var message = _rustReader is null && MessageScroller.Visibility == Visibility.Visible && !string.IsNullOrWhiteSpace(MessageText.Text)
            ? MessageText.Text : null;
        rust.Set(RustDialogJson.Modal(TitleText.Text, message,
            _rustButtons.Select(button => (_rustLabels.GetValueOrDefault(button) ?? string.Empty,
                ReferenceEquals(button, DestructiveButton), button.IsEnabled)),
            Math.Max(0, Array.IndexOf(_rustButtons, _initialFocusButton)), BodyContent is null ? null : RustQr,
            (tokens.DialogWidth, tokens.DialogInnerWidth, tokens.DialogButtonWidth(_rustButtons.Length), tokens.ButtonRadius), _rustReader));
    }

    private void OnRustEvent(DebugRustDialog.EventKind kind, int index, string name)
    {
        if (!IsOpen || index < 0 || index >= _rustButtons.Length) return;
        var button = _rustButtons[index];
        switch (kind)
        {
            case DebugRustDialog.EventKind.Focus:
                _actions.Remembered = button;
                _rustHost?.FocusChanged(index, name);
                break;
            case DebugRustDialog.EventKind.Choose when button.IsEnabled:
                var args = new RoutedEventArgs();
                if (ReferenceEquals(button, PrimaryButton)) OnPrimaryClick(button, args);
                else if (ReferenceEquals(button, SecondaryButton)) OnSecondaryClick(button, args);
                else if (ReferenceEquals(button, DestructiveButton)) OnDestructiveClick(button, args);
                break;
        }
    }
}
#endif
