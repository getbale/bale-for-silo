using Bale.Core.Auth;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.System;
using Windows.UI.Composition;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox.Controls;

/// <summary>
/// The PIN pad (ui-pages.md B.2 item 10), drawn by native/bale-ui in the dialog slot over the page it was opened from:
/// the scrim, the card, the profile picture, the name, the status, the four dots and the keypad. This control keeps the
/// PIN, the number keys and Backspace typed on a keyboard, the focus boundary and what a full PIN does; a key chosen on
/// the Rust keypad types its digit here. Verification belongs to the caller; this never selects or persists a profile.
/// When the drawing can't open, the pad closes as Back would at once and a toast says so (behavior-spec ST-6a).
/// </summary>
public sealed partial class ProfilePinDialog : UserControl
{
    private readonly ProfilePin _pin = new();
    private readonly Grid _layer;
    private readonly RustGridHost _host;
    private readonly RustAvatarPicture _picture = new();
    private ContainerVisual? _container;
    private RustDialog? _rust;
    private ProfileView? _profile;
    private UIElement? _focusRoot;
    private Control? _opener;
    private string _prompt = "Enter your PIN";
    private string _status = string.Empty;
    private bool _open;
    private bool _waitingForSize;
    private bool _verifying;
    private bool _error;
    private long _opening;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    public bool IsOpen => _open;
    public event Action<string>? PinEntered;
    public event Action? Dismissed;

    public ProfilePinDialog()
    {
        IsTabStop = false;
        IsHitTestVisible = false;
        _host = new RustGridHost
        {
            HorizontalAlignment = HorizontalAlignment.Stretch,
            VerticalAlignment = VerticalAlignment.Stretch,
            IsTabStop = true,
            UseSystemFocusVisuals = false,
            XYFocusKeyboardNavigation = XYFocusKeyboardNavigationMode.Disabled,
            Title = "PIN entry",
        };
        _host.KeyDown += (_, e) =>
        {
            if (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown) == RustUi.KeyReply.Handled) e.Handled = true;
        };
        _host.KeyUp += (_, e) =>
        {
            if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
        };
        _host.GotFocus += (_, _) => _rust?.SetFocused(true);
        _host.LostFocus += (_, _) => _rust?.SetFocused(false);
        _layer = new Grid { Visibility = Visibility.Collapsed };
        _layer.Children.Add(_host);
        _layer.PreviewKeyDown += OnPinPreviewKeyDown;
        _layer.SizeChanged += OnLayerSizeChanged;
        Content = _layer;
        Unloaded += (_, _) => Hide(restoreFocus: false);
    }

    private bool RustShown => _rust is { IsOpen: true };

    public void Show(ProfileView profile, string prompt = "Enter your PIN")
    {
        Hide(restoreFocus: false);
        _opener = FocusManager.GetFocusedElement() as Control;
        _prompt = prompt;
        _pin.Clear();
        _error = _verifying = false;
        _status = _prompt;
        _profile = profile;
        _open = true;
        _focusRoot = Window.Current.Content;
        if (_focusRoot is not null) _focusRoot.GettingFocus += OnGettingFocus;
        _layer.Visibility = Visibility.Visible;
        IsHitTestVisible = true;
        // Never open Rust before the layer has a size: a collapsed layer has none until its first layout.
        if (_layer.ActualWidth >= 1 && _layer.ActualHeight >= 1) OpenRust();
        else _waitingForSize = true;
    }

    private void OnLayerSizeChanged(object sender, SizeChangedEventArgs e)
    {
        if (_waitingForSize && e.NewSize.Width >= 1 && e.NewSize.Height >= 1)
        {
            _waitingForSize = false;
            if (IsOpen) OpenRust();
            return;
        }
        _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
        SendRust();
    }

    private void OpenRust()
    {
        CloseRust();
        var compositor = Window.Current.Compositor;
        _container = compositor.CreateContainerVisual();
        _rust = RustDialog.Open(compositor, _container, (float)_layer.ActualWidth, (float)_layer.ActualHeight, PixelScale, OnRustEvent);
        if (_rust is null)
        {
            _container.Dispose();
            _container = null;
            AnswerSafely();
            return;
        }
        RustDialog.Host = _host;
        ElementCompositionPreview.SetElementChildVisual(_host, _container);
        _picture.Show(_profile?.AvatarUrl, SendRust);
        Application.Current.Suspending += OnRustSuspending;
        Application.Current.Resuming += OnRustResuming;
        SendRust();
        var host = _host;
        FocusRetry.Until(this, () => !IsOpen || !RustShown || (host.Focus(FocusState.Programmatic) && host.FocusState != FocusState.Unfocused));
    }

    /// <summary>ST-6a: the drawing didn't open, so the pad closes as Back would once Show has returned, and nothing is
    /// verified; the toast says so. The next opening tries again.</summary>
    private void AnswerSafely()
    {
        Log.Info($"PIN pad could not open; answered {DialogSafeAnswer.For(DialogKind.Pin)} as Back would");
        Toasts.Show(DialogSafeAnswer.CouldNotOpen);
        var opening = ++_opening;
        _ = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
        {
            if (opening == _opening && IsOpen && !RustShown) Dismiss();
        });
    }

    private void CloseRust()
    {
        if (_rust is null && _container is null) return;
        Application.Current.Suspending -= OnRustSuspending;
        Application.Current.Resuming -= OnRustResuming;
        ElementCompositionPreview.SetElementChildVisual(_host, null);
        _rust?.Dispose();
        _rust = null;
        if (ReferenceEquals(RustDialog.Host, _host)) RustDialog.Host = null;
        _container?.Dispose();
        _container = null;
        _host.Clear();
        _picture.Show(null, SendRust);
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    public void Hide(bool restoreFocus = true)
    {
        var wasOpen = IsOpen;
        _opening++;
        _waitingForSize = false;
        CloseRust();
        _open = false;
        _profile = null;
        _layer.Visibility = Visibility.Collapsed;
        IsHitTestVisible = false;
        _pin.Clear();
        _verifying = false;
        if (_focusRoot is not null) _focusRoot.GettingFocus -= OnGettingFocus;
        _focusRoot = null;
        var opener = _opener;
        _opener = null;
        if (wasOpen && restoreFocus && opener is not null)
            FocusRetry.Until(opener, () => IsOpen || opener.Focus(FocusState.Programmatic));
    }

    public bool Dismiss()
    {
        if (!IsOpen) return false;
        Hide();
        Dismissed?.Invoke();
        return true;
    }

    public void SetVerifying(bool value)
    {
        _verifying = value;
        if (value) _status = "Checking…";
        else if (!_error) ClearError();
        SendRust();
    }

    public void ShowError(string message)
    {
        _pin.Clear();
        _verifying = false;
        _error = true;
        _status = message;
        SendRust();
    }

    private void OnGettingFocus(UIElement sender, GettingFocusEventArgs args)
    {
        try
        {
            if (!IsOpen || SettingsInput.IsWithin(args.NewFocusedElement, this)) return;
            if (!args.TrySetNewFocusedElement(_host)) args.Cancel = true;
        }
        catch (Exception ex) { Log.Error("Profile PIN focus", ex); }
    }

    private void OnPinPreviewKeyDown(object sender, KeyRoutedEventArgs args)
    {
        if (args.Key == VirtualKey.Back)
        {
            // App.OnBackKey treats Backspace as Back outside text boxes. On the keypad it deletes a dot.
            args.Handled = true;
            DeleteDigit();
            return;
        }
        var key = (int)args.Key;
        if (key >= (int)VirtualKey.Number0 && key <= (int)VirtualKey.Number9)
        {
            args.Handled = true;
            EnterDigit((char)('0' + key - (int)VirtualKey.Number0));
            return;
        }
        if (key >= (int)VirtualKey.NumberPad0 && key <= (int)VirtualKey.NumberPad9)
        {
            args.Handled = true;
            EnterDigit((char)('0' + key - (int)VirtualKey.NumberPad0));
        }
        // Directions and Select are the Rust keypad's.
    }

    private void EnterDigit(char digit)
    {
        if (_verifying || !IsOpen || !_pin.Append(digit)) return;
        ClearError();
        if (_pin.IsComplete)
        {
            SetVerifying(true);
            PinEntered?.Invoke(_pin.Digits);
        }
    }

    private void DeleteDigit()
    {
        if (_verifying) return;
        _pin.Delete();
        ClearError();
    }

    private void ClearError()
    {
        _error = false;
        _status = _prompt;
        SendRust();
    }

    /// <summary>The pad as the dialog has it now; Rust lays it out from ProfilesLayout's sizes.</summary>
    private void SendRust()
    {
        if (_rust is not { } rust || _profile is not { } profile) return;
        try
        {
            var layout = ProfilesLayout.Xbox;
            var tokens = LayoutV2.Tokens;
            var fill = ((uint)Math.Round(LayoutColors.PillFillOpacity * 255) << 24) | (LayoutColors.FillOnDark & 0xFFFFFF);
            var tint = ProfileTilePalette.Tint(profile.Profile.Id ?? string.Empty);
            var fillPath = Path.Combine(Package.Current.InstalledLocation.Path, "Assets", $"ProfileAvatar-{tint:X8}.png");
            rust.Set(RustDialogJson.Pin(profile.Name ?? string.Empty, _status, _error, _pin.Digits.Length,
                layout.PinPanelWidth, layout.PinPictureSize, tokens.Unit,
                (layout.PinDotSize, layout.PinDotGap, layout.PinDotStroke), layout.PinKeyGap, tokens.PanelRadius, fill,
                json => _picture.Write(json, tint, profile.Initial, fillPath)));
        }
        catch (Exception ex)
        {
            Log.Error("Rust PIN pad", ex);
        }
    }

    private void OnRustEvent(RustDialog.EventKind kind, int key, string name)
    {
        if (!IsOpen) return;
        switch (kind)
        {
            case RustDialog.EventKind.Focus:
                _host.FocusChanged(key, name);
                break;
            case RustDialog.EventKind.Choose when key is >= 0 and <= 9:
                EnterDigit((char)('0' + key));
                break;
            case RustDialog.EventKind.Choose when key == 10:
                DeleteDigit();
                break;
        }
    }
}
