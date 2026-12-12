#if DEBUG_SERVER
using Bale.Core.Settings;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.System;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;

namespace Bale.Xbox;

/// <summary>
/// The debug switch `rust-settings` (DebugRustSettings) on Settings › Accounts (slice 5): native/bale-ui draws the title,
/// the server headers, the rows and the description as Settings' one-column page; the XAML list stays built, invisible,
/// and keeps every action. The confirmations stay this page's XAML dialogs.
/// </summary>
public sealed partial class ServerListPage
{
    private RustGridHost? _rustHost;
    private ContainerVisual? _rustContainer;
    private DebugRustUi? _rust;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private bool RustHasFocus => _rust is not null && _rustHost?.FocusState is not (null or FocusState.Unfocused);

    /// <summary>The XAML parts the Rust page replaces: the title, the list and the description.</summary>
    private IEnumerable<FrameworkElement> XamlParts => _xamlParts;

    /// <summary>Opens or closes the Rust page as the switch is now, then sends the rows.</summary>
    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!DebugRustSettings.Enabled || !_active)
        {
            CloseRust();
            return;
        }
        if (_rust is null)
        {
            if (_rustHost is null)
            {
                _rustHost = new RustGridHost
                {
                    HorizontalAlignment = HorizontalAlignment.Stretch,
                    VerticalAlignment = VerticalAlignment.Stretch,
                    IsTabStop = true,
                    UseSystemFocusVisuals = false,
                    XYFocusKeyboardNavigation = Windows.UI.Xaml.Input.XYFocusKeyboardNavigationMode.Disabled,
                    Title = PageTitle,
                };
                _rustHost.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
                _rustHost.KeyDown += OnRustKey;
                _rustHost.KeyUp += (_, e) =>
                {
                    if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
                };
                _rustHost.GotFocus += (_, _) => _rust?.SetFocused(true);
                _rustHost.LostFocus += (_, _) => _rust?.SetFocused(false);
                // Over the list, under the confirmations.
                Root.Children.Insert(Root.Children.IndexOf(Prompt), _rustHost);
            }
            _rustHost.Visibility = Visibility.Visible;
            var compositor = Window.Current.Compositor;
            _rustContainer = compositor.CreateContainerVisual();
            _rust = DebugRustUi.OpenSettings(compositor, _rustContainer, (float)Root.ActualWidth, (float)Root.ActualHeight,
                PixelScale, OnRustEvent);
            if (_rust is null)
            {
                CloseRust();
                return;
            }
            ElementCompositionPreview.SetElementChildVisual(_rustHost, _rustContainer);
            foreach (var part in XamlParts)
            {
                part.Opacity = 0;
                part.IsHitTestVisible = false;
            }
            _rust.SetFocused(_rustHost.FocusState != FocusState.Unfocused);
            Application.Current.Suspending += OnRustSuspending;
            Application.Current.Resuming += OnRustResuming;
        }
        SendRust();
    }

    private void CloseRust()
    {
        if (_rustHost is null) return;
        Application.Current.Suspending -= OnRustSuspending;
        Application.Current.Resuming -= OnRustResuming;
        ElementCompositionPreview.SetElementChildVisual(_rustHost, null);
        _rust?.Dispose();
        _rust = null;
        _rustContainer?.Dispose();
        _rustContainer = null;
        _rustHost.Clear();
        _rustHost.Visibility = Visibility.Collapsed;
        foreach (var part in XamlParts)
        {
            part.Opacity = 1;
            part.IsHitTestVisible = true;
        }
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    /// <summary>The headers and rows as the list has them; an error replaces every row's description, as on the page.</summary>
    private void SendRust()
    {
        if (_rust is not { } rust) return;
        var lines = new List<RustSettingsRows.Line>();
        foreach (var child in _rows.Children)
        {
            switch (child)
            {
                case Button button when _rowLines.TryGetValue(button, out var row):
                    lines.Add(RustSettingsRows.Line.Row(row.Label, row.Value, !row.Destructive, row.Destructive, false,
                        _error ?? row.Description));
                    break;
                case TextBlock header:
                    lines.Add(RustSettingsRows.Line.Header(header.Text));
                    break;
            }
        }
        rust.SetSettings(RustSettingsRows.Json(PageTitle, new RustSettingsRows.Category[] { new(PageTitle, lines) }, single: true));
    }

    /// <summary>RestoreFocus's way while the Rust page is open: focus on the remembered row, in Rust.</summary>
    private bool FocusRust()
    {
        if (_rust is not { } rust || _rustHost is not { } host) return false;
        if (!_active || Prompt.IsOpen) return true;
        var index = _buttons.FindIndex(row => row.Key == _lastKey);
        if (index >= 0) rust.FocusSettings(0, index);
        FocusRetry.Until(this, () => !_active || Prompt.IsOpen
            || (host.Focus(FocusState.Programmatic) && host.FocusState != FocusState.Unfocused));
        return true;
    }

    private void OnRustKey(object sender, Windows.UI.Xaml.Input.KeyRoutedEventArgs e)
    {
        if (Prompt.IsOpen) return;
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case DebugRustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case DebugRustUi.KeyReply.LeaveUp:
                BackBar.FocusFrom(_rustHost!);
                e.Handled = true;
                break;
            case DebugRustUi.KeyReply.LeaveBack:
                // Nothing of Rust's to close: the page's own Back (OnBack) takes the key as before.
                break;
        }
    }

    private void OnRustEvent(DebugRustUi.SettingsEventKind kind, int first, int second, string text)
    {
        if (!_active || _rust is null || first != 0 || second < 0 || second >= _buttons.Count) return;
        var button = _buttons[second].Button;
        switch (kind)
        {
            case DebugRustUi.SettingsEventKind.RowFocus:
                if (_lastKey != _buttons[second].Key && _error is not null)
                {
                    // As the XAML list: moving on clears an error.
                    _error = null;
                    SendRust();
                }
                _lastKey = _buttons[second].Key;
                _rustHost?.FocusChanged(-1, text);
                break;
            case DebugRustUi.SettingsEventKind.Select:
                if (_busy || Prompt.IsOpen || !_rowLines.TryGetValue(button, out var row)) return;
                _lastKey = _buttons[second].Key;
                if (_error is not null)
                {
                    _error = null;
                    SendRust();
                }
                row.Select();
                break;
        }
    }
}
#endif
