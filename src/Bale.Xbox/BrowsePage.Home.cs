using Bale.Core;
using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.ApplicationModel;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

public sealed partial class BrowsePage
{
    private readonly HomeFeedState _homeState = new();
    private SiloClient? _homeClient;
    private string? _homeProfile;
    private CancellationTokenSource? _homeLoad;
    private HomeLoadRequest? _homeRequest;
    private HomeWatchState? _homeWatch;
    private Window? _homeWindow;
    private bool _homeActive;
    private bool _homeSuspended;
    private bool _homeReturnPending;
    private int _homeReturnVersion;
    private bool _homeEntryFocusPending;
    private int _homeEntryFocusVersion;

    private bool IsHome => _libraryId is null && !_forYou;
    private bool CanFocusHome => _homeActive && _isLoaded && _homeState.IsShown;

    private async Task LoadHomeAsync(HomeLoadRequest request)
    {
        if (Session.Client is not { } client) return;
        var profileId = client.ProfileId;
        _homeClient = client;
        _homeProfile = profileId;
        _homeState.SetLayout(HomeSectionSettings.Load(client));
        using var load = new CancellationTokenSource();
        _homeLoad = load;
        _homeRequest = request;
        if (!request.Quiet)
        {
            _homeEntryFocusPending = true;
            _homeEntryFocusVersion = _focusVersion;
        }
        var status = _homeState.Status;
        SetLoadState(status == HomeFeedStatus.Loading ? "LoadingState" : status.ToString());
        Log.Info(request.Quiet ? "Home: quiet refresh" : "Home: load");

        bool OwnsHome() => IsHome && ReferenceEquals(client, Session.Client) && client.ProfileId == profileId;
        bool IsCurrent() => OwnsHome() && !load.IsCancellationRequested && _homeState.IsCurrent(request);
        try
        {
#if DEBUG_SERVER
            var empty = DebugServer.TakeHomeEmptyOrThrow();
            // Re-entry ablations "read" and "apply" act on a returning Home's quiet reads only (docs/ui-memory.md):
            // read=off keeps the rows Home has (no request, nothing to apply); apply=off reads but leaves the views.
            var read = !request.Quiet || !DebugReentryOff("read");
            var apply = read && (!request.Quiet || !DebugReentryOff("apply"));
            if (read) DebugUiMemory.State.Count(DebugUiCounter.HomeRead);
            var rows = !read ? _homeState.AvailableRows : empty ? Array.Empty<MediaRow>()
                : await client.Browse.LoadHomeAsync(LayoutV2.LandingArtwork, load.Token);
#else
            const bool empty = false;
            var rows = empty ? Array.Empty<MediaRow>() : await client.Browse.LoadHomeAsync(LayoutV2.LandingArtwork, load.Token);
#endif
            if (!IsCurrent()) return;

            // An initial read may finish beneath Settings. Project the latest device choice, not
            // the preference captured before the editor's immediate saves.
            _homeState.SetLayout(HomeSectionSettings.Load(client));
            if (!_homeState.Apply(request, rows)) return;
            RememberHomeRows();
#if DEBUG_SERVER
            // The state machine above still completes the request, so a pending or retried refresh is not lost.
            if (!apply)
            {
                Log.Info(read ? "Home: re-entry apply skipped" : "Home: re-entry read skipped");
                FocusPendingHomeEntry();
            }
            else
            {
                DebugUiMemory.State.Count(DebugUiCounter.HomeApply);
                ApplyHomeRows(request);
            }
#else
            ApplyHomeRows(request);
#endif
        }
        catch (OperationCanceledException) when (load.IsCancellationRequested)
        {
            // HomeViewModel.onHidden defers this quiet refresh until the next visible Home.
        }
        catch (Exception error)
        {
            // Apple b5c73e3a: a not_found while a profile is active re-reads the profile list before Home shows the
            // error, and a deleted profile returns to Who's watching instead of a failing Home.
            if (IsCurrent() && await ProfileDeletedAsync(client, profileId, error, load.Token)) return;
            if (!IsCurrent() || !_homeState.Fail(request, error)) return;
            Log.Error("Home load", error);
            if (_homeState.Status == HomeFeedStatus.Error)
            {
                ShowError(_homeState.Error!, CanFocusHome && !_cardMenu.IsOpen
                    && IsInPage(FocusManager.GetFocusedElement() as DependencyObject));
            }
            FocusPendingHomeEntry();
        }
        finally
        {
            if (ReferenceEquals(_homeLoad, load))
            {
                _homeLoad = null;
                _homeRequest = null;
            }
        }

        if (OwnsHome()) ContinueHome(client, profileId);
    }

    /// <summary>A finished read's rows into the visible rails, marquee and remembered focus.</summary>
    private void ApplyHomeRows(HomeLoadRequest request)
    {
        if (StoreDetachedRows(_homeState.Rows)) return;
        // Captured before the rows change, as the read itself did before this was split out.
        var stored = StoredHomeTarget();
        var wasMoving = _homeFocusMoveRow is not null;
        var previousCard = stored is { } old && _rows[old.Row].IsRealized
            ? _rows[old.Row].Cards.ElementAtOrDefault(old.Card.Index) : null;
        var previousContentId = (previousCard as CardView)?.Card.ContentId;
        var restore = UpdateRows(_homeState.Rows, preserveFocus: request.Quiet && !_cardMenu.IsOpen);
        Log.Info($"Home: loaded {_rows.Count} rows");
        if (_rows.Count == 0)
        {
            ShowEmpty(CanFocusHome && restore);
        }
        else
        {
            SetLoadState("ContentState");
            ShowMarquee((_lastCard?.Card as CardView) ?? _shownMarquee ?? FirstCard(), refresh: true);
#if DEBUG_SERVER
            // Re-entry ablation "focus": a returning Home's refresh doesn't re-focus its remembered card either.
            if (DebugReentryOff("focus")) restore = false;
#endif
            if (CanFocusHome && !_homeReturnPending && !_homeEntryFocusPending && !_cardMenu.IsOpen
#if DEBUG_SERVER
                && !DebugReentryOff("focus")
#endif
                && StoredHomeTarget() is { } target
                && (restore || wasMoving || !_homeFocusMemory.HasInput))
            {
                // §6.7: the store's target; unchanged rows never replay entry scrolling.
                var nextCard = _rows[target.Row].Cards.ElementAtOrDefault(target.Card.Index);
                if (wasMoving || stored != target || !ReferenceEquals(previousCard, nextCard)
                    || previousContentId != (nextCard as CardView)?.Card.ContentId)
                    MoveStoredHomeFocus(target.Row, target.Card, restoring: true);
            }
        }
        FocusPendingHomeEntry();
    }

    /// <summary>After a read: its retry (HomeViewModel.kt refreshFromRealtime, 1b4732d90), else the refresh that waited.</summary>
    private void ContinueHome(SiloClient client, string? profileId)
    {
        if (_homeState.PendingRetry is { } retry) _ = RetryHomeAsync(retry, client, profileId);
        else StartHomeLoad(_homeState.TakePendingRefresh());
    }

    private async Task RetryHomeAsync(HomeRetry retry, SiloClient client, string? profileId)
    {
        Log.Info($"Home: retry {retry.Retry} in {retry.Delay.TotalSeconds:0} s");
        await Task.Delay(retry.Delay);
        // A hidden Home, another read meanwhile, or another session or profile drops it (StartRetry answers null).
        if (IsHome && ReferenceEquals(client, Session.Client) && client.ProfileId == profileId)
            StartHomeLoad(_homeState.StartRetry(retry));
    }

    private static async Task<bool> ProfileDeletedAsync(SiloClient client, string? profileId, Exception error, CancellationToken cancellationToken)
    {
        try
        {
            return await client.ActiveProfileWasDeletedAsync(error, profileId, cancellationToken)
                && Session.ReturnToProfilePicker(client, profileId!);
        }
        catch (OperationCanceledException)
        {
            return false;
        }
    }

    private void StartHomeLoad(HomeLoadRequest? request)
    {
        if (request is not null) _ = LoadHomeAsync(request);
    }

    private void AttachHomeLifecycle()
    {
        if (!IsHome) return;
        _prepareReturnArtwork = _homeReturnPending;
        _homeActive = true;
        _homeSuspended = false;
        _homeWindow = Window.Current;
        _homeWindow.VisibilityChanged += OnHomeVisibilityChanged;
        Application.Current.Suspending += OnHomeSuspending;
        Application.Current.Resuming += OnHomeResuming;
        ShowHome();
    }

    private void DetachHomeLifecycle()
    {
        if (!IsHome) return;
        _homeActive = false;
        HideHome(restoringFocus: true);
        if (_homeWindow is { } window) window.VisibilityChanged -= OnHomeVisibilityChanged;
        _homeWindow = null;
        Application.Current.Suspending -= OnHomeSuspending;
        Application.Current.Resuming -= OnHomeResuming;
    }

    private void ShowHome()
    {
        if (!_homeActive || _homeSuspended || _homeWindow?.Visible != true) return;
        ApplyHomeSectionLayout();
        if (!_homeState.IsShown && _homeEntryFocusPending) _homeEntryFocusVersion = _focusVersion;
        var request = _homeState.OnShown(deferUntilFocusRestored: _homeReturnPending);
        FocusPendingHomeEntry();
        QueueHomeArtwork();
        StartHomeLoad(request);
        StartHomeWatch();
    }

    private void HideHome(bool restoringFocus = false)
    {
        CancelStoredHomeFocus();
        CancelHomePrefetch();
        _homeReturnPending |= restoringFocus;
        _homeReturnVersion++;
        StopHomeWatch();
        _homeState.OnHidden();
        if (_homeRequest is { Quiet: true }) _homeLoad?.Cancel();
    }

    /// <summary>
    /// HomeWatchStateRealtime.swift (silo-apple 0414ff74) / HomeWatchState.bs (silo-roku c1841ae): while Home is on
    /// screen, the events socket's user_state channel re-reads Home on each (re)subscription and on a change for this
    /// profile, as a quiet coalesced refresh that Detail-return focus restoration still holds back. Every hide (Detail,
    /// the player, another app, suspension, the shell unloading for a profile switch or sign-out) ends it.
    /// </summary>
    private void StartHomeWatch()
    {
#if DEBUG_SERVER
        // Re-entry ablation "watch" (docs/ui-memory.md): no events socket, so no subscription-triggered quiet read.
        if (DebugReentryOff("watch")) return;
#endif
        if (_homeWatch is not null || !_homeState.IsShown || Session.Client is not { ProfileId: { Length: > 0 } profileId } client) return;
        HomeWatchState? watch = null;
        try
        {
            watch = new HomeWatchState(client, profileId,
                () => _ = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () => OnHomeWatchRefresh(watch!, client, profileId)),
                note => Log.Info("Home events: " + note));
            _homeWatch = watch;
            watch.Start();
#if DEBUG_SERVER
            DebugUiMemory.State.Count(DebugUiCounter.WatchStart);
#endif
        }
        catch (Exception error)
        {
            // Home keeps its own reads without the socket.
            Log.Error("Home events", error);
            watch?.Dispose();
            _homeWatch = null;
        }
    }

    private void OnHomeWatchRefresh(HomeWatchState watch, SiloClient client, string profileId)
    {
        try
        {
            // A signal from a subscription Home has since ended changes nothing; one for another session or profile ends it.
            if (!ReferenceEquals(_homeWatch, watch)) return;
            if (!IsHome || !ReferenceEquals(client, Session.Client) || client.ProfileId != profileId)
            {
                StopHomeWatch();
                return;
            }
            StartHomeLoad(_homeState.RequestRefresh());
        }
        catch (Exception error)
        {
            Log.Error("Home events refresh", error);
        }
    }

    private void StopHomeWatch()
    {
#if DEBUG_SERVER
        if (_homeWatch is not null) DebugUiMemory.State.Count(DebugUiCounter.WatchStop);
#endif
        _homeWatch?.Dispose();
        _homeWatch = null;
    }

    internal void PauseHomeForNavigation()
    {
        // Every Browse page: Back returns to the card focused as it starts leaving.
        FixDepartFocus();
        if (!IsHome) return;
        // TvHomeScreen.kt.onPauseOrDispose: the outgoing page may still be loaded for its fade.
        _homeActive = false;
        _returning = _lastCard is not null;
        HideHome(restoringFocus: true);
    }

    private void OnHomeVisibilityChanged(object sender, VisibilityChangedEventArgs args)
    {
        if (args.Visible) ShowHome();
        else HideHome();
    }

    private void OnHomeSuspending(object sender, SuspendingEventArgs args)
    {
        _homeSuspended = true;
        HideHome();
    }

    private void OnHomeResuming(object? sender, object args)
    {
        // UWP can raise Resuming off-thread; the feed and focus state belong to the UI dispatcher.
        _ = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
        {
            _homeSuspended = false;
            ShowHome();
        });
    }

    private void FocusPendingHomeEntry()
    {
        if (!_homeEntryFocusPending || !CanFocusHome || _homeReturnPending || _homeState.IsLoading) return;
        _homeEntryFocusPending = false;
        if (_homeEntryFocusVersion == _focusVersion) FocusContent();
    }

    private void RememberHomeRows()
    {
        if (_homeClient is { } client) HomeSectionSettings.Remember(client, _homeProfile, _homeState.AvailableRows);
    }

    private void ApplyHomeSectionLayout()
    {
        if (_homeClient is not { } client || !ReferenceEquals(client, Session.Client) || client.ProfileId != _homeProfile) return;
        var layout = HomeSectionSettings.Load(client);
        if (layout.Serialize() == _homeState.Layout.Serialize()) return;
        // TvHomeScreen.kt observes the local projection immediately, even with no connection.
        _homeState.SetLayout(layout);
        UpdateRows(_homeState.Rows, preserveFocus: false);
        if (_homeState.IsLoading) return;
        if (_rows.Count == 0) ShowEmpty(focus: false);
        else
        {
            SetLoadState("ContentState");
            ShowMarquee((_lastCard?.Card as CardView) ?? FirstCard(), refresh: true);
        }
    }

    /// <summary>
    /// Rows read in the background after playback (<see cref="HomePrefetch"/>) replace the stale ones before return
    /// focus is restored, so focus resolves to the title's new place and Back shows no reshuffle.
    /// </summary>
    private void ApplyPrefetchedHome()
    {
        if (Session.Client is not { } client || !ReferenceEquals(client, _homeClient) || client.ProfileId != _homeProfile
            || HomePrefetch.TakeReady(client, client.ProfileId) is not { } rows || !_homeState.ApplyPrefetched(rows)) return;
        Log.Info("Home: applied rows read after playback");
        RememberHomeRows();
        UpdateRows(_homeState.Rows, preserveFocus: false);
        if (_rows.Count == 0) ShowEmpty(focus: false);
        else
        {
            SetLoadState("ContentState");
            ShowMarquee((_lastCard?.Card as CardView) ?? FirstCard(), refresh: true);
        }
    }

    private async Task RestoreHomeFocusAsync()
    {
        var version = ++_homeReturnVersion;
        var returningFromPlayback = _preparePlaybackArtwork;
        try
        {
#if DEBUG_SERVER
            // Re-entry ablation "focus" (docs/ui-memory.md): this FocusContent restores no card, so focus stays where
            // Windows puts it; Down from the bar still enters the rows. The return refresh below runs as usual.
            _debugSkipCardFocus = DebugReentryOff("focus");
#endif
            RestoreTreeOffsets();
            // TvMainShell.kt restores the launch card before allowing resume refreshes. PageFrame
            // waits on these same FocusRetry moves while the incoming shell is still transparent.
            ApplyHomeSectionLayout();
            ApplyPrefetchedHome();
            FocusContent();
#if DEBUG_SERVER
            _debugSkipCardFocus = false;
#endif
            await FocusRetry.WhenSettledAsync(this, CancellationToken.None);
            // The return is prepared: the rows one beyond it build at low priority while the shell fades in.
            if (version == _homeReturnVersion) ReleaseRowsAhead();
            if (returningFromPlayback && Window.Current.Content is PageFrame frame)
                await frame.WhenTransitionSettledAsync();
            if (version != _homeReturnVersion || !_homeActive || !_isLoaded) return;
            _homeReturnPending = false;
            FocusPendingHomeEntry();
            StartHomeLoad(_homeState.OnFocusRestored());
        }
        catch (Exception error)
        {
#if DEBUG_SERVER
            _debugSkipCardFocus = false;
#endif
            if (version == _homeReturnVersion) ReleaseRowsAhead();
            Log.Error("Home return focus", error);
        }
    }
}
