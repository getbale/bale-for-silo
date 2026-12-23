using Bale.Core.Connection;
using Bale.Core.Layout;
using Bale.Core.Settings;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.System;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Hosting;

namespace Bale.Xbox;

/// <summary>
/// Change account drawn by native/bale-ui in Host as Settings' page in its accounts mode: the title, the server pills and
/// the shown server's account rows. This page keeps the servers, the actions and focus memory; Rust moves focus inside
/// the page. The error line stays in XAML for its assertive live announcement and Rust draws it over its slot. A failed
/// open shows the error state (RustPageFailure, behavior-spec ST-6).
/// </summary>
public sealed partial class ChangeAccountPage
{
    private const string PageTitle = "Change account";

    private RustPageFailure _failure = null!;
    private ContainerVisual? _rustContainer;
    private RustUi? _rust;
    private RustSurface? _rustError;
    private bool _rustEventsAttached;
    // SyncRust came before the page had a size: the first SizeChanged opens the page.
    private bool _rustWaitingForSize;

#if DEBUG_SERVER
    internal string DebugRustError => RustSurface.DebugLine("error", _rustError, ErrorText.Text);

    internal void DebugShowAccountError() => ShowAccountError();
#endif

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private void InitRust()
    {
        var tokens = LayoutV2.Tokens;
        var layout = ProfilesLayout.Xbox;
        ErrorText.FontFamily = LayoutV2.Inter;
        LayoutV2.TextLine(ErrorText, tokens.Caption);
        ErrorText.Foreground = PillChrome.Brush(LayoutColors.DestructiveOnDark);
        // In the gap over the accounts, clear of both columns.
        ErrorText.VerticalAlignment = VerticalAlignment.Top;
        ErrorText.Margin = new Thickness(layout.AccountsLeft, layout.AccountsTop - tokens.GapLarge, 0, 0);
        ErrorText.Width = tokens.ContentRight - layout.AccountsLeft;

        _failure = new RustPageFailure(PageRoot, Host, RestoreFocus);
        Host.Title = PageTitle;
        Host.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
        Host.KeyDown += OnRustKey;
        Host.KeyUp += (_, e) =>
        {
            if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
        };
        Host.GotFocus += (_, _) => _rust?.SetFocused(true);
        Host.LostFocus += (_, _) => _rust?.SetFocused(false);
    }

    private void ShowAccountError()
    {
        ErrorText.Visibility = Visibility.Visible;
        if (_rust is { IsOpen: true })
            (_rustError ??= new RustSurface(ErrorText, before: LeavePromptHost)).Show();
    }

    /// <summary>Opens the Rust page once the page has a size, then sends the servers and accounts.</summary>
    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!_active || _failure.IsShown) return;
        if (_rust is null && (PageRoot.ActualWidth < 1 || PageRoot.ActualHeight < 1))
        {
            // Called from OnNavigatedTo before layout: open on the first real size, then take focus into Rust.
            if (!_rustWaitingForSize)
            {
                _rustWaitingForSize = true;
                PageRoot.SizeChanged += OnRustFirstSize;
            }
            return;
        }
        if (_rust is null)
        {
            var compositor = Window.Current.Compositor;
            _rustContainer = compositor.CreateContainerVisual();
            var container = _rustContainer;
            _rust = RustPageFailure.Open(() => RustUi.OpenSettings(compositor, container, (float)PageRoot.ActualWidth,
                (float)PageRoot.ActualHeight, PixelScale, OnRustEvent));
            if (_rust is null)
            {
                CloseRust();
                _failure.Show();
                return;
            }
            ElementCompositionPreview.SetElementChildVisual(Host, _rustContainer);
            _rust.SetFocused(Host.FocusState != FocusState.Unfocused);
            Application.Current.Suspending += OnRustSuspending;
            Application.Current.Resuming += OnRustResuming;
            _rustEventsAttached = true;
        }
        SendRust();
        if (ErrorText.Visibility == Visibility.Visible) ShowAccountError();
    }

    private void OnRustFirstSize(object sender, SizeChangedEventArgs e)
    {
        if (e.NewSize.Width < 1 || e.NewSize.Height < 1) return;
        PageRoot.SizeChanged -= OnRustFirstSize;
        _rustWaitingForSize = false;
        if (_active) RestoreFocus();
    }

    private void CloseRust()
    {
        _rustError?.Dispose();
        _rustError = null;
        if (_rustEventsAttached)
        {
            Application.Current.Suspending -= OnRustSuspending;
            Application.Current.Resuming -= OnRustResuming;
            _rustEventsAttached = false;
        }
        ElementCompositionPreview.SetElementChildVisual(Host, null);
        _rust?.Dispose();
        _rust = null;
        _rustContainer?.Dispose();
        _rustContainer = null;
        Host.Clear();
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
        rust.SetSettings(RustSettingsRows.Json(PageTitle, categories, accounts: true));
    }

    /// <summary>OnBack's way at the root while Rust has focus: a row returns to its server, a server asks to leave.</summary>
    private bool BackRust()
    {
        if (_rust is not { } rust || Host.FocusState == FocusState.Unfocused) return false;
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
                BackBar.FocusFrom(Host);
                e.Handled = true;
                break;
        }
    }

    private void KeepPlace(int category, int row)
    {
        _place = (category, row);
        _lastKey = AccountsSettings.PlaceKey(_groups, category, row);
    }

    private void OnRustEvent(RustUi.SettingsEventKind kind, int first, int second, string text)
    {
        if (!_active || _rust is null || first < 0 || first > _groups.Count) return;
        var group = first < _groups.Count ? _groups[first] : null;
        switch (kind)
        {
            case RustUi.SettingsEventKind.CategoryFocus:
                KeepPlace(first, -1);
                Host.FocusChanged(-1, text);
                break;
            case RustUi.SettingsEventKind.RowFocus:
                if (group is null || second < 0 || second > group.Accounts.Count) return;
                KeepPlace(first, second);
                Host.FocusChanged(-1, text);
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
