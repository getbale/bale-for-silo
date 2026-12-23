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
/// Detail page (RequestDetailPage.RustV2.cs). This page keeps the title, starts every server call (Request, Cancel,
/// Notify), and has the synopsis reader and navigation.
/// </summary>
public sealed partial class RequestDetailPage : Page, IRestoresFocus, IBackHandler
{
    private RequestDetailEntry? _entry;
    private RequestDetail? _title;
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
        _title?.Dispose();
        _title = null;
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
        if (_title is null) FocusTarget();
        try
        {
#if DEBUG_SERVER
            DebugServer.ThrowIfRequestDetailFaulted();
#endif
            // No action is taken by a read, including on recommendation Back and Retry.
            var title = await client.Requests.LoadDetailAsync(entry.MediaType, entry.TmdbId, forceMine: true, cancellation.Token);
            if (!IsCurrent())
            {
                title.Dispose();
                return;
            }
            if (_title is null) _title = title;
            else _title.Renew(title);
            ShowRust();
        }
        catch (OperationCanceledException) when (cancellation.IsCancellationRequested) { }
        catch (Exception ex)
        {
            if (!IsCurrent()) return;
            Log.Error("Request detail load", ex);
            if (_title is null)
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
        if (_submitting || _title is not { } title || _client is not { } client) return;
        if (_rustDrawn?.Library is { } library)
        {
            DetailRoute.Navigate(Frame, library);
            return;
        }
        if (!client.Requests.Capability.Enabled) return;
        if (title.NewRequest() is not { } request)
        {
            // Requested meanwhile, from another page: this one shows that now.
            ShowNotice(null);
            return;
        }
        _submitting = true;
        ShowNotice(null);
        var profile = _profile;
        var result = await client.Requests.CreateAsync(request);
        _submitting = false;
        if (!IsCurrent(client, profile)) return;
        ShowRust();
        ShowResult(result);
        if (result.Succeeded || result.Unconfirmed) await LoadAsync();
    }

    private async void OnCancelClick()
    {
        if (_cancelling || _rustDrawn?.Cancel is not { } request || _client is not { } client) return;
        // Like the official detail pill, this explicit press IS confirmation; there is no second dialog.
        _cancelling = true;
        ShowNotice(null);
        var profile = _profile;
        var result = await client.Requests.CancelAsync(request);
        _cancelling = false;
        if (!IsCurrent(client, profile)) return;
        ShowRust();
        ShowResult(result);
        if (result.Succeeded || result.Unconfirmed) await LoadAsync();
    }

    private async void OnFollowClick()
    {
        if (_following || _title is not { } title || _client is not { } client
            || _rustDrawn?.Actions.FirstOrDefault(action => action.Kind == "follow") is not { } follow) return;
        _following = true;
        ShowNotice(null);
        var profile = _profile;
        var result = await client.Requests.FollowAsync(title, on: !follow.On);
        _following = false;
        if (!IsCurrent(client, profile)) return;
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
