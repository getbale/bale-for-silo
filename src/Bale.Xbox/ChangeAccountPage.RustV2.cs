using Bale.Core.Connection;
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
/// The debug switch `rust-settings` (RustSettingsSwitch) on Change account (slice 5b): native/bale-ui draws the title, the
/// server pills and the shown server's account rows as Settings' page in its accounts mode; the XAML columns stay built,
/// invisible, and keep every action. The error line stays in XAML for its assertive live announcement.
/// </summary>
public sealed partial class ChangeAccountPage
{
    private RustGridHost? _rustHost;
    private ContainerVisual? _rustContainer;
    private RustUi? _rust;
    private RustSurface? _rustError;

#if DEBUG_SERVER
    internal string DebugRustError => RustSurface.DebugLine("error", _rustError, ErrorText.Text);

    internal void DebugShowAccountError() => ShowAccountError();
#endif

    private void ShowAccountError()
    {
        ErrorText.Visibility = Visibility.Visible;
        if (_rust is { IsOpen: true })
            (_rustError ??= new RustSurface(ErrorText, before: LeavePromptHost)).Show();
    }

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private IEnumerable<FrameworkElement> XamlParts => _columnHosts.Append(Title);

    /// <summary>Opens or closes the Rust page as the switch is now, then sends the servers and accounts.</summary>
    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!RustSettingsSwitch.Enabled || !_active)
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
                    Title = Title.Text,
                };
                _rustHost.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
                _rustHost.KeyDown += OnRustKey;
                _rustHost.KeyUp += (_, e) =>
                {
                    if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
                };
                _rustHost.GotFocus += (_, _) => _rust?.SetFocused(true);
                _rustHost.LostFocus += (_, _) => _rust?.SetFocused(false);
                // Outside Root (its PreviewKeyDown moves the XAML focus), under the leave dialog.
                PageRoot.Children.Insert(PageRoot.Children.IndexOf(LeavePromptHost), _rustHost);
            }
            _rustHost.Visibility = Visibility.Visible;
            var compositor = Window.Current.Compositor;
            _rustContainer = compositor.CreateContainerVisual();
            _rust = RustUi.OpenSettings(compositor, _rustContainer, (float)PageRoot.ActualWidth, (float)PageRoot.ActualHeight,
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
        if (ErrorText.Visibility == Visibility.Visible) ShowAccountError();
    }

    private void CloseRust()
    {
        _rustError?.Dispose();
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

    /// <summary>Every server with its accounts and "Add an account", then "Add a server".</summary>
    private void SendRust()
    {
        if (_rust is not { } rust) return;
        var openId = Servers.ActiveAccount?.Id;
        var categories = new List<RustSettingsRows.Category>();
        foreach (var group in _groups)
        {
            var lines = new List<RustSettingsRows.Line>();
            foreach (var account in group.Accounts)
                lines.Add(RustSettingsRows.Line.AccountRow(account.DisplayName, DetailLine(account) ?? string.Empty,
                    AccountsSettings.AccountInitial(account.DisplayName), account.Id == openId));
            lines.Add(RustSettingsRows.Line.AccountRow("Add an account", string.Empty, null, current: false));
            categories.Add(new(group.Server.DisplayName, lines));
        }
        categories.Add(new("Add a server", new List<RustSettingsRows.Line>(), Plus: true));
        rust.SetSettings(RustSettingsRows.Json(Title.Text, categories, accounts: true));
    }

    /// <summary>Where <see cref="_lastFocused"/> is in the Rust page: a server (row -1) or one of the shown server's rows.</summary>
    private (int Category, int Row)? RustPlace()
    {
        if (_lastFocused is not { } focused) return null;
        if (ReferenceEquals(focused, _addServer)) return (_groups.Count, -1);
        var rail = _rail.FindIndex(pair => ReferenceEquals(pair.Row, focused));
        if (rail >= 0) return (rail, -1);
        var pane = _pane.IndexOf(focused);
        var shown = _groups.ToList().FindIndex(g => g.Server.Id == _shownServerId);
        return pane >= 0 && shown >= 0 ? (shown, pane) : null;
    }

    /// <summary>RestoreFocus's way while the Rust page is open.</summary>
    private bool FocusRust()
    {
        if (_rust is not { } rust || _rustHost is not { } host) return false;
        if (RustPlace() is { } place) rust.FocusSettings(place.Category, place.Row);
        FocusRetry.Until(this, () => !_active || LeavePromptHost.IsOpen
            || (host.Focus(FocusState.Programmatic) && host.FocusState != FocusState.Unfocused));
        return true;
    }

    /// <summary>OnBack's way at the root while Rust has focus: a row returns to its server, a server asks to leave.</summary>
    private bool BackRust()
    {
        if (_rust is not { } rust || _rustHost?.FocusState is null or FocusState.Unfocused) return false;
        var reply = rust.Key(VirtualKey.Escape, down: true, repeat: false);
        rust.Key(VirtualKey.Escape, down: false, repeat: false);
        if (reply == RustUi.KeyReply.LeaveBack) LeavePromptHost.Show();
        return true;
    }

    private void OnRustKey(object sender, Windows.UI.Xaml.Input.KeyRoutedEventArgs e)
    {
        if (LeavePromptHost.IsOpen) return;
        // Back goes through OnBack (BackRust), as the page's own Back.
        if (e.OriginalKey is VirtualKey.Escape or VirtualKey.GamepadB) return;
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case RustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveUp:
                BackBar.FocusFrom(_rustHost!);
                e.Handled = true;
                break;
        }
    }

    private void OnRustEvent(RustUi.SettingsEventKind kind, int first, int second, string text)
    {
        if (!_active || _rust is null || first < 0 || first > _groups.Count) return;
        var group = first < _groups.Count ? _groups[first] : null;
        switch (kind)
        {
            case RustUi.SettingsEventKind.CategoryFocus:
                if (group is null) _lastFocused = _addServer;
                else
                {
                    if (group.Server.Id != _shownServerId) ShowServer(group.Server.Id);
                    _lastFocused = ShownRailRow();
                }
                _rustHost?.FocusChanged(-1, text);
                break;
            case RustUi.SettingsEventKind.RowFocus:
                if (group is not null && group.Server.Id != _shownServerId) ShowServer(group.Server.Id);
                if (second >= 0 && second < _pane.Count) _lastFocused = _pane[second];
                _rustHost?.FocusChanged(-1, text);
                break;
            case RustUi.SettingsEventKind.Select:
                if (group is null)
                {
                    if (second < 0) OnAddServer();
                }
                else if (second >= 0 && second < group.Accounts.Count) OnAccountChosen(group.Accounts[second]);
                else if (second == group.Accounts.Count) OnAddAccount(group.Server);
                break;
        }
    }
}
