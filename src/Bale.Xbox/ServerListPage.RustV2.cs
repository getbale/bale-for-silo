using Bale.Core.Settings;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Hosting;

namespace Bale.Xbox;

/// <summary>
/// Settings › Accounts drawn by native/bale-ui in Host as Settings' one-column page: the title, the server headers, the
/// rows and the description. This page keeps the rows, their actions and focus memory; Rust moves focus inside the page.
/// A failed open shows the error state (RustPageFailure, behavior-spec ST-6). The confirmations stay this page's dialogs.
/// </summary>
public sealed partial class ServerListPage
{
    private RustPageFailure _failure = null!;
    private ContainerVisual? _rustContainer;
    private RustUi? _rust;
    private bool _rustEventsAttached;
    // SyncRust came before the page had a size: the first SizeChanged opens the page.
    private bool _rustWaitingForSize;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private void InitRust()
    {
        _failure = new RustPageFailure(Root, Host, RestoreFocus);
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

    /// <summary>Opens the Rust page once the page has a size, then sends the rows.</summary>
    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!_active || _failure.IsShown) return;
        if (_rust is null && (Root.ActualWidth < 1 || Root.ActualHeight < 1))
        {
            // Called from OnNavigatedTo before layout: open on the first real size, then take focus into Rust.
            if (!_rustWaitingForSize)
            {
                _rustWaitingForSize = true;
                Root.SizeChanged += OnRustFirstSize;
            }
            return;
        }
        if (_rust is null)
        {
            var compositor = Window.Current.Compositor;
            _rustContainer = compositor.CreateContainerVisual();
            var container = _rustContainer;
            _rust = RustPageFailure.Open(() => RustUi.OpenSettings(compositor, container, (float)Root.ActualWidth,
                (float)Root.ActualHeight, PixelScale, OnRustEvent));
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
    }

    private void OnRustFirstSize(object sender, SizeChangedEventArgs e)
    {
        if (e.NewSize.Width < 1 || e.NewSize.Height < 1) return;
        Root.SizeChanged -= OnRustFirstSize;
        _rustWaitingForSize = false;
        if (_active) RestoreFocus();
    }

    private void CloseRust()
    {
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

    /// <summary>The headers and rows; an error replaces every row's description, as the XAML list did.</summary>
    private void SendRust()
    {
        if (_rust is not { } rust) return;
        var lines = new List<RustSettingsRows.Line>();
        foreach (var (header, row) in _lines)
        {
            if (row is not null)
                lines.Add(RustSettingsRows.Line.Row(row.Label, row.Value, !row.Destructive, row.Destructive, false,
                    _error ?? row.Description));
            else lines.Add(RustSettingsRows.Line.Header(header!));
        }
        rust.SetSettings(RustSettingsRows.Json(PageTitle, new RustSettingsRows.Category[] { new(PageTitle, lines) }, single: true));
    }

    private void OnRustKey(object sender, Windows.UI.Xaml.Input.KeyRoutedEventArgs e)
    {
        if (Prompt.IsOpen) return;
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case RustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveUp:
                BackBar.FocusFrom(Host);
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveBack:
                // Nothing of Rust's to close: the page's own Back (OnBack) takes the key.
                break;
        }
    }

    private void OnRustEvent(RustUi.SettingsEventKind kind, int first, int second, string text)
    {
        if (!_active || _rust is null || first != 0 || second < 0 || second >= _rows.Count) return;
        var row = _rows[second];
        switch (kind)
        {
            case RustUi.SettingsEventKind.RowFocus:
                if (_lastKey != row.Key && _error is not null)
                {
                    // As the XAML list did: moving on clears an error.
                    _error = null;
                    SendRust();
                }
                _lastKey = row.Key;
                Host.FocusChanged(-1, text);
                break;
            case RustUi.SettingsEventKind.Select:
                if (_busy || Prompt.IsOpen) return;
                _lastKey = row.Key;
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
