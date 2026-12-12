#if DEBUG_SERVER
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
/// A movie's Detail page drawn by native/bale-ui (ui-pages.md B.1 Detail), for the debug switch `rust-detail`
/// (docs/debug-tools.md); DetailPage otherwise. The hero (with DetailPage's playback summary on its details line), the
/// action row, and DetailPage's movie sections in its order: Cast &amp; Crew, Trailers &amp; More, the collections row,
/// Related. This page loads the title, fetches artwork, keeps the back bar (BackBar), Play, Start Over, Trailer,
/// Watchlist and Back; Rust draws the page and moves focus. Not there yet: the synopsis reader, More, the playback
/// selectors, the Details facts, the person page, Explore all on a collection preview, and series.
/// </summary>
public sealed partial class RustDetailPage : Page, IBackHandler, IRestoresFocus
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
    private DebugRustUi? _rust;
    private CancellationTokenSource? _life;
    private long _usedBackAt = -SamePressMs;
    private bool _leaving;
    private bool _opening;
    // A return's card, put back once its section is there (sections arrive one by one).
    private (string Kind, int Column)? _restore;

    public RustDetailPage()
    {
        InitializeComponent();
        Loaded += OnLoaded;
        Unloaded += (_, _) => Close();
        Host.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
        Host.KeyDown += OnHostKey;
        Host.KeyUp += OnHostKeyUp;
        Host.GotFocus += (_, _) => _rust?.SetFocused(true);
        Host.LostFocus += (_, _) => _rust?.SetFocused(false);
    }

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    internal bool DebugIsOpen => _rust is not null;

    public void RestoreFocus() => Host.Focus(FocusState.Programmatic);

    public bool OnBack() => Environment.TickCount64 - _usedBackAt < SamePressMs;

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        // The frame keeps the entry object: Back brings this page's own one, with the card it left from.
        _entry = e.Parameter switch
        {
            RustDetailEntry entry => entry,
            string contentId => new RustDetailEntry(contentId),
            _ => new RustDetailEntry(string.Empty),
        };
        _detail = null;
        _similar = Array.Empty<MediaCard>();
        _collections = null;
        _restore = _entry.Card;
    }

    private void OnLoaded(object sender, RoutedEventArgs e)
    {
        if (_rust is { IsOpen: false }) Close();
        if (_rust is not null) return;
        var compositor = Window.Current.Compositor;
        _container = compositor.CreateContainerVisual();
        _rust = DebugRustUi.OpenDetail(compositor, _container, (float)Host.ActualWidth, (float)Host.ActualHeight, PixelScale,
            OnDetailEvent);
        ElementCompositionPreview.SetElementChildVisual(Host, _container);
        Host.Title = "Detail";
        Application.Current.Suspending += OnSuspending;
        Application.Current.Resuming += OnResuming;
        if (_rust is null) return;
        _rust.SetFocused(false);
        Host.Focus(FocusState.Programmatic);
        _life = new CancellationTokenSource();
        if (_detail is not null) Show(_rust);
        _ = LoadAsync(_rust, _life.Token);
        if (Session.Client is { } client) _ = LoadAudioPolicyAsync(_rust, client, _life.Token);
    }

    private void Close()
    {
        Application.Current.Suspending -= OnSuspending;
        Application.Current.Resuming -= OnResuming;
        _life?.Cancel();
        _life?.Dispose();
        _life = null;
        ElementCompositionPreview.SetElementChildVisual(Host, null);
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
    private async Task LoadAsync(DebugRustUi rust, CancellationToken token)
    {
        if (Session.Client is not { } client || _entry.ContentId.Length == 0) return;
        try
        {
            var detail = await client.Detail.GetAsync(_entry.ContentId).WaitAsync(token);
            if (token.IsCancellationRequested || !ReferenceEquals(rust, _rust)) return;
            _detail = detail;
            Show(rust);
            if (!detail.ShowsSupportingSections || detail.Type == "episode") return;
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
            if (_detail is null && ReferenceEquals(rust, _rust)) ShowError(rust, "This title isn't available anymore.");
        }
        catch (Exception ex)
        {
            Log.Error($"Rust detail {_entry.ContentId} load", ex);
            if (_detail is null && ReferenceEquals(rust, _rust)) ShowError(rust, $"Couldn't load this title. {ex.Message}");
        }
    }

    private bool Owns(DebugRustUi rust, ItemDetail detail, CancellationToken token) =>
        !token.IsCancellationRequested && ReferenceEquals(rust, _rust) && _detail?.ContentId == detail.ContentId;

    /// <summary>DetailPage.LoadCollectionsAsync: the collection's preview or "Also in"; a failed read shows none.</summary>
    private async Task LoadCollectionsAsync(DebugRustUi rust, SiloClient client, ItemDetail detail, CancellationToken token)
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
    private async Task LoadAudioPolicyAsync(DebugRustUi rust, SiloClient client, CancellationToken token)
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

    private void ShowError(DebugRustUi rust, string message)
    {
        rust.SetDetailState(DebugRustUi.DetailState.Error, message, HomeFeedback.RetryLabel);
        Host.Clear();
    }

    /// <summary>DetailPage.ShowPlaybackSummary for the automatic selection: "credit · audio · subtitles · quality".</summary>
    private string DetailsLine(ItemDetail detail)
    {
        var selection = PlaybackSelection.Auto;
        var version = PlaybackFormatting.SelectDisplayVersion(detail, selection);
        var automaticAudio = PlaybackAudioSelection.AutomaticAudioOrdinal(version, _preferredAudioLanguage, _audioCapabilities);
        var values = _summary.Update(detail, null, null, transitioning: false,
            selection.FileId, selection.AudioIndex, selection.SubtitleIndex,
            automaticAudioResolutionKnown: _audioCapabilities is not null,
            automaticAudioTrackOrdinal: automaticAudio, subtitleAutoContext: _subtitleAutoContext,
            selectedEditionId: selection.EditionId);
        return LayoutV2Editorial.Details(detail.CreditLine, values);
    }

    private void Show(DebugRustUi rust)
    {
        if (_detail is not { } detail) return;
        var prefs = MenuCardOverlays.Current;
        var raster = XamlRoot?.RasterizationScale ?? RailSlotLayout.PixelScaleAt1080p;
        CardOverlayMetrics? metrics = prefs is null ? null : CardOverlayMetrics.Measure(prefs.Preset, prefs.Style, LayoutV2.Tokens.Poster.Width, false,
            LayoutV2.Tokens.Poster.Width, raster);
        var hero = RustDetailItems.Hero(detail, DetailsLine(detail));
        _actions = RustDetailItems.Actions(detail, HeroTrailer(detail) is not null);
        IReadOnlyList<RustGridBadge> CardBadges(MediaCard card) =>
            card.IsCollection ? Array.Empty<RustGridBadge>() : Badges(card, prefs, metrics);
        var sections = new List<(string Kind, RustDetailSection Section)>();
        if (detail.ShowsSupportingSections)
        {
            sections.Add(("cast", RustDetailItems.Cast(detail)));
            sections.Add(("trailers", RustDetailItems.Trailers(detail)));
            if (_collections is { } row) sections.Add(("collections", RustDetailItems.Posters(row.Title, row.Cards, CardBadges)));
            sections.Add(("related", RustDetailItems.Posters(detail.SimilarTitle, _similar, CardBadges)));
            // DetailPage's DetailsSection, shown with the supporting sections: last, under the rows (a large block:
            // it scrolls the page, ui-pages B.1).
            sections.Add(("details", RustDetailItems.Facts(detail)));
        }
        sections.RemoveAll(entry => entry.Section.Stops == 0);
        _kinds.Clear();
        _kinds.AddRange(sections.Select(entry => entry.Kind));
        _sections = sections.Select(entry => entry.Section).ToList();
        _pictures.Clear();
        foreach (var uri in new[] { detail.LogoUrl, detail.BackdropUrl })
            if (uri is not null) _pictures[uri.ToString()] = uri;
        // Every card's picture key is its artwork URL.
        foreach (var card in _sections.SelectMany(section => section.Cards))
            if (card.Picture is { } key && Uri.TryCreate(key, UriKind.Absolute, out var uri)) _pictures[key] = uri;
        // The focused card by its section's kind, re-sent on every update: a section arriving late (the collections
        // row) goes before others, and bale_ui keeps focus by index. A return's card first, once its section is there.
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
        rust.SetDetail(RustDetailItems.Json(hero, _actions, _sections, metrics, prefs?.Preset ?? CardOverlayPreset.Classic),
            focus.Item1, focus.Item2);
        if (focus.Item1 < 0 && _restore is null && _entry.Card is null && _entry.Action >= 0 && _entry.Action < _actions.Count)
            rust.FocusAction(_entry.Action);
        rust.SetDetailState(DebugRustUi.DetailState.Content);
        Host.SetItems(Array.Empty<string>(), append: false);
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
            var (fill, ink, edge) = CardOverlayLayer.ColorsFor(prefs, badge);
            return new RustGridBadge(badge.Position, RustGridItems.BadgeText(badge, prefs.Preset, m.Uppercase),
                RustGridItems.Argb(fill), RustGridItems.Argb(ink), RustGridItems.Argb(edge));
        }).ToList();
    }

    private void OnDetailEvent(DebugRustUi.DetailEventKind kind, int first, int second, string text)
    {
        if (_rust is not { } rust || _life is not { } life) return;
        switch (kind)
        {
            case DebugRustUi.DetailEventKind.Card:
                OpenCard(first, second, text);
                break;
            case DebugRustUi.DetailEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                {
                    if (_pictures.TryGetValue(key, out var uri)) _ = DeliverPictureAsync(rust, key, uri, life.Token);
                    else rust.DetailPicture(key, null);
                }
                break;
            case DebugRustUi.DetailEventKind.Focus:
                _entry.Card = first >= 0 && first < _kinds.Count ? (_kinds[first], second) : null;
                _entry.Action = first == -1 ? second : -1;
                Host.FocusChanged(first < -1 ? -1 : 0, text);
                break;
            case DebugRustUi.DetailEventKind.Action:
                _ = RunActionAsync(first, text);
                break;
            case DebugRustUi.DetailEventKind.Synopsis:
                Log.Info("Rust detail: the synopsis reader is not built yet");
                break;
            case DebugRustUi.DetailEventKind.Button:
                rust.SetDetailState(DebugRustUi.DetailState.Loading);
                _ = LoadAsync(rust, life.Token);
                break;
        }
    }

    /// <summary>DetailPage's action buttons: Play and Start Over to the player, Trailer, Watchlist toggled on the server.</summary>
    private async Task RunActionAsync(int index, string kind)
    {
        if (_detail is not { } detail || Session.Client is not { } client) return;
        switch (kind)
        {
            case "play":
            case "restart":
                if (_opening) return;
                _opening = true;
                try
                {
                    var playable = await client.Detail.GetAsync(detail.PlayTargetId);
                    if (_rust is null || playable.PlaysEpisodes) return;
                    // DetailPage.LaunchSelection reads the selectors' choices; there are none here yet: Auto.
                    Frame.Navigate(typeof(PlayerPage), new PlayerRequest(playable, PlaybackSelection.Auto, kind == "restart" ? 0.0 : null));
                }
                catch (Exception ex)
                {
                    Log.Error("Rust detail: player handoff", ex);
                }
                finally
                {
                    _opening = false;
                }
                break;
            case "trailer":
                if (HeroTrailer(detail) is { } trailer) await PlayTrailerAsync(trailer);
                break;
            case "watchlist":
                var on = !detail.Flags.InWatchlist;
                try
                {
                    await client.Detail.SetWatchlistAsync(detail.ContentId, on);
                    if (_detail?.ContentId != detail.ContentId || _rust is not { } rust) return;
                    _detail = _detail with { Flags = _detail.Flags with { InWatchlist = on } };
                    _entry.Action = index;
                    _entry.Card = null;
                    Show(rust);
                    rust.FocusAction(index);
                }
                catch (Exception ex)
                {
                    Log.Error("Rust detail: watchlist", ex);
                }
                break;
            default:
                Log.Info($"Rust detail: {kind} is not built yet");
                break;
        }
    }

    /// <summary>
    /// DetailPage.PlayTrailerAsync: a local extra plays in the player from its start; a YouTube trailer goes to the app
    /// that opens youtube.com links, with Android's toast when none does. A trailer's link is never logged.
    /// </summary>
    private async Task PlayTrailerAsync(TrailerCard card)
    {
        if (_opening || Session.Client is not { } client) return;
        _opening = true;
        try
        {
            switch (TrailerLaunch.For(card))
            {
                case ExtraPlayback extra:
                    var playable = await client.Detail.GetAsync(extra.ContentId);
                    if (_rust is null) return;
                    if (TrailerLaunch.Selection(playable, extra) is { } selection)
                        Frame.Navigate(typeof(PlayerPage), new PlayerRequest(playable, selection, TrailerLaunch.StartPosition));
                    else ExitNotice.ShowShort("Couldn't load playback details. Try again.");
                    break;
                case TrailerLink link:
                    if (!(TrailerLaunch.IsAllowedLink(link.Link) && await Launcher.LaunchUriAsync(link.Link)))
                        ExitNotice.ShowShort(TrailerLaunch.NoAppMessage);
                    break;
                default:
                    ExitNotice.ShowShort("Couldn't load playback details. Try again.");
                    break;
            }
        }
        catch (Exception ex)
        {
            Log.Info($"Rust detail trailer type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}");
        }
        finally
        {
            _opening = false;
        }
    }

    /// <summary>
    /// DetailPage's rails: a trailer plays; a related or collection title opens its own Detail on this frame (Back
    /// returns here, on the card); a collection opens its grid. A person's page is not built yet.
    /// </summary>
    private void OpenCard(int section, int column, string id)
    {
        if (section < 0 || section >= _kinds.Count || _detail is not { } detail || Session.Client is not { } client) return;
        _entry.Card = (_kinds[section], column);
        _entry.Action = -1;
        switch (_kinds[section])
        {
            case "trailers":
                if (detail.Trailers.FirstOrDefault(card => card.Key == id) is { } trailer) _ = PlayTrailerAsync(trailer);
                break;
            case "related":
                if (_similar.FirstOrDefault(card => card.ContentId == id) is { } related) OpenTitle(related);
                break;
            case "collections":
                if (_collections is not { } row || row.Cards.FirstOrDefault(card => card.ContentId == id) is not { } card) return;
                if (card.IsCollection)
                {
                    var source = row.Open(card, client.LibraryBrowse);
                    Frame.Navigate(GridPages.For(source), new CatalogGridEntry(source, client));
                }
                else OpenTitle(card);
                break;
            default:
                Log.Info("Rust detail: the person page is not built yet");
                break;
        }
    }

    private void OpenTitle(MediaCard card)
    {
        if (card.ContentId == _entry.ContentId) return;
        if (card.Type == "movie") Frame.Navigate(typeof(RustDetailPage), new RustDetailEntry(card.ContentId));
        else Frame.Navigate(typeof(DetailPage), card.Type is null ? card.ContentId : new DetailLoadingEntry(card.ContentId, card.Type));
    }

    private async Task DeliverPictureAsync(DebugRustUi rust, string key, Uri uri, CancellationToken cancellation)
    {
        string? path;
        try
        {
            path = await Artwork.CachedFileAsync(uri);
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail artwork", ex);
            path = null;
        }
        if (!cancellation.IsCancellationRequested && ReferenceEquals(rust, _rust)) rust.DetailPicture(key, path);
    }

    private void OnHostKey(object sender, KeyRoutedEventArgs e)
    {
        _leaving = false;
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case DebugRustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case DebugRustUi.KeyReply.LeaveUp:
                // TB-9: Up from the first zone goes to the back bar; Down from it comes back (BackBar.TryDirection).
                BackBar.FocusFor(this);
                e.Handled = true;
                break;
            case DebugRustUi.KeyReply.LeaveBack:
                // Unhandled: Bale's own Back takes it (App.GoBack: back to the page Detail was opened from).
                _leaving = true;
                break;
        }
    }

    private void OnHostKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (!_leaving && _rust?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
    }

    private void OnSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnResuming(object? sender, object e) => _rust?.Resume();
}

/// <summary>A Rust Detail page's navigation parameter: the title, and where focus was when the page was left.</summary>
internal sealed class RustDetailEntry(string contentId)
{
    public string ContentId { get; } = contentId;

    /// <summary>The focused card: its section's kind (cast, trailers, collections, related) and column.</summary>
    public (string Kind, int Column)? Card { get; set; }

    /// <summary>The focused action, or -1.</summary>
    public int Action { get; set; } = -1;
}
#endif
