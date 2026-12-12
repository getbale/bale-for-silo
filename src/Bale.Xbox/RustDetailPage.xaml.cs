#if DEBUG_SERVER
using System.Text.Json;
using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Microsoft.Kiota.Abstractions;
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
/// (docs/debug-tools.md); DetailPage otherwise. First stage: the hero, the action row, Cast &amp; Crew and Related. This
/// page loads the title (client.Detail), fetches artwork, and keeps Play, Start Over, Watchlist and Back; Rust draws
/// the page and moves focus. Not there yet: the synopsis reader, Trailer, More, the playback selectors, the remaining
/// sections, and series.
/// </summary>
public sealed partial class RustDetailPage : Page, IBackHandler, IRestoresFocus
{
    /// <summary>A system Back this soon after the page used a Back key is the same press.</summary>
    private const long SamePressMs = 500;

    private readonly Dictionary<string, Uri> _pictures = new(StringComparer.Ordinal);
    private string _contentId = string.Empty;
    private ItemDetail? _detail;
    private IReadOnlyList<MediaCard> _similar = Array.Empty<MediaCard>();
    private IReadOnlyList<RustDetailSection> _sections = Array.Empty<RustDetailSection>();
    private IReadOnlyList<RustDetailAction> _actions = Array.Empty<RustDetailAction>();
    private ContainerVisual? _container;
    private DebugRustUi? _rust;
    private CancellationTokenSource? _life;
    private long _usedBackAt = -SamePressMs;
    private bool _leaving;
    private bool _opening;
    // Where focus was (Rust's Focus event): a card to come back to after the player or another title.
    private (int Section, int Column)? _focusCard;
    private int _focusAction = -1;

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
        var id = e.Parameter switch
        {
            string contentId => contentId,
            DetailLoadingEntry entry => entry.ContentId,
            LandingDetailEntry entry => entry.ContentId,
            _ => string.Empty,
        };
        if (id == _contentId) return;
        _contentId = id;
        _detail = null;
        _similar = Array.Empty<MediaCard>();
        _focusCard = null;
        _focusAction = -1;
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
        // Back from the player or another title: the title kept, focus where it was.
        if (_detail is not null) Show(_rust);
        _ = LoadAsync(_rust, _life.Token);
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

    /// <summary>DetailPage.LoadAsync for a movie: the title, then its Related row after the hero (never in its path).</summary>
    private async Task LoadAsync(DebugRustUi rust, CancellationToken token)
    {
        if (Session.Client is not { } client || _contentId.Length == 0) return;
        try
        {
            var detail = await client.Detail.GetAsync(_contentId).WaitAsync(token);
            if (token.IsCancellationRequested || !ReferenceEquals(rust, _rust)) return;
            _detail = detail;
            Show(rust);
            if (!detail.ShowsSupportingSections || detail.Type == "episode") return;
            var similar = await client.Detail.SimilarAsync(detail.ContentId, token);
            if (token.IsCancellationRequested || !ReferenceEquals(rust, _rust) || _detail?.ContentId != detail.ContentId) return;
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
            Log.Error($"Rust detail {_contentId} load", ex);
            if (_detail is null && ReferenceEquals(rust, _rust)) ShowError(rust, $"Couldn't load this title. {ex.Message}");
        }
    }

    private void ShowError(DebugRustUi rust, string message)
    {
        rust.SetDetailState(DebugRustUi.DetailState.Error, message, HomeFeedback.RetryLabel);
        Host.Clear();
    }

    private void Show(DebugRustUi rust)
    {
        if (_detail is not { } detail) return;
        var prefs = MenuCardOverlays.Current;
        var raster = XamlRoot?.RasterizationScale ?? RailSlotLayout.PixelScaleAt1080p;
        CardOverlayMetrics? metrics = prefs is null ? null : CardOverlayMetrics.Measure(prefs.Preset, prefs.Style, LayoutV2.Tokens.Poster.Width, false,
            LayoutV2.Tokens.Poster.Width, raster);
        // The details line before the playback summary has loaded: the credit alone (DetailPage shows audio,
        // subtitles and quality once its selectors have read the versions).
        var hero = RustDetailItems.Hero(detail, DetailsLine.Format(detail.CreditLine, null, null, null));
        _actions = RustDetailItems.Actions(detail, HasTrailer(detail));
        var sections = new List<RustDetailSection>();
        if (detail.ShowsSupportingSections && detail.Cast.Count > 0) sections.Add(RustDetailItems.Cast(detail));
        if (_similar.Count > 0)
            sections.Add(RustDetailItems.Posters(detail.SimilarTitle, _similar, card => card.IsCollection ? Array.Empty<RustGridBadge>() : Badges(card, prefs, metrics)));
        _sections = sections.Where(section => section.Cards.Count > 0).ToList();
        _pictures.Clear();
        foreach (var uri in new[] { detail.LogoUrl, detail.BackdropUrl })
            if (uri is not null) _pictures[uri.ToString()] = uri;
        foreach (var card in _sections.SelectMany(section => section.Cards))
            if (card.Picture is { } key && Uri.TryCreate(key, UriKind.Absolute, out var uri)) _pictures[key] = uri;
        var focus = _focusCard is { } at && at.Section < _sections.Count && at.Column < _sections[at.Section].Cards.Count ? at : (-1, -1);
        rust.SetDetail(RustDetailItems.Json(hero, _actions, _sections, metrics, prefs?.Preset ?? CardOverlayPreset.Classic),
            focus.Item1, focus.Item2);
        if (focus.Item1 < 0 && _focusAction >= 0 && _focusAction < _actions.Count) rust.FocusAction(_focusAction);
        rust.SetDetailState(DebugRustUi.DetailState.Content);
        Host.SetItems(Array.Empty<string>(), append: false);
    }

    private static bool HasTrailer(ItemDetail detail) =>
        detail.Trailers.Any(card => TrailerLaunch.For(card) is TrailerLink or ExtraPlayback);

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
                (_focusCard, _focusAction) = first switch
                {
                    >= 0 => ((first, second), -1),
                    -1 => (null, second),
                    _ => (null, -1),
                };
                Host.FocusChanged(first < -1 ? -1 : 0, text);
                break;
            case DebugRustUi.DetailEventKind.Action:
                _ = RunActionAsync(first, text);
                break;
            case DebugRustUi.DetailEventKind.Synopsis:
                Log.Info("Rust detail: the synopsis reader is not in the first stage");
                break;
            case DebugRustUi.DetailEventKind.Button:
                rust.SetDetailState(DebugRustUi.DetailState.Loading);
                _ = LoadAsync(rust, life.Token);
                break;
        }
    }

    /// <summary>DetailPage's action buttons: Play and Start Over to the player, Watchlist toggled on the server.</summary>
    private async Task RunActionAsync(int index, string kind)
    {
        if (_detail is not { } detail || Session.Client is not { } client || ShellPage.Current is not { } shell) return;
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
                    // DetailPage.LaunchSelection reads the selectors' choices; the first stage has none: Auto.
                    shell.OpenPlayer(new PlayerRequest(playable, PlaybackSelection.Auto, kind == "restart" ? 0.0 : null));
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
            case "watchlist":
                var on = !detail.Flags.InWatchlist;
                try
                {
                    await client.Detail.SetWatchlistAsync(detail.ContentId, on);
                    if (_detail?.ContentId != detail.ContentId || _rust is not { } rust) return;
                    _detail = _detail with { Flags = _detail.Flags with { InWatchlist = on } };
                    _focusAction = index;
                    _focusCard = null;
                    Show(rust);
                }
                catch (Exception ex)
                {
                    Log.Error("Rust detail: watchlist", ex);
                }
                break;
            default:
                Log.Info($"Rust detail: {kind} is not in the first stage");
                break;
        }
    }

    /// <summary>DetailPage's rails: a related title to its own Detail; a person's page is not in the first stage.</summary>
    private void OpenCard(int section, int column, string id)
    {
        if (section < 0 || section >= _sections.Count || ShellPage.Current is not { } shell) return;
        if (_sections[section].Shape == "cast")
        {
            Log.Info("Rust detail: the person page is not in the first stage");
            return;
        }
        if (_similar.FirstOrDefault(card => card.ContentId == id) is { } card) shell.OpenDetail(card.ContentId, card.Type);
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
#endif
