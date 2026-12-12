#if DEBUG_SERVER
using System.Text;
using System.Text.Json;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Foundation;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Controls;

/// <summary>
/// Under the debug switch `rust-dialogs` (DebugRustDialogs), native/bale-ui draws the PIN pad in the dialog slot: the
/// scrim, the card, the name, the status, the four dots and the keypad, at the places the invisible XAML card laid out.
/// The profile picture stays XAML, over the Rust card. The dialog keeps the PIN, the number keys and Backspace typed on
/// a keyboard, the focus boundary and what a full PIN does; a key chosen on the Rust keypad types its digit here.
/// </summary>
public sealed partial class ProfilePinDialog
{
    private RustGridHost? _rustHost;
    private ContainerVisual? _rustContainer;
    private DebugRustDialog? _rust;
    private Brush? _rustBackground;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private bool RustShown => _rust is { IsOpen: true };

    private bool OpenRust()
    {
        CloseRust();
        if (!DebugRustDialogs.Enabled) return false;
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
                Title = "PIN entry",
            };
            _rustHost.SizeChanged += (_, e) =>
            {
                _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
                SendRust();
            };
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
            // Behind the card: the XAML picture stays over the Rust card.
            PinPanel.Children.Insert(0, _rustHost);
        }
        var bounds = Window.Current.Bounds;
        var width = PinPanel.ActualWidth >= 1 ? PinPanel.ActualWidth : bounds.Width;
        var height = PinPanel.ActualHeight >= 1 ? PinPanel.ActualHeight : bounds.Height;
        var compositor = Window.Current.Compositor;
        _rustContainer = compositor.CreateContainerVisual();
        _rust = DebugRustDialog.Open(compositor, _rustContainer, (float)width, (float)height, PixelScale, OnRustEvent);
        if (_rust is null)
        {
            _rustContainer.Dispose();
            _rustContainer = null;
            return false;
        }
        DebugRustDialog.Host = _rustHost;
        _rustHost.Visibility = Visibility.Visible;
        ElementCompositionPreview.SetElementChildVisual(_rustHost, _rustContainer);
        _rustBackground = PinPanel.Background;
        PinPanel.Background = null;
        UiShadow.Detach(ShadowHost);
        SetXamlShown(false);
        Application.Current.Suspending += OnRustSuspending;
        Application.Current.Resuming += OnRustResuming;
        SendRust();
        var host = _rustHost;
        FocusRetry.Until(this, () => !IsOpen || !RustShown || (host.Focus(FocusState.Programmatic) && host.FocusState != FocusState.Unfocused));
        return true;
    }

    private void SetXamlShown(bool shown)
    {
        foreach (var element in new UIElement[] { ShadowHost, Surface, PinName, PinStatus, PinDots, PinKeypad })
            element.Opacity = shown ? 1 : 0;
        PinKeypad.IsHitTestVisible = shown;
    }

    private void CloseRust()
    {
        if (_rustHost is null || _rust is null && _rustContainer is null) return;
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
        if (_rustBackground is not null) PinPanel.Background = _rustBackground;
        _rustBackground = null;
        SetXamlShown(true);
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    /// <summary>The pad as the dialog has it now, at the places its invisible card laid out (epx from the host's top left).</summary>
    private void SendRust()
    {
        if (_rust is not { } rust || _rustHost is not { } host) return;
        try
        {
            PinPanel.UpdateLayout();
            if (Card.ActualWidth <= 0) return;
            double Top(FrameworkElement element) => element.TransformToVisual(host).TransformPoint(new Point(0, 0)).Y;
            var corner = Card.TransformToVisual(host).TransformPoint(new Point(0, 0));
            var layout = ProfilesLayout.Xbox;
            var fill = ((uint)Math.Round(LayoutColors.PillFillOpacity * 255) << 24) | (LayoutColors.FillOnDark & 0xFFFFFF);
            using var stream = new MemoryStream();
            using (var json = new Utf8JsonWriter(stream))
            {
                json.WriteStartObject();
                json.WriteStartArray("buttons");
                json.WriteEndArray();
                json.WriteStartObject("pin");
                json.WriteString("name", PinName.Visibility == Visibility.Visible ? PinName.Text : string.Empty);
                json.WriteString("status", PinStatus.Text);
                json.WriteBoolean("error", _error);
                json.WriteNumber("digits", _pin.Digits.Length);
                json.WriteStartArray("card");
                json.WriteNumberValue(corner.X);
                json.WriteNumberValue(corner.Y);
                json.WriteNumberValue(Card.ActualWidth);
                json.WriteNumberValue(Card.ActualHeight);
                json.WriteEndArray();
                json.WriteNumber("name_top", Top(PinName));
                json.WriteNumber("status_top", Top(PinStatus));
                json.WriteNumber("dots_top", Top(PinDots));
                json.WriteNumber("keypad_top", Top(PinKeypad));
                json.WriteStartArray("dot");
                json.WriteNumberValue(layout.PinDotSize);
                json.WriteNumberValue(layout.PinDotGap);
                json.WriteNumberValue(layout.PinDotStroke);
                json.WriteEndArray();
                json.WriteNumber("key_gap", layout.PinKeyGap);
                json.WriteNumber("radius", LayoutV2.Tokens.PanelRadius);
                json.WriteNumber("key_fill", fill);
                json.WriteEndObject();
                json.WriteEndObject();
            }
            rust.Set(Encoding.UTF8.GetString(stream.ToArray()));
        }
        catch (Exception ex)
        {
            Log.Error("Rust PIN pad", ex);
        }
    }

    private void OnRustEvent(DebugRustDialog.EventKind kind, int key, string name)
    {
        if (!IsOpen) return;
        switch (kind)
        {
            case DebugRustDialog.EventKind.Focus:
                _rustHost?.FocusChanged(key, name);
                break;
            case DebugRustDialog.EventKind.Choose when key is >= 0 and <= 9:
                EnterDigit((char)('0' + key));
                break;
            case DebugRustDialog.EventKind.Choose when key == 10:
                DeleteDigit();
                break;
        }
    }
}
#endif
