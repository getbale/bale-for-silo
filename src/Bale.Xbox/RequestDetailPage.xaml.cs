using Bale.Core;
using Bale.Core.Requests;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>
/// TvRequestDetailScreen.kt: a full-screen detail route with explicit viewer-only actions, drawn by native/bale-ui's
/// Detail page (RequestDetailPage.RustV2.cs). This page keeps the data, every server call (Request, Cancel, Notify),
/// the synopsis reader and navigation.
/// </summary>
public sealed partial class RequestDetailPage : Page, IRestoresFocus, IBackHandler
{
    private RequestDetailEntry? _entry;
    private RequestDetailState? _state;
    private SiloClient? _client;
    private string? _profile;
    private CancellationTokenSource? _load;
    private int _version;
    private bool _active;
    private bool _needFocus = true;
    private bool _restoring;
    private bool _submitting;
    private bool _cancelling;
    private bool _following;
    private string _focusArea = "primary";

    public RequestDetailPage()
    {
        InitializeComponent();
        InitRust();
        Loaded += OnLoaded;
        Unloaded += OnUnloaded;
    }

    protected override void OnNavigatedTo(NavigationEventArgs args)
    {
        base.OnNavigatedTo(args);
        _entry = args.Parameter as RequestDetailEntry;
        _restoring = args.NavigationMode == NavigationMode.Back;
        _focusArea = _restoring ? _entry?.FocusArea ?? "primary" : "primary";
    }

    protected override void OnNavigatedFrom(NavigationEventArgs args)
    {
        if (_entry is { } entry)
        {
            // The journal parameter owns this snapshot, not a static title-keyed cache. The same
            // title can occur more than once in a nested recommendation chain (TvAppNavigation.kt).
            entry.FocusArea = _focusArea;
            entry.RecommendationKey = _rustCard;
        }
        _active = false;
        _load?.Cancel();
        base.OnNavigatedFrom(args);
    }

    private async void OnLoaded(object sender, RoutedEventArgs args)
    {
        _active = true;
        OpenRust();
        await LoadAsync();
    }

    private void OnUnloaded(object sender, RoutedEventArgs args)
    {
        _active = false;
        _version++;
        _load?.Cancel();
        _load?.Dispose();
        _load = null;
        CloseRust();
        _failure.Hide();
    }

    private async Task LoadAsync()
    {
        if (_entry is not { } entry || Session.Client is not { } client) return;
        _client = client;
        _profile = client.ProfileId;
        _load?.Cancel();
        _load?.Dispose();
        var cancellation = new CancellationTokenSource();
        _load = cancellation;
        var version = ++_version;
        if (_state is null) FocusTarget();
        try
        {
#if DEBUG_SERVER
            DebugServer.ThrowIfRequestDetailFaulted();
#endif
            // No action is taken by a read, including on recommendation Back and Retry.
            var state = await client.Requests.LoadDetailAsync(entry.MediaType, entry.TmdbId, forceMine: true, cancellation.Token);
            if (!IsCurrent()) return;
            _state = state;
            ShowRust();
        }
        catch (OperationCanceledException) when (cancellation.IsCancellationRequested) { }
        catch (Exception ex)
        {
            if (!IsCurrent()) return;
            Log.Error("Request detail load", ex);
            if (_state is null)
            {
                ShowRustError(RequestsFeed.ErrorMessage(ex));
                return;
            }
            // A refresh that failed under a page already shown: no action failed, so a toast (ui-components B.3 item 6).
            Toasts.Show(RequestsFeed.ErrorMessage(ex));
        }
        finally { if (IsCurrent() && _needFocus) FocusTarget(); }

        bool IsCurrent() => _active && version == _version && ReferenceEquals(Session.Client, client) && client.ProfileId == _profile;
    }

    private async void OnPrimaryClick()
    {
        if (_submitting || _state is not { } state || _client is not { } client) return;
        if (state.LibraryItemToOpen is { } library)
        {
            DetailRoute.Navigate(Frame, library, state.Detail.MediaType, library);
            return;
        }
        if (state.PrimaryAction != RequestPrimaryAction.Request || !client.Requests.Capability.Enabled) return;
        _submitting = true;
        ShowNotice(null);
        var profile = _profile;
        var result = await client.Requests.CreateAsync(state.Detail);
        _submitting = false;
        if (!IsCurrent(client, profile)) return;
        _state = client.Requests.StateFor(state.Detail);
        ShowRust();
        ShowResult(result);
        if (result.Succeeded || result.Unconfirmed) await LoadAsync();
    }

    private async void OnCancelClick()
    {
        if (_cancelling || _state is not { CanCancel: true, Record: { } record } state || _client is not { } client) return;
        // Like the official detail pill, this explicit press IS confirmation; there is no second dialog.
        _cancelling = true;
        ShowNotice(null);
        var profile = _profile;
        var result = await client.Requests.CancelAsync(record);
        _cancelling = false;
        if (!IsCurrent(client, profile)) return;
        _state = client.Requests.StateFor(state.Detail);
        ShowRust();
        ShowResult(result);
        if (result.Succeeded || result.Unconfirmed) await LoadAsync();
    }

    private async void OnFollowClick()
    {
        if (_following || _state is not { CanFollow: true } state || _client is not { } client) return;
        _following = true;
        ShowNotice(null);
        var profile = _profile;
        var result = await client.Requests.ToggleFollowAsync(state);
        _following = false;
        if (!IsCurrent(client, profile)) return;
        _state = client.Requests.StateFor(state.Detail);
        ShowRust();
        ShowResult(result);
    }

    private bool IsCurrent(SiloClient client, string? profile) => _active && ReferenceEquals(Session.Client, client) && client.ProfileId == profile;

    /// <summary>
    /// ui-pages B.2 item 4: a failed action keeps its caption line under the actions; a done action's message (the
    /// follow toggle's) is a toast and clears the line (ui-components B.3 item 6).
    /// </summary>
    private void ShowResult(RequestMutationResult result)
    {
        if (!result.Succeeded)
        {
            ShowNotice(result.Message);
            return;
        }
        ShowNotice(null);
        if (result.Message is { } message) Toasts.Show(message, kind: ToastKind.Done);
    }

    /// <summary>A failed action's message, last on the details line until the next action (PM-Req-3).</summary>
    private void ShowNotice(string? message)
    {
        _rustAlert = string.IsNullOrEmpty(message) ? null : message;
        ShowRust();
    }

    /// <summary>Back closes the reader first.</summary>
    public bool OnBack() => Reader.Dismiss();

    public void RestoreFocus() { _needFocus = true; FocusTarget(); }

    private void FocusTarget()
    {
        if (_failure.Focus()) { _needFocus = false; return; }
        FocusRust();
    }
}
