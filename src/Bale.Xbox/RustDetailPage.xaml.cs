using System.Text.Json;
using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Core.Settings;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Microsoft.Kiota.Abstractions;
using Windows.System;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>
/// Every title's Detail page, drawn by native/bale-ui (ui-pages B.1 Detail; "Other item types", decisions #42): the
/// only Detail page since the C# DetailPage was deleted. It opens by content id, shows Detail's loading skeleton while
/// the title loads, then lays it out by the loaded type (DetailRouting): a series with its season tabs and episode rail
/// (episodes and seasons open their series in place), every other type as a movie. The hero (with the playback summary
/// on its details line), the action row and the supporting sections: Cast &amp; Crew, Trailers &amp; More, the
/// collections row, Related and Details. This page loads the title, fetches artwork, keeps the back bar (BackBar), runs
/// the actions, More, the playback selectors and the synopsis reader; Rust draws the page and moves focus. A failed
/// load shows the error state with Retry (Rust draws it); a failed open of the Rust page shows ST-6's "This page
/// couldn't open" with Retry (RustPageFailure).
/// </summary>
public sealed partial class RustDetailPage : Page, IBackHandler, IRestoresFocus, IRustSurface
{
    /// <summary>A system Back this soon after the page used a Back key is the same press.</summary>
    private const long SamePressMs = 500;

    private readonly Dictionary<string, Uri> _pictures = new(StringComparer.Ordinal);
    private readonly PlaybackSummaryState _summary = new();
    private RustDetailEntry _entry = new(string.Empty);
    private ItemDetail? _detail;
    private IReadOnlyList<MediaCard> _similar = Array.Empty<MediaCard>();
    private ItemCollectionsRow? _collections;
    // What each shown section is (DetailPage's rails), so that a chosen card goes where DetailPage sends it.
    private readonly List<string> _kinds = new();
    private IReadOnlyList<RustDetailSection> _sections = Array.Empty<RustDetailSection>();
    private IReadOnlyList<RustDetailAction> _actions = Array.Empty<RustDetailAction>();
    private ClientAudioCapabilities? _audioCapabilities;
    private string? _preferredAudioLanguage;
    private SubtitleAutoContext? _subtitleAutoContext;
    private ContainerVisual? _container;

    private RustPageLayer? _layer;
    private readonly RustPageFailure _failure;
    // The Rust page opens only once the page has a size (its first Root.SizeChanged).
    private bool _waitingForSize;

    RustPageLayer? IRustSurface.RustLayer => _layer;
    private RustUi? _rust;
    private CancellationTokenSource? _life;
    private long _usedBackAt = -SamePressMs;
    private bool _leaving;
    private bool _opening;
    // The title's load: loading, loaded, not-found or failed (the debug open waits on it); a series' seasons read.
    internal string LoadState { get; private set; } = "loading";
    // A Back to this page (from the player, or a page opened from it): the next load reads the title fresh.
    private bool _returning;
    internal bool SeasonsRead { get; private set; }
    // A return's card, put back once its section is there (sections arrive one by one), or its button (Start Over comes
    // with the episode).
    private (string Kind, int Column)? _restore;
    private string? _restoreAction;

    // A series (DetailPage.Episodes): its seasons, the loaded window of their episodes by season position, the shown
    // season, and the remembered episode (the one Play plays and the rail rests on).
    private IReadOnlyList<SeasonChoice> _seasons = Array.Empty<SeasonChoice>();
    private readonly Dictionary<int, IReadOnlyList<EpisodeCard>> _episodes = new();
    private readonly HashSet<int> _reading = new();
    private int _shown = -1;
    private string? _episodeId;
    private string? _playShown;
    private bool _titleArt = true;
    private EpisodeImagePreference _episodeImages;
    private readonly SeasonTabDwell _dwell = new();
    private readonly DispatcherTimer _dwellTimer = new() { Interval = TimeSpan.FromMilliseconds(SeasonTabDwell.Milliseconds) };
    private int _dwellTab = -1;
    // DetailPage._seriesOverview: the hero shows the series until a season is picked or an episode has focus, then the
    // remembered episode's text; its playback detail (DetailPage._nextUpPlaybackDetail) feeds the details line.
    private bool _seriesOverview = true;
    private ItemDetail? _playDetail;
    private string? _playDetailFor;
    private bool _playDetailLoading;
    // The visible slot the remembered episode is put in on the next update, once (a picked season: the first).
    private int? _placeSlot;

    public RustDetailPage()
    {
        InitializeComponent();
        _failure = new RustPageFailure(Root, Host, () => OnLoaded(this, new RoutedEventArgs()));
        Loaded += OnLoaded;
        Unloaded += (_, _) => Close();
        Host.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
        Host.KeyDown += OnHostKey;
        Host.KeyUp += OnHostKeyUp;
        Host.GotFocus += (_, _) => _rust?.SetFocused(true);
        Host.LostFocus += (_, _) => _rust?.SetFocused(false);
        _dwellTimer.Tick += OnSeasonDwell;
        InitPanels();
        _cardMenu = new RustCardMenuHost(this, Root, Host, () => _rust, FocusedCardTarget);
    }

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;


    public void RestoreFocus()
    {
        if (_failure.Focus()) return;
        Host.Focus(FocusState.Programmatic);
    }

    public bool OnBack() => PanelBack() || Environment.TickCount64 - _usedBackAt < SamePressMs;

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
#if DEBUG_SERVER
        DebugDetailOpenTiming.Shared.At("navigatedTo");
#endif
        // The TV may have changed since launch: refresh before any selector or readout picks a version.
        PlaybackClaims.RefreshVersionMatch();
        _returning = e.NavigationMode == NavigationMode.Back;
        // The frame keeps the entry object: Back brings this page's own one, with the card it left from.
        _entry = e.Parameter switch
        {
            RustDetailEntry entry => entry,
            string contentId => new RustDetailEntry(contentId),
            _ => new RustDetailEntry(string.Empty),
        };
        TakeLanding();
        _detail = null;
        _similar = Array.Empty<MediaCard>();
        _collections = null;
        _restore = _entry.Card;
        _seasons = Array.Empty<SeasonChoice>();
        _episodes.Clear();
        _reading.Clear();
        _shown = -1;
        _episodeId = _entry.EpisodeId;
        _seriesOverview = _entry.EpisodeId is null;
        _playDetail = null;
        _playDetailFor = null;
        _placeSlot = null;
    }

    private void OnLoaded(object sender, RoutedEventArgs e)
    {
        if (_rust is { IsOpen: false }) Close();
        if (_rust is not null || _waitingForSize) return;
        if (Root.ActualWidth < 1 || Root.ActualHeight < 1)
        {
            // Never open the Rust page before the page has a size: it would lay out at 0 x 0.
            _waitingForSize = true;
            Root.SizeChanged += OnFirstSize;
            return;
        }
        var compositor = Window.Current.Compositor;
        _container = compositor.CreateContainerVisual();
        var container = _container;
        _rust = RustPageFailure.Open(() => RustUi.OpenDetail(compositor, container, (float)Host.ActualWidth,
            (float)Host.ActualHeight, PixelScale, OnDetailEvent));
        if (_rust is null)
        {
            // behavior-spec ST-6: "This page couldn't open" with Retry, which opens the Rust page again in place.
            _container?.Dispose();
            _container = null;
            _failure.Show();
            return;
        }
        _failure.Hide();
        _layer = RustPageLayer.Attach(Host, _container);
        Host.Title = "Detail";
        Application.Current.Suspending += OnSuspending;
        Application.Current.Resuming += OnResuming;
        _rust.SetFocused(false);
        Host.Focus(FocusState.Programmatic);
        _life = new CancellationTokenSource();
        _restoreAction = _entry.Action;
        if (_detail is not null) Show(_rust);
        _ = LoadAsync(_rust, _life.Token);
        if (Session.Client is { } client) _ = LoadAudioPolicyAsync(_rust, client, _life.Token);
    }

    private void OnFirstSize(object sender, SizeChangedEventArgs e)
    {
        if (e.NewSize.Width < 1 || e.NewSize.Height < 1) return;
        Root.SizeChanged -= OnFirstSize;
        _waitingForSize = false;
        if (!IsLoaded) return;
        OnLoaded(this, new RoutedEventArgs());
    }

    private void Close()
    {
        if (_waitingForSize)
        {
            Root.SizeChanged -= OnFirstSize;
            _waitingForSize = false;
        }
        _failure.Hide();
        Application.Current.Suspending -= OnSuspending;
        Application.Current.Resuming -= OnResuming;
        _dwellTimer.Stop();
        _dwell.Cancel();
        _life?.Cancel();
        _life?.Dispose();
        _life = null;
        _layer?.Detach();
        _layer = null;
        _rust?.Dispose();
        _rust = null;
        _container?.Dispose();
        _container = null;
        _pictures.Clear();
        Host.Clear();
    }

    /// <summary>
    /// DetailPage.LoadAsync for a movie: the title, then its collections row and Related after the hero (never in its
    /// path).
    /// </summary>
    private async Task LoadAsync(RustUi rust, CancellationToken token)
    {
        if (Session.Client is not { } client || _entry.ContentId.Length == 0) return;
        LoadState = "loading";
        SeasonsRead = false;
#if DEBUG_SERVER
        DebugDetailOpenTiming.Shared.At("loadStart");
#endif
        try
        {
            if (_returning)
            {
                // After playback (silo-roku 3ae62aa, tvOS settlePendingWrites): the player's saved track choices land
                // before the page reads its choices again, and progress, flags and choices are read fresh.
                _returning = false;
                if (TrackChoiceReturn.Take(_entry.ContentId) is not null)
                    await client.Detail.WhenTrackChoicesSavedAsync(DetailFeed.TrackChoiceSettleTimeout).WaitAsync(token);
                client.Detail.Forget(_entry.ContentId);
                if (_entry.EpisodeId is { } episode) client.Detail.Forget(episode);
                // Up Next may have played several episodes: their cached details hold old positions.
                if (_landing is not null) client.Detail.ForgetAll();
            }
#if DEBUG_SERVER
            var read = client.Detail.GetAsync(_entry.ContentId);
            DebugDetailOpenTiming.Shared.MarkDataStart(preloaded: read.IsCompleted);
            var detail = await read.WaitAsync(token);
            DebugDetailOpenTiming.Shared.MarkDataReady();
#else
            var detail = await client.Detail.GetAsync(_entry.ContentId).WaitAsync(token);
#endif
            if (token.IsCancellationRequested || !ReferenceEquals(rust, _rust)) return;
            if (detail.SeriesEntry is { } redirect)
            {
                try
                {
                    // DetailPage / TvItemDetailScreen.kt: re-target episode and season routes to their parent series in
                    // place so Back returns to the card that opened them instead of an intermediate state (PM-Series-1).
                    var parent = await client.Detail.GetAsync(redirect.SeriesId).WaitAsync(token);
                    if (token.IsCancellationRequested || !ReferenceEquals(rust, _rust)) return;
                    if (parent.IsSeries)
                    {
                        if (detail.Type == "episode")
                        {
                            _playDetail = detail;
                            _playDetailFor = detail.ContentId;
                            _playDetailLoading = false;
                        }
                        detail = parent;
                        _entry.Retarget(redirect);
                        _episodeId = redirect.EpisodeId;
                        _seriesOverview = redirect.EpisodeId is null;
                    }
                }
                catch (OperationCanceledException) when (token.IsCancellationRequested) { return; }
                catch (Exception ex)
                {
                    // Like tvSeriesDetailRedirect's defensive parent check, retain a usable standalone leaf.
                    Log.Error("Rust detail series redirect", ex);
                }
            }
            _detail = detail;
            LoadState = "loaded";
            Show(rust);
            if (detail.IsSeries) _ = LoadSeasonsAsync(rust, client, detail, token);
            else SeasonsRead = true;
            if (!DetailRouting.ShowsDetailSupportingSections(detail)) return;
            _ = LoadCollectionsAsync(rust, client, detail, token);
            var similar = await client.Detail.SimilarAsync(detail.ContentId, token);
            if (!Owns(rust, detail, token)) return;
            _similar = similar;
            Show(rust);
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested)
        {
        }
        catch (ApiException ex) when (ex.ResponseStatusCode == 404)
        {
            if (_detail is null && ReferenceEquals(rust, _rust))
            {
                LoadState = "not-found";
                ShowError(rust, "This title isn't available anymore.");
            }
        }
        catch (Exception ex)
        {
            Log.Error($"Rust detail {_entry.ContentId} load", ex);
            if (_detail is null && ReferenceEquals(rust, _rust))
            {
                LoadState = "failed";
                ShowError(rust, FailureText.For(ex, "Couldn't load this title."));
            }
        }
    }

    private bool Owns(RustUi rust, ItemDetail detail, CancellationToken token) =>
        !token.IsCancellationRequested && ReferenceEquals(rust, _rust) && _detail?.ContentId == detail.ContentId;

    /// <summary>
    /// DetailPage.LoadSeasonsAsync: the seasons and the episode art settings, then the season Play plays (Specials
    /// never open a series on their own) with its next-up episode remembered (PM-Series-1). A failed read shows no tabs.
    /// </summary>
    private async Task LoadSeasonsAsync(RustUi rust, SiloClient client, ItemDetail detail, CancellationToken token)
    {
        try
        {
            var seasonRead = _writes.ReadAsync(() => client.Detail.SeasonsAsync(detail.ContentId, token));
            if (client.Settings is { } settings)
            {
                var titleArt = settings.RefreshTitleArtAsync();
                var images = settings.RefreshEpisodeImagesAsync();
                await Task.WhenAll(seasonRead, titleArt, images).WaitAsync(token);
                _titleArt = await titleArt;
                _episodeImages = await images;
            }
            var seasons = await seasonRead;
            if (!Owns(rust, detail, token) || seasons.Count == 0) return;
            var landed = await LandAsync(client, detail, seasons, token);
            if (!Owns(rust, detail, token)) return;
            _seasons = seasons;
            var play = seasons.Select((season, index) => (season, index))
                .FirstOrDefault(entry => !entry.season.IsSpecials && entry.season.Number == detail.PlaySeasonNumber, (null!, -1)).index;
            if (play < 0) play = seasons.Select((season, index) => (season, index)).FirstOrDefault(entry => !entry.season.IsSpecials, (null!, 0)).index;
            // A return keeps its episode's season.
            if ((landed ?? _entry.EpisodeSeason) is { } number && seasons.ToList().FindIndex(season => season.Number == number) is var back and >= 0)
                play = back;
            await SelectSeasonAsync(rust, detail, play, firstEpisode: false, token);
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail seasons", ex);
        }
        finally
        {
            if (Owns(rust, detail, token)) SeasonsRead = true;
        }
    }

    /// <summary>
    /// DetailPage.SelectTabAsync: shows season <paramref name="index"/>, reading it first when it isn't loaded; the
    /// rail rests on its first episode for a picked tab (PM-Series-4), else on the remembered or next-up one.
    /// </summary>
    private async Task SelectSeasonAsync(RustUi rust, ItemDetail detail, int index, bool firstEpisode, CancellationToken token)
    {
        if (index < 0 || index >= _seasons.Count) return;
        _shown = index;
        if (!_episodes.ContainsKey(index))
        {
            Show(rust);
            if (await ReadSeasonAsync(detail, index, token) is null || !Owns(rust, detail, token) || _shown != index) return;
        }
        var episodes = _episodes[index];
        // DetailPage.PickSeasonAsync and PlaceEpisode: a picked season shows its first episode's text, that episode in
        // the rail's first slot; an opening season its next-up episode in the middle slot.
        if (firstEpisode) _seriesOverview = false;
        _placeSlot = firstEpisode ? 0 : (LayoutV2.Tokens.Wide.Count - 1) / 2;
        var remembered = firstEpisode ? null : episodes.FirstOrDefault(episode => episode.Plays(_episodeId));
        _episodeId = (remembered ?? (firstEpisode ? null : DetailEpisodes.NextUp(episodes)) ?? episodes.FirstOrDefault())?.ContentId ?? _episodeId;
        Show(rust);
        await FillWindowAsync(rust, detail, token);
    }

    private async Task<IReadOnlyList<EpisodeCard>?> ReadSeasonAsync(ItemDetail detail, int index, CancellationToken token)
    {
        if (Session.Client is not { } client || !_reading.Add(index)) return null;
        try
        {
            var episodes = await _writes.ReadAsync(() => client.Detail.EpisodesAsync(detail.ContentId, _seasons[index].Number, token));
            if (token.IsCancellationRequested || _detail?.ContentId != detail.ContentId) return null;
            _episodes[index] = episodes;
            return episodes;
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { return null; }
        catch (Exception ex)
        {
            Log.Error("Rust detail episodes", ex);
            return null;
        }
        finally { _reading.Remove(index); }
    }

    /// <summary>PM-Series-6, TM-11: keeps the seasons around the shown one loaded, reading one neighbour at a time.</summary>
    private EpisodeSeasonWindow SeasonWindow() => EpisodeSeasonWindow.Plan(
        Enumerable.Range(0, _seasons.Count).Select(index => _episodes.TryGetValue(index, out var list) ? list.Count : -1).ToArray(),
        Math.Max(0, _shown));

    private async Task FillWindowAsync(RustUi rust, ItemDetail detail, CancellationToken token)
    {
        while (Owns(rust, detail, token))
        {
            var window = SeasonWindow();
            foreach (var index in _episodes.Keys.Where(index => !window.Wants(index)).ToArray()) _episodes.Remove(index);
            if ((window.FetchLeft ?? window.FetchRight) is not { } next || _reading.Contains(next)) return;
            if (await ReadSeasonAsync(detail, next, token) is null) return;
            if (!Owns(rust, detail, token)) return;
            Show(rust);
        }
    }

    /// <summary>The loaded run of seasons, their episodes back to back with each one's season position.</summary>
    private List<(int Season, EpisodeCard Episode)> EpisodeRun()
    {
        var run = new List<(int, EpisodeCard)>();
        if (_shown < 0 || !_episodes.ContainsKey(_shown)) return run;
        var window = SeasonWindow();
        for (var index = window.LoadedFirst; index < window.LoadedEnd; index++)
            if (_episodes.TryGetValue(index, out var list)) run.AddRange(list.Select(episode => (index, episode)));
        return run;
    }

    /// <summary>DetailPage.PublishEpisodeWindow's AddSkeletons: a season still to load shows its count, 1 to slots − 1.</summary>
    private int Skeletons(int? season) =>
        season is { } index && index < _seasons.Count
            ? (int)Math.Clamp(_seasons[index].EpisodeCount, 1, LayoutV2.Tokens.Wide.Count - 1) : 0;

    private EpisodeCard? PlayEpisode =>
        _episodeId is null ? null : _episodes.Values.SelectMany(list => list).FirstOrDefault(episode => episode.Plays(_episodeId));

    private async void OnSeasonDwell(object? sender, object e)
    {
        _dwellTimer.Stop();
        if (_rust is not { } rust || _life is not { } life || _detail is not { } detail) return;
        var now = Environment.TickCount64;
        if (_dwell.Take(_dwellTab, now) is { } tab)
        {
            if (tab != _shown) await SelectSeasonAsync(rust, detail, tab, firstEpisode: true, life.Token);
        }
        else if (_dwell.Remaining(now) is > 0 and var remaining)
        {
            _dwellTimer.Interval = TimeSpan.FromMilliseconds(remaining);
            _dwellTimer.Start();
        }
    }

    /// <summary>DetailPage.LoadCollectionsAsync: the collection's preview or "Also in"; a failed read shows none.</summary>
    private async Task LoadCollectionsAsync(RustUi rust, SiloClient client, ItemDetail detail, CancellationToken token)
    {
        if (!ItemCollections.Asks(detail.Type)) return;
        try
        {
            var row = await client.Detail.CollectionsAsync(detail, token);
            if (!Owns(rust, detail, token)) return;
            _collections = row;
            Show(rust);
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail collections", ex);
        }
    }

    /// <summary>
    /// DetailPage.LoadAutomaticAudioPolicyAsync: the audio language and subtitle preferences the playback summary
    /// resolves Auto with; a failed read keeps the device and settings fallback.
    /// </summary>
    private async Task LoadAudioPolicyAsync(RustUi rust, SiloClient client, CancellationToken token)
    {
        var profileId = client.ProfileId;
        _preferredAudioLanguage = PlaybackAudioSelection.EffectivePreferredAudioLanguage(AppSettings.AudioLanguage, null);
        try
        {
            if (profileId is not null)
            {
                var subtitles = client.SubtitleSettings.ReadPreferencesAsync(token);
                Bale.Core.Api.Models.Profile? profile = null;
                try { profile = (await client.GetProfilesAsync(token)).FirstOrDefault(item => item.Id == profileId); }
                catch (OperationCanceledException) when (token.IsCancellationRequested) { return; }
                catch (Exception ex) { Log.Error("Rust detail audio policy", ex); }
                var resolved = await subtitles;
                if (token.IsCancellationRequested) return;
                _preferredAudioLanguage = PlaybackAudioSelection.EffectivePreferredAudioLanguage(AppSettings.AudioLanguage, profile?.Language);
                _subtitleAutoContext = SubtitlePreferences.AutoContextFor(resolved, profile);
            }
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { return; }
        catch (Exception ex)
        {
            Log.Error("Rust detail audio policy", ex);
        }
        if (token.IsCancellationRequested || !ReferenceEquals(rust, _rust)) return;
        _audioCapabilities = XboxAudioCapabilities.Current;
        Show(rust);
    }

    private void ShowError(RustUi rust, string message)
    {
        rust.SetDetailState(RustUi.DetailState.Error, message, HomeFeedback.RetryLabel);
        Host.Clear();
    }

    /// <summary>DetailPage.ShowPlaybackSummary for the automatic selection: "credit · audio · subtitles · quality".</summary>
    private string DetailsLine(ItemDetail detail)
    {
        // DetailPage.PlaybackDetail: a series resolves only its Play episode's tracks; the selectors' picks apply.
        var playback = PlaybackDetail;
        var selection = _selections.For(playback);
        var version = playback is null ? null : PlaybackFormatting.SelectDisplayVersion(playback, selection);
        // An AV1 version the viewer may play warms rav1g while they read this page, once per process and off the UI
        // thread (owner, 2026-11-26; Rav1gPrewarm).
        if (_rust is not null) Rav1gPrewarm.ForDetail(version);
        var automaticAudio = PlaybackAudioSelection.AutomaticAudioOrdinal(version, _preferredAudioLanguage, _audioCapabilities,
            _selections.PendingAudioChoiceFor(playback));
        var values = _summary.Update(detail, detail.PlaysEpisodes ? _episodeId : null, detail.PlaysEpisodes ? _playDetail : null,
            transitioning: detail.PlaysEpisodes && (_playDetailLoading || _seasons.Count == 0),
            selection.FileId, selection.AudioIndex, selection.SubtitleIndex,
            automaticAudioResolutionKnown: _audioCapabilities is not null,
            automaticAudioTrackOrdinal: automaticAudio, subtitleAutoContext: _subtitleAutoContext,
            selectedEditionId: selection.EditionId);
        _playback = values;
        return LayoutV2Editorial.Details(detail.CreditLine, values);
    }

    private void Show(RustUi rust)
    {
        if (_detail is not { } detail) return;
        var prefs = MenuCardOverlays.Current;
        var raster = XamlRoot?.RasterizationScale ?? RailSlotLayout.PixelScaleAt1080p;
        CardOverlayMetrics? metrics = prefs is null ? null : CardOverlayMetrics.Measure(prefs.Preset, prefs.Style, LayoutV2.Tokens.Poster.Width, false,
            LayoutV2.Tokens.Poster.Width, raster);
        var (hero, playEpisode) = Top(rust, detail);
        var playable = PlaybackDetail;
        _actions = RustDetailItems.Actions(detail, HeroTrailer(detail) is not null, playEpisode, playable, _selections.For(playable));
        IReadOnlyList<RustGridBadge> CardBadges(MediaCard card) =>
            card.IsCollection ? Array.Empty<RustGridBadge>() : Badges(card, prefs, metrics);
        var sections = new List<(string Kind, RustDetailSection Section)>();
        if (_seasons.Count > 0)
        {
            var run = EpisodeRun();
            var at = run.FindIndex(entry => entry.Episode.Plays(_episodeId));
            sections.Add(("episodes", RustDetailItems.Episodes(RustDetailItems.SeasonTabs(_seasons), run, Math.Max(0, _shown),
                at >= 0 ? at : null, detail, _titleArt, _episodeImages) with
                {
                    RememberSlot = at >= 0 ? _placeSlot : null,
                    Skeletons = run.Count == 0 ? (0, 0) : (Skeletons(SeasonWindow().FetchLeft), Skeletons(SeasonWindow().FetchRight)),
                }));
            if (at >= 0) _placeSlot = null;
        }
        if (DetailRouting.ShowsDetailSupportingSections(detail))
            sections.AddRange(RustDetailItems.Supporting(detail, _collections, _similar, CardBadges));
        sections.RemoveAll(entry => !entry.Section.Shown);
        _kinds.Clear();
        _kinds.AddRange(sections.Select(entry => entry.Kind));
        _sections = sections.Select(entry => entry.Section).ToList();
        _pictures.Clear();
        // The focused card by its section's kind, re-sent on every update: a section arriving late (the collections
        // row) goes before others, and bale_ui keeps focus by index. A return's card first, once its section is there.
        // An episode is kept by its id: the rail's columns move as neighbouring seasons load before it.
        (string Kind, int Column)? ByEpisode((string Kind, int Column)? card) =>
            card is ("episodes", _) && _sections.Count > 0 && _kinds.IndexOf("episodes") is var e && e >= 0
                ? ("episodes", _sections[e].Remember ?? -1) : card;
        _restore = ByEpisode(_restore);
        _entry.Card = ByEpisode(_entry.Card);
        var focus = (-1, -1);
        if (RustDetailItems.FocusOf(_kinds, _sections, _restore) is { } restored)
        {
            focus = restored;
            _entry.Card = _restore;
            _restore = null;
        }
        else if (_restore is null && RustDetailItems.FocusOf(_kinds, _sections, _entry.Card) is { } current)
        {
            focus = current;
        }
        rust.SetDetail(RustDetailItems.Json(hero, _actions, _sections, metrics, prefs?.Preset ?? CardOverlayPreset.Classic,
            url => RustUi.PictureKey(_pictures, url)),
            focus.Item1, focus.Item2);
        RestoreAction(rust);
        rust.SetDetailState(RustUi.DetailState.Content);
        Host.SetItems(Array.Empty<string>(), append: false);
#if DEBUG_SERVER
        // The DetailOpen breakdown (PageFrame starts it): Rust lays the page out and draws it in this call.
        var timing = DebugDetailOpenTiming.Shared;
        if (timing.IsActive)
        {
            timing.MarkHero();
            timing.RecordLayoutPass();
            timing.MarkCastRail(none: !_kinds.Contains("cast"));
        }
#endif
    }

    /// <summary>
    /// The hero for the page now (DetailPage.ShowEditorial): the series overview, else the remembered episode's text with
    /// its own scores once its playback detail is here (none before); asks for that detail when the episode changed.
    /// </summary>
    private (RustLandingHero Hero, EpisodeCard? Episode) Top(RustUi rust, ItemDetail detail)
    {
        var playEpisode = PlayEpisode;
        _playShown = playEpisode?.ContentId;
        if (detail.PlaysEpisodes && playEpisode?.ContentId != _playDetailFor)
        {
            _playDetailFor = playEpisode?.ContentId;
            _playDetail = null;
            _playDetailLoading = playEpisode is not null;
            if (playEpisode is not null && _life is { } life) _ = LoadPlayDetailAsync(rust, detail, playEpisode.ContentId, life.Token);
        }
        var episode = detail.IsSeries && !_seriesOverview ? playEpisode : null;
        var editorial = episode is null ? detail
            : detail with { Ratings = _playDetail?.ContentId == episode.ContentId ? _playDetail.Ratings : [] };
        return (RustDetailItems.Hero(editorial, DetailsLine(detail), episode, detail.CreditLine) with { Alert = _alert }, playEpisode);
    }

    /// <summary>DetailPage.LoadNextUpPlaybackDetailAsync: the Play episode's own detail, for its tracks and scores.</summary>
    private async Task LoadPlayDetailAsync(RustUi rust, ItemDetail detail, string episodeId, CancellationToken token)
    {
        ItemDetail? loaded = null;
        try
        {
            if (Session.Client is { } client) loaded = await _writes.ReadAsync(() => client.Detail.GetAsync(episodeId).WaitAsync(token));
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { return; }
        catch (Exception ex)
        {
            Log.Error("Rust detail playback summary", ex);
        }
        // A -> B -> A can finish out of order.
        if (!Owns(rust, detail, token) || _playDetailFor != episodeId) return;
        _playDetail = loaded;
        _playDetailLoading = false;
        ShowTop(rust);
    }

    /// <summary>The hero and the actions alone (bale_ui_detail_set_top): an episode's focus, its detail arriving.</summary>
    private void ShowTop(RustUi rust)
    {
        if (_detail is not { } detail) return;
        var (hero, playEpisode) = Top(rust, detail);
        var playable = PlaybackDetail;
        _actions = RustDetailItems.Actions(detail, HeroTrailer(detail) is not null, playEpisode, playable, _selections.For(playable));
        var prefs = MenuCardOverlays.Current;
        rust.SetDetailTop(RustDetailItems.Json(hero, _actions, Array.Empty<RustDetailSection>(), null,
            prefs?.Preset ?? CardOverlayPreset.Classic, url => RustUi.PictureKey(_pictures, url)));
        RestoreAction(rust);
    }

    /// <summary>A return's button gets focus once, when it is there; no later update moves focus (FR-6).</summary>
    private void RestoreAction(RustUi rust)
    {
        if (_restoreAction is null) return;
        for (var index = 0; index < _actions.Count; index++)
        {
            if (_actions[index].Kind != _restoreAction) continue;
            _restoreAction = null;
            rust.FocusAction(index);
            return;
        }
    }

    /// <summary>DetailPage.HeroTrailer: the first YouTube trailer, else the first local extra.</summary>
    private static TrailerCard? HeroTrailer(ItemDetail detail) =>
        detail.Trailers.FirstOrDefault(card => TrailerLaunch.For(card) is TrailerLink)
        ?? detail.Trailers.FirstOrDefault(card => TrailerLaunch.For(card) is ExtraPlayback);

    private static IReadOnlyList<RustGridBadge> Badges(MediaCard card, CardOverlayPreferences? prefs, CardOverlayMetrics? metrics)
    {
        if (prefs is null || metrics is not { } m) return Array.Empty<RustGridBadge>();
        return prefs.Resolve(card.OverlayValues).Select(badge =>
        {
            var (fill, ink, edge) = CardOverlayColors.ColorsFor(prefs, badge);
            return new RustGridBadge(badge.Position, RustGridItems.BadgeText(badge, prefs.Preset, m.Uppercase),
                RustGridItems.Argb(fill), RustGridItems.Argb(ink), RustGridItems.Argb(edge));
        }).ToList();
    }

    private void OnDetailEvent(RustUi.DetailEventKind kind, int first, int second, string text)
    {
        if (_rust is not { } rust || _life is not { } life) return;
        switch (kind)
        {
            case RustUi.DetailEventKind.Card:
                OpenCard(first, second, text);
                break;
            case RustUi.DetailEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                {
                    if (_pictures.TryGetValue(key, out var uri)) _ = DeliverPictureAsync(rust, key, uri, life.Token);
                    else rust.DetailPicture(key, null);
                }
                break;
            case RustUi.DetailEventKind.Focus:
                _entry.Card = first >= 0 && first < _kinds.Count ? (_kinds[first], second) : null;
                _entry.Action = first == -1 ? _actions.ElementAtOrDefault(second)?.Kind : null;
                Host.FocusChanged(first < -1 ? -1 : 0, text);
                OnFocusMoved(rust, life, first, second);
                break;
            case RustUi.DetailEventKind.Action:
                _ = RunActionAsync(text);
                break;
            case RustUi.DetailEventKind.Synopsis:
                OpenReader();
                break;
            case RustUi.DetailEventKind.Button:
                rust.SetDetailState(RustUi.DetailState.Loading);
                _ = LoadAsync(rust, life.Token);
                break;
        }
    }

    /// <summary>
    /// A series: an episode with focus is the remembered one and its season the shown one (PM-Series-4/6); a season
    /// tab with focus starts the dwell (PM-Series-2); Play's label follows once focus is back on the actions.
    /// </summary>
    private void OnFocusMoved(RustUi rust, CancellationTokenSource life, int first, int second)
    {
        if (_detail is not { } detail || _seasons.Count == 0) return;
        if (first == -4)
        {
            _dwellTab = second;
            _dwell.Begin(second, Environment.TickCount64);
            _dwellTimer.Interval = TimeSpan.FromMilliseconds(SeasonTabDwell.Milliseconds);
            _dwellTimer.Start();
            return;
        }
        _dwell.Cancel();
        _dwellTimer.Stop();
        if (first >= 0 && first < _kinds.Count && _kinds[first] == "episodes" && second < _sections[first].Cards.Count)
        {
            _episodeId = _sections[first].Cards[second].Id;
            _entry.EpisodeId = _episodeId;
            var overview = _seriesOverview;
            _seriesOverview = false;
            if (overview || _playShown != _episodeId) ShowTop(rust);
            var season = _sections[first].Seasons[second];
            _entry.EpisodeSeason = _seasons[season].Number;
            if (season != _shown)
            {
                _shown = season;
                _ = FillWindowAsync(rust, detail, life.Token);
            }
        }

    }

    /// <summary>DetailPage's action buttons: Play and Start Over to the player, Trailer, Watchlist toggled on the server.</summary>
    private async Task RunActionAsync(string kind)
    {
        if (_detail is not { } detail || Session.Client is not { } client) return;
        switch (kind)
        {
            case "play":
            case "restart":
                await OpenPlayerAsync(detail, client, kind == "restart" ? 0.0 : null);
                break;
            case "trailer":
                if (HeroTrailer(detail) is { } trailer) await PlayTrailerAsync(trailer);
                break;
            case "watchlist":
                await ToggleAsync(CardAction.Watchlist);
                break;
            case "more":
                ShowMoreMenu();
                break;
            default:
                Log.Info($"Rust detail: {kind} is not built yet");
                break;
        }
    }

    /// <summary>The title Play plays: a series' remembered episode, else the title's play target.</summary>
    private string? PlayTarget => _detail is not { } detail ? null : detail.PlaysEpisodes ? PlayEpisode?.ContentId : detail.PlayTargetId;

    /// <summary>
    /// Play and Start Over (<paramref name="start"/> 0): the selector inventory when it is the target's, else its detail,
    /// to the player on the picks the details line shows.
    /// </summary>
    private async Task OpenPlayerAsync(ItemDetail detail, SiloClient client, double? start, bool exactStart = false)
    {
        // An audiobook shows the coming-soon pill instead (bale_ui sends no event for it); never play one.
        if (_opening || !Playability.CanPlay(detail.Type)) return;
        ShowAlert(string.Empty);
        _opening = true;
        try
        {
            if (PlayTarget is not { } target) return;
            var playable = PlaybackDetail is { } current && current.ContentId == target ? current : await client.Detail.GetAsync(target);
            if (_rust is null || playable.PlaysEpisodes) return;
            // An explicit debug start= is a source-time command, like seek, with no resume rewind.
            var request = DetailPlayerRequest(playable, start);
            if (exactStart) request = request with { SuppressResumeRewind = true };
            Frame.Navigate(typeof(PlayerPage), request);
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail: player handoff", ex);
            ShowAlert(CardPlayback.LoadFailed);
        }
        finally
        {
            _opening = false;
        }
    }

    /// <summary>
    /// DetailPage.PlayTrailerAsync: a local extra plays in the player from its start; a YouTube trailer goes to the app
    /// that opens youtube.com links, with Android's toast when none does. A trailer's link is never logged.
    /// </summary>
    private async Task PlayTrailerAsync(TrailerCard card)
    {
        if (_opening || Session.Client is not { } client) return;
        ShowAlert(string.Empty);
        var action = TrailerLaunch.For(card);
        _opening = true;
        try
        {
            switch (action)
            {
                case ExtraPlayback extra:
                    var playable = await client.Detail.GetAsync(extra.ContentId);
                    if (_rust is null) return;
                    if (TrailerLaunch.Selection(playable, extra) is { } selection)
                        Frame.Navigate(typeof(PlayerPage), new PlayerRequest(playable, LaunchSelection(playable, selection, pendingAudio: null),
                            TrailerLaunch.StartPosition));
                    else Toasts.Show(CardPlayback.LoadFailed);
                    break;
                case TrailerLink link:
                    if (!(TrailerLaunch.IsAllowedLink(link.Link) && await Launcher.LaunchUriAsync(link.Link)))
                        Toasts.Show(TrailerLaunch.NoAppMessage);
                    break;
                default:
                    Toasts.Show(CardPlayback.LoadFailed);
                    break;
            }
        }
        catch (Exception ex)
        {
            Log.Info($"Rust detail trailer type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}");
            if (_rust is not null) Toasts.Show(action is TrailerLink ? TrailerLaunch.NoAppMessage : CardPlayback.LoadFailed);
        }
        finally
        {
            _opening = false;
        }
    }

    /// <summary>
    /// DetailPage's rails: a trailer plays; a related or collection title opens its own Detail on this frame (Back
    /// returns here, on the card); a collection opens its grid; a cast card opens the person's page (RustPersonPage).
    /// </summary>
    private void OpenCard(int section, int column, string id)
    {
        if (section < 0 || section >= _kinds.Count || _detail is not { } detail || Session.Client is not { } client) return;
        _entry.Card = (_kinds[section], column);
        _entry.Action = null;
        switch (_kinds[section])
        {
            case "episodes":
                _entry.EpisodeId = id;
                _ = PlayEpisodeAsync(client, id);
                break;
            case "trailers":
                if (detail.Trailers.FirstOrDefault(card => card.Key == id) is { } trailer) _ = PlayTrailerAsync(trailer);
                break;
            case "related":
                if (_similar.FirstOrDefault(card => card.ContentId == id) is { } related) OpenTitle(related);
                break;
            case "collections":
                // Explore all, after a preview's titles, opens the collection itself.
                if (_collections is not { } row) return;
                var card = column == row.Cards.Count ? row.Collection : row.Cards.FirstOrDefault(title => title.ContentId == id);
                if (card is null) return;
                if (card.IsCollection)
                {
                    var source = row.Open(card, client.LibraryBrowse);
                    Frame.Navigate(GridPages.For(source), new CatalogGridEntry(source, client));
                }
                else OpenTitle(card);
                break;
            case "cast":
                if (column < detail.Cast.Count) _ = OpenPersonAsync(client, detail.Cast[column]);
                break;
        }
    }

    /// <summary>DetailPage.OpenCastAsync: the credit's person (an older credit resolved by name), on this frame.</summary>
    private async Task OpenPersonAsync(SiloClient client, CastMember member)
    {
        if (_opening) return;
        _opening = true;
        try
        {
            var personId = await client.People.ResolveAsync(member);
            if (_rust is null || !ReferenceEquals(client, Session.Client) || string.IsNullOrWhiteSpace(personId)) return;
            Frame.Navigate(typeof(RustPersonPage), new PersonPageEntry(personId));
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail: open person", ex);
        }
        finally
        {
            _opening = false;
        }
    }

    /// <summary>The start of a title this page plays; the entry keeps which one, for the return (LandAsync).</summary>
    private PlayerRequest DetailPlayerRequest(ItemDetail playable, double? start = null)
    {
        _entry.Played = playable.ContentId;
        playable = DetailEpisodes.WithRange(playable, _episodes.Values.SelectMany(list => list));
        var selection = LaunchSelection(playable, _selections.For(playable), _selections.PendingAudioChoiceFor(playable));
        return new PlayerRequest(playable, selection, start ?? PlayLabel.StartOverrideFor(playable, selection));
    }

    /// <summary>DetailPage.PlayEpisodeAsync: an episode card plays that episode, from its resume point.</summary>
    private async Task PlayEpisodeAsync(SiloClient client, string id)
    {
        if (_opening) return;
        ShowAlert(string.Empty);
        _opening = true;
        try
        {
            var playable = PlaybackDetail is { } current && current.ContentId == id ? current : await client.Detail.GetAsync(id);
            if (_rust is null) return;
            Frame.Navigate(typeof(PlayerPage), DetailPlayerRequest(playable));
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail: episode handoff", ex);
            ShowAlert(CardPlayback.LoadFailed);
        }
        finally
        {
            _opening = false;
        }
    }

    private void OpenTitle(MediaCard card)
    {
        if (card.ContentId == _entry.ContentId) return;
        DetailRoute.Navigate(Frame, card.ContentId);
    }

    private async Task DeliverPictureAsync(RustUi rust, string key, Uri uri, CancellationToken cancellation)
    {
        string? path;
        var cached = false;
        try
        {
            path = await Artwork.CachedFileAsync(uri, out cached);
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail artwork", ex);
            path = null;
        }
        if (!cancellation.IsCancellationRequested && ReferenceEquals(rust, _rust)) rust.DetailPicture(key, path, cached);
    }

    private void OnHostKey(object sender, KeyRoutedEventArgs e)
    {
        if (_cardMenu.KeyDown(e)) return;
        _leaving = false;
        if (XamlFocusRouter.Direction(e.OriginalKey) is not null) DropRestore();
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case RustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveUp:
                // TB-9: Up from the first zone goes to the back bar; Down from it comes back (BackBar.TryDirection).
                BackBar.FocusFor(this);
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveBack:
                // Unhandled: Bale's own Back takes it (App.GoBack: back to the page Detail was opened from).
                _leaving = true;
                break;
        }
    }

    /// <summary>FR-10: the viewer moved, so the focus a return still waits to put back is dropped.</summary>
    private void DropRestore()
    {
        _restoreAction = null;
        if (_restore is null) return;
        _restore = null;
        _entry.Card = null;
    }

    private void OnHostKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (_cardMenu.KeyUp(e)) return;
        if (!_leaving && _rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
    }

    private readonly RustCardMenuHost _cardMenu;

    private RustCardTarget? FocusedCardTarget()
    {
        if (_entry.Card is not { } focused || Session.Client is not { } client) return null;
        var section = _kinds.IndexOf(focused.Kind);
        if (section < 0 || focused.Column < 0) return null;
        var anchor = _rust?.FocusedArt();
        switch (focused.Kind)
        {
            case "episodes":
                var run = EpisodeRun();
                if (focused.Column >= run.Count) return null;
                var ep = run[focused.Column].Episode;
                return new RustCardTarget(
                    ep.ContentId,
                    new ItemFlags(false, false, ep.Played),
                    CardMenu.ForEpisode(ep.Played, favorite: false),
                    (updated, action) => PutEpisode(action == CardAction.Watched ? ep.WithPlayed(updated.Played) : ep),
                    () => PutEpisode(ep),
                    anchor,
                    async ct => new ItemFlags(false, await client.Detail.IsFavoriteAsync(ep.ContentId, ct), ep.Played),
                    flags => CardMenu.ForEpisode(flags.Played, flags.IsFavorite),
                    action => { if (action == CardAction.Watched) _ = RefreshWatchedAsync(); });
            case "related":
                if (focused.Column >= _similar.Count) return null;
                var rel = _similar[focused.Column];
                if (rel.IsCollection) return null;
                return new RustCardTarget(
                    rel.ContentId,
                    rel.Flags,
                    CardMenu.ForCard(rel, false, string.Empty, landing: false),
                    (updated, action) => PutRelated(CardMenu.Toggled(rel, updated, action)),
                    () => PutRelated(rel),
                    anchor);
            case "collections":
                if (_collections is not { } row || focused.Column >= row.Cards.Count) return null;
                var col = row.Cards[focused.Column];
                if (col.IsCollection) return null;
                return new RustCardTarget(
                    col.ContentId,
                    col.Flags,
                    CardMenu.ForCard(col, false, string.Empty, landing: false),
                    (updated, action) => PutCollectionTitle(CardMenu.Toggled(col, updated, action)),
                    () => PutCollectionTitle(col),
                    anchor);
            default:
                return null;
        }
    }

    private void OnSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnResuming(object? sender, object e) => _rust?.Resume();
}

/// <summary>A Rust Detail page's navigation parameter: the title, and where focus was when the page was left.</summary>
internal sealed class RustDetailEntry(string contentId)
{
    public string ContentId { get; private set; } = contentId;

    /// <summary>The focused card: its section's kind (cast, trailers, collections, related) and column.</summary>
    public (string Kind, int Column)? Card { get; set; }

    /// <summary>The focused button's kind (<see cref="RustDetailAction"/>), or null.</summary>
    public string? Action { get; set; }

    /// <summary>A series' remembered episode: the rail rests on it again on a return.</summary>
    public string? EpisodeId { get; set; }

    /// <summary>Its season's number.</summary>
    public long? EpisodeSeason { get; set; }

    /// <summary>The title the page last started the player with.</summary>
    public string? Played { get; set; }

    /// <summary>Re-targets an episode or season entry to its parent series in place.</summary>
    public void Retarget(SeriesDetailEntry redirect)
    {
        ContentId = redirect.SeriesId;
        EpisodeId = redirect.EpisodeId;
        EpisodeSeason = redirect.SeasonNumber;
    }
}
