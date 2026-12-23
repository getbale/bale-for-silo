using Bale.Core;
using Bale.Core.Requests;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>
/// TvRequestsPage.kt: a secondary shell route with passive preview and row-snapped poster shelves, drawn by the shared
/// Rust landing (RequestsPage.RustV2.cs). This page keeps loading, timed Select, navigation, toast and action dialog.
/// </summary>
public sealed partial class RequestsPage : Page, IRestoresFocus, IBackHandler
{
    /// <summary>What the page shows: the loading skeleton, the empty state, the rows or the error state.</summary>
    private enum PageState { Loading, Empty, Content, Error }

    /// <summary>Null while there are none.</summary>
    private RequestRows? _rows;
    private RequestsFocus _focus = RequestsFocus.First;
    private readonly DispatcherTimer _holdTimer = new() { Interval = TimeSpan.FromMilliseconds(500) };
    private CancellationTokenSource? _load;
    private SiloClient? _client;
    private string? _profile;
    private int _version;
    private int _focusVersion;
    private bool _active;
    private bool _leaving;
    private bool _entryPending = true;
    private bool _loading;
    private RequestCard? _actionTarget;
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

    /// <summary>The shell shows another page, and a new one when Requests is chosen again. Under a title's page this one stays.</summary>
    protected override void OnNavigatedFrom(NavigationEventArgs args)
    {
        _version++;
        _load?.Cancel();
        ShowRows(null);
        base.OnNavigatedFrom(args);
    }

    private async Task LoadAsync()
    {
        if (Session.Client is not { } client) return;
        if (!ReferenceEquals(_client, client) || _profile != client.ProfileId)
        {
            ShowRows(null);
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
        if (_rows is null) ShowState(PageState.Loading);
        try
        {
            var rows = await ReadRowsAsync(client, cancellation.Token);
            if (!IsCurrent())
            {
                rows?.Dispose();
                return;
            }
            ShowRows(rows);
            ShowState(_rows is null ? PageState.Empty : PageState.Content);
        }
        catch (OperationCanceledException) when (cancellation.IsCancellationRequested) { }
        catch (Exception ex)
        {
            if (!IsCurrent()) return;
            Log.Error("Requests load", ex);
            if (_rows is null)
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

    private static async Task<RequestRows?> ReadRowsAsync(SiloClient client, CancellationToken cancellationToken)
    {
#if DEBUG_SERVER
        if (DebugRequestsSample.Active) return await client.Requests.SampleAsync();
        if (DebugServer.TakeRequestsEmptyOrThrow()) return null;
#endif
        return await client.Requests.LoadAsync(cancellationToken);
    }

    /// <summary>Takes the place of the rows before, focus where it was. They are drawn with the page's next state.</summary>
    private void ShowRows(RequestRows? rows)
    {
        if (rows is { Rows.Count: 0 })
        {
            rows.Dispose();
            rows = null;
        }
        _focus = rows?.Focus(_focus) ?? _focus.Restarted();
        _rows?.Dispose();
        _rows = rows;
        ForgetRustDrawing();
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

    private void OpenCard(RequestCard card)
    {
        if (ActionDialog.IsOpen || _leaving) return;
#if DEBUG_SERVER
        if (DebugRequestsSample.Active)
        {
            ShowToast(DebugRequestsSample.NothingSent);
            return;
        }
#endif
        if (card.Library is { } library)
        {
            _leaving = true;
            ShellPage.Current?.OpenDetail(library);
        }
        else if (card.HasRequestPage)
        {
            _leaving = true;
            ShellPage.Current?.OpenRequestDetail(new RequestDetailEntry(card.Type, card.TmdbId));
        }
        else ShowToast("Request details for this media type are not available on TV yet");
    }

    /// <summary>Which step of the long-press dialog is open (TvRequestsPage.kt actionTarget / removeTarget).</summary>
    private enum ActionStage { None, Cancel, Remove, ConfirmRemove }
    private ActionStage _actionStage;

    private void ShowActions(RequestCard card)
    {
        // TvRequestItem.actions: Cancel on a pending request, Remove on a failed one that delivered nothing.
        if (card.Offer is not { } offer)
        {
            _actionStage = ActionStage.None;
            return;
        }
        _actionStage = offer.Action == RequestOffer.Cancel ? ActionStage.Cancel : ActionStage.Remove;
        _actionTarget = card;
        ActionDialog.Show(card.Title, offer.Status,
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
                ActionDialog.Show(RequestPresentation.RemoveTitle, RequestPresentation.RemoveMessage(card.Title),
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
        var request = _actionTarget?.Offer?.Id;
        _actionTarget = null;
#if DEBUG_SERVER
        if (DebugRequestsSample.Active)
        {
            FocusContent();
            ShowToast(DebugRequestsSample.NothingSent);
            return;
        }
#endif
        if (request is null || _client is not { } client) return;
        var profile = _profile;
        FocusContent();
        var result = await client.Requests.RemoveFailedAsync(request);
        if (!_active || !ReferenceEquals(client, Session.Client) || profile != client.ProfileId) return;
        _entryPending = true;
        await LoadAsync();
        if (!_active || !ReferenceEquals(client, Session.Client) || profile != client.ProfileId) return;
        var listed = _rows?.Lists(request) == true;
        var message = result.Unconfirmed && !listed ? RequestPresentation.Removed : result.Message;
        if (message is not null) ShowToast(message, result.Succeeded || message == RequestPresentation.Removed ? ToastKind.Done : ToastKind.Info);
    }

    private async void OnCancelConfirmed()
    {
        var request = _actionTarget?.Offer?.Id;
        _actionTarget = null;
#if DEBUG_SERVER
        if (DebugRequestsSample.Active)
        {
            FocusContent();
            ShowToast(DebugRequestsSample.NothingSent);
            return;
        }
#endif
        if (request is null || _client is not { } client) return;
        var profile = _profile;
        FocusContent();
        var result = await client.Requests.CancelAsync(request);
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
        _focus = _focus.Restarted();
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
