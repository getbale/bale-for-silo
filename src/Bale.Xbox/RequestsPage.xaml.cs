using System.Collections.ObjectModel;
using Bale.Core;
using Bale.Core.Requests;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// TvRequestsPage.kt: a secondary shell route with passive preview and row-snapped poster shelves, drawn by the shared
/// Rust landing (RequestsPage.RustV2.cs). This page keeps the feed, timed Select, navigation, toast and action dialog.
/// </summary>
public sealed partial class RequestsPage : Page, IRestoresFocus, IBackHandler
{
    /// <summary>What the page shows: the loading skeleton, the empty state, the rows or the error state.</summary>
    private enum PageState { Loading, Empty, Content, Error }

    private readonly ObservableCollection<RequestRowView> _rows = new();
    private readonly DispatcherTimer _holdTimer = new() { Interval = TimeSpan.FromMilliseconds(500) };
    private CancellationTokenSource? _load;
    private SiloClient? _client;
    private string? _profile;
    private int _version;
    private int _focusVersion;
    private bool _active;
    private bool _updating;
    private bool _leaving;
    private bool _entryPending = true;
    private bool _loading;
    private RequestRowView? _lastRow;
    private RequestCardView? _actionTarget;
    private VirtualKey? _heldKey;
    private bool _longPress;
    private PageState _state = PageState.Loading;
    private string _errorText = string.Empty;

    public RequestsPage()
    {
        InitializeComponent();
        InitRust();
        PreviewKeyDown += OnPreviewKeyDown;
        PreviewKeyUp += OnPreviewKeyUp;
        _holdTimer.Tick += (_, _) =>
        {
            _holdTimer.Stop();
            _longPress = true;
            RustHoldElapsed();
        };
        ActionDialog.Dismissed += () => { _actionTarget = null; _actionStage = ActionStage.None; FocusContent(); };
        ActionDialog.Confirmed += OnActionConfirmed;
        Loaded += OnLoaded;
        Unloaded += OnUnloaded;
    }

    private async void OnLoaded(object sender, RoutedEventArgs args)
    {
        _active = true;
        _leaving = false;
        SyncRust();
        await LoadAsync();
    }

    private void OnUnloaded(object sender, RoutedEventArgs args)
    {
        _active = false;
#if DEBUG_SERVER
        DebugRequestsSample.Active = false;
#endif
        _version++;
        _focusVersion++;
        _load?.Cancel();
        _load?.Dispose();
        _load = null;
        CancelPress();
        ActionDialog.Hide();
        CloseRust();
        _failure.Hide();
    }

    private async Task LoadAsync()
    {
        if (Session.Client is not { } client) return;
        if (!ReferenceEquals(_client, client) || _profile != client.ProfileId)
        {
            _rows.Clear();
            _lastRow = null;
            _entryPending = true;
        }
        _client = client;
        _profile = client.ProfileId;
        _load?.Cancel();
        _load?.Dispose();
        var cancellation = new CancellationTokenSource();
        _load = cancellation;
        var version = ++_version;
        _loading = true;
        if (_rows.Count == 0) ShowState(PageState.Loading);
        try
        {
#if DEBUG_SERVER
            var sample = DebugRequestsSample.Active;
            var empty = !sample && DebugServer.TakeRequestsEmptyOrThrow();
            var rows = sample ? DebugRequestsSample.Rows()
                : empty ? Array.Empty<RequestRow>() : await client.Requests.LoadAsync(cancellation.Token);
#else
            var rows = await client.Requests.LoadAsync(cancellation.Token);
#endif
            if (!IsCurrent()) return;
            UpdateRows(rows);
            ShowState(_rows.Count == 0 ? PageState.Empty : PageState.Content);
        }
        catch (OperationCanceledException) when (cancellation.IsCancellationRequested) { }
        catch (Exception ex)
        {
            if (!IsCurrent()) return;
            Log.Error("Requests load", ex);
            if (_rows.Count == 0)
            {
                _errorText = RequestsFeed.ErrorMessage(ex);
                ShowState(PageState.Error);
            }
            else ShowToast(RequestsFeed.ErrorMessage(ex));
        }
        finally
        {
            if (IsCurrent())
            {
                _loading = false;
                if (_entryPending) FocusContent();
            }
        }

        bool IsCurrent() => _active && version == _version && ReferenceEquals(client, Session.Client) && client.ProfileId == _profile;
    }

    private void UpdateRows(IReadOnlyList<RequestRow> rows)
    {
        _rustHeroes.Clear();
        _rustRowsJson = null;
        _rustHeroVersion++;
        _updating = true;
        try
        {
            var index = 0;
            foreach (var row in rows)
            {
                var existing = _rows.Skip(index).FirstOrDefault(view => view.Key == row.Key);
                if (existing is null) _rows.Insert(index, new RequestRowView(row));
                else
                {
                    var previous = _rows.IndexOf(existing);
                    if (previous != index) _rows.Move(previous, index);
                    existing.Update(row);
                }
                index++;
            }
            while (_rows.Count > index) _rows.RemoveAt(_rows.Count - 1);
            if (_lastRow is not null && !_rows.Contains(_lastRow)) _lastRow = _rows.FirstOrDefault();
        }
        finally { _updating = false; }
    }

    private void ShowState(PageState state)
    {
        _state = state;
        SyncRust();
        if (_active && _entryPending) FocusContent();
    }

    private void OnPreviewKeyDown(object sender, KeyRoutedEventArgs args)
    {
        try
        {
            if (RustPreviewKeyDown(args) || ActionDialog.IsOpen) return;
            // Up from the failure state's Retry goes to the top bar, as Up from the page does.
            if (_failure.IsShown && args.Key is VirtualKey.Up or VirtualKey.GamepadDPadUp or VirtualKey.GamepadLeftThumbstickUp)
            {
                args.Handled = true;
                _entryPending = false;
                ShellPage.Current?.FocusRequestsAvatar();
            }
        }
        catch (Exception ex) { args.Handled = true; Log.Error("Requests keys", ex); }
    }

    private void OnPreviewKeyUp(object sender, KeyRoutedEventArgs args) => RustPreviewKeyUp(args);

    private void CancelPress() { _holdTimer.Stop(); _heldKey = null; _rustPressed = null; _longPress = false; }

    private void OpenCard(RequestCardView card)
    {
        if (ActionDialog.IsOpen || _leaving) return;
#if DEBUG_SERVER
        if (DebugRequestsSample.Active)
        {
            ShowToast(DebugRequestsSample.NothingSent);
            return;
        }
#endif
        if (card.Item.LibraryItemToOpen is { } library)
        {
            _leaving = true;
            ShellPage.Current?.OpenDetail(library, card.Item.MediaType);
        }
        else if (RequestPresentation.CanRequest(card.Item.MediaType))
        {
            _leaving = true;
            ShellPage.Current?.OpenRequestDetail(new RequestDetailEntry(card.Item.MediaType, card.Item.TmdbId));
        }
        else ShowToast("Request details for this media type are not available on TV yet");
    }

    /// <summary>Which step of the long-press dialog is open (TvRequestsPage.kt actionTarget / removeTarget).</summary>
    private enum ActionStage { None, Cancel, Remove, ConfirmRemove }
    private ActionStage _actionStage;

    private void ShowActions(RequestCardView card)
    {
        if (card.Item.Record is not { } record || _client is not { } client) return;
        // TvRequestItem.actions: Cancel on a pending request, Remove on a failed one that delivered nothing.
        _actionStage = client.Requests.CanCancel(record) ? ActionStage.Cancel
            : client.Requests.CanRemove(record) ? ActionStage.Remove : ActionStage.None;
#if DEBUG_SERVER
        // The sample's server has no Requests: the dialog follows the record alone.
        if (DebugRequestsSample.Active)
            _actionStage = RequestPresentation.Progress(record).Display == RequestDisplay.Pending ? ActionStage.Cancel
                : RequestPresentation.IsRemovableFailure(record) ? ActionStage.Remove : ActionStage.None;
#endif
        if (_actionStage == ActionStage.None) return;
        _actionTarget = card;
        ActionDialog.Show(card.Item.Title, card.Item.Progress!.LongLabel,
            _actionStage == ActionStage.Cancel ? "Cancel Request" : RequestPresentation.RemoveConfirm, "Close");
    }

    private void OnActionConfirmed()
    {
        var stage = _actionStage;
        _actionStage = ActionStage.None;
        switch (stage)
        {
            case ActionStage.Cancel:
                OnCancelConfirmed();
                break;
            case ActionStage.Remove when _actionTarget is { } card:
                // Keep request comes first and takes focus, so a stray Select deletes nothing.
                _actionStage = ActionStage.ConfirmRemove;
                ActionDialog.Show(RequestPresentation.RemoveTitle, RequestPresentation.RemoveMessage(card.Item.Title),
                    RequestPresentation.RemoveConfirm, RequestPresentation.RemoveKeep);
                break;
            case ActionStage.ConfirmRemove:
                OnRemoveConfirmed();
                break;
            default:
                _actionTarget = null;
                FocusContent();
                break;
        }
    }

    /// <summary>
    /// MyRequestsViewModel.removeFailed: one DELETE, then the list is read again so the row shows what happened.
    /// An uncertain answer whose re-read no longer lists the request still says "Request removed".
    /// </summary>
    private async void OnRemoveConfirmed()
    {
        var record = _actionTarget?.Item.Record;
        _actionTarget = null;
#if DEBUG_SERVER
        if (DebugRequestsSample.Active)
        {
            FocusContent();
            ShowToast(DebugRequestsSample.NothingSent);
            return;
        }
#endif
        if (record is null || _client is not { } client) return;
        var profile = _profile;
        FocusContent();
        var result = await client.Requests.RemoveFailedAsync(record);
        if (!_active || !ReferenceEquals(client, Session.Client) || profile != client.ProfileId) return;
        _entryPending = true;
        await LoadAsync();
        if (!_active || !ReferenceEquals(client, Session.Client) || profile != client.ProfileId) return;
        var listed = _rows.Any(row => row.Cards.Any(card => card.Item.Record?.Id == record.Id));
        var message = result.Unconfirmed && !listed ? RequestPresentation.Removed : result.Message;
        if (message is not null) ShowToast(message, result.Succeeded || message == RequestPresentation.Removed ? ToastKind.Done : ToastKind.Info);
    }

    private async void OnCancelConfirmed()
    {
        var record = _actionTarget?.Item.Record;
        _actionTarget = null;
#if DEBUG_SERVER
        if (DebugRequestsSample.Active)
        {
            FocusContent();
            ShowToast(DebugRequestsSample.NothingSent);
            return;
        }
#endif
        if (record is null || _client is not { } client) return;
        var profile = _profile;
        FocusContent();
        var result = await client.Requests.CancelAsync(record);
        if (!_active || !ReferenceEquals(client, Session.Client) || profile != client.ProfileId) return;
        if (result.Message is { } message) ShowToast(message, result.Succeeded ? ToastKind.Done : ToastKind.Info);
        // One read settles a write when possible; this never retries the POST.
        _entryPending = true;
        await LoadAsync();
    }

#if DEBUG_SERVER
    internal void DebugShowToast() => ShowToast(RequestPresentation.Removed, ToastKind.Done);
#endif

    /// <summary>The shared toast (ui-components B.3 item 6); TvRequestsPage.kt's snackbar messages.</summary>
    private static void ShowToast(string message, ToastKind kind = ToastKind.Info) => Toasts.Show(message, kind: kind);

    public void FocusContent(bool first = false)
    {
        // A loading placeholder owns focus now, but the completed read must hand it to content.
        _entryPending = _loading;
        if (!_active) { _entryPending = true; return; }
        var version = ++_focusVersion;
        FocusRetry.Until(this, () =>
        {
            if (!_active || _leaving || version != _focusVersion || ActionDialog.IsOpen) return true;
            if (_failure.IsShown) return _failure.Focus();
            return FocusRust(first);
        });
    }

    internal async void EnterFromMenu()
    {
        _lastRow = null;
        foreach (var row in _rows) row.LastFocused = null;
        FocusContent(first: true);
        _entryPending = true;
        await LoadAsync();
    }

    public void RestoreFocus()
    {
        _entryPending = true;
        _leaving = false;
        FocusContent();
    }

    public bool OnBack() => ActionDialog.Dismiss();
    private async void OnRetry() { _entryPending = true; await LoadAsync(); }
}
