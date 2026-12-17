using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.People;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.System;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>
/// A person's page drawn by native/bale-ui (ui-pages.md B.2 item 7), for the debug switch `rust-person`
/// (docs/debug-tools.md); PersonPage otherwise. The same profile, filters, filmography and return card as PersonPage:
/// this page loads and pages them and fetches artwork, Rust draws the info box, the filter pills and the cards and moves
/// focus; the bio opens in PersonPage's reader.
/// </summary>
public sealed partial class RustPersonPage : Page, IBackHandler, IRestoresFocus, IRustSurface
{
    /// <summary>A system Back this soon after the page used a Back key is the same press.</summary>
    private const long SamePressMs = 500;

    private static readonly ArtworkWidths WorksArtwork = ArtworkWidths.Tv1080 with { Poster = 276 };

    // Picture keys (content ids, and the photo's URL) to their artwork.
    private readonly Dictionary<string, Uri> _pictures = new(StringComparer.Ordinal);
    private PersonPageEntry? _entry;
    private ContainerVisual? _container;

    private readonly RustPageFailure _failure;

    private RustPageLayer? _layer;

    RustPageLayer? IRustSurface.RustLayer => _layer;
    private RustUi? _rust;
    private CancellationTokenSource? _life;
    private int _sent;
    private long _usedBackAt = -SamePressMs;
    private bool _leaving;
    // While a filter reloads: Rust's focus on its first card isn't the card to come back to.
    private bool _restoring;

    public RustPersonPage()
    {
        InitializeComponent();
        _failure = new RustPageFailure(Root, () => OnLoaded(this, new RoutedEventArgs()));
        AccentGradient.Attach(Root);
        Loaded += OnLoaded;
        Unloaded += OnUnloaded;
        Host.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
        Host.KeyDown += OnHostKey;
        Host.KeyUp += OnHostKeyUp;
        Host.GotFocus += (_, _) => _rust?.SetFocused(true);
        Host.LostFocus += (_, _) => _rust?.SetFocused(false);
        _cardMenu = new RustCardMenuHost(this, Root, Host, () => _rust, FocusedCardTarget);
        BiographyReader.Dismissed += RestoreFocus;
    }

    public void RestoreFocus()
    {
        if (_failure.Focus() || BiographyReader.IsOpen) return;
        Host.Focus(FocusState.Programmatic);
    }

    public bool OnBack()
    {
        if (BiographyReader.Dismiss()) return true;
        if (Environment.TickCount64 - _usedBackAt < SamePressMs) return true;
        if (_leaving || _rust is null) return false;
        return _rust.Key(VirtualKey.Escape, down: true, repeat: false) == RustUi.KeyReply.Handled;
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        _entry = e.Parameter as PersonPageEntry ?? new PersonPageEntry(e.Parameter as string ?? string.Empty);
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        BiographyReader.Hide();
        base.OnNavigatedFrom(e);
    }

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private async void OnLoaded(object sender, RoutedEventArgs e)
    {
        if (_rust is { IsOpen: false }) Close();
        if (_rust is not null || _entry is not { } entry) return;
        var compositor = Window.Current.Compositor;
        _container = compositor.CreateContainerVisual();
        var container = _container;
        _rust = RustPageFailure.Open(() => RustUi.OpenGrid(compositor, container, (float)Host.ActualWidth,
            (float)Host.ActualHeight, PixelScale, RustPersonItems.Heading, OnGridEvent));
        if (_rust is null)
        {
            _container?.Dispose();
            _container = null;
            _failure.Show();
            return;
        }
        _failure.Hide();
        _layer = RustPageLayer.Attach(Host, _container);
        Host.Title = entry.Profile?.Name ?? "Person";
        Application.Current.Suspending += OnSuspending;
        Application.Current.Resuming += OnResuming;
        RestoreFocus();
        if (_rust is not { } rust || Session.Client is not { } client) return;
        _life = new CancellationTokenSource();
        var life = _life.Token;
        SendPerson();
        SendHeader();
        // PM-Grid-1: a person's page opens on its first header control ("All"), as PersonPage; Back from Detail returns
        // to the card instead (below).
        if (!entry.Works.HasLoaded) rust.FocusControl(0);
        if (!entry.FiltersLoaded)
        {
            // TvPersonDetailViewModel.kt: audiobook works wait for Settings › General › Show Audiobooks.
            entry.ShowAudiobooks = TopMenuSettings.ShowAudiobooks(client);
            _ = LoadFiltersAsync(rust, client, life);
        }
        if (entry.Profile is null)
        {
            await LoadProfileAsync(rust, client, life);
            return;
        }
        if (entry.Works.HasLoaded)
        {
            // Back from Detail: the works kept, focus on the card left.
            Show(rust, entry, append: false);
            FocusReturnCard(rust, entry);
            return;
        }
        await LoadWorksAsync(rust, entry.Works.Begin(entry.Works.Filter), life);
    }

    private void OnUnloaded(object sender, RoutedEventArgs e) => Close();

    private void Close()
    {
        Application.Current.Suspending -= OnSuspending;
        Application.Current.Resuming -= OnResuming;
        _life?.Cancel();
        _life?.Dispose();
        _life = null;
        _entry?.Works.StopLoading();
        _layer?.Detach();
        _layer = null;
        _rust?.Dispose();
        _rust = null;
        _container?.Dispose();
        _container = null;
        _pictures.Clear();
        Host.Clear();
        _sent = 0;
    }

    /// <summary>PersonPage.LoadProfileAsync: the profile, then the works; an error with Retry when it fails.</summary>
    private async Task LoadProfileAsync(RustUi rust, Bale.Core.SiloClient client, CancellationToken cancellation)
    {
        if (_entry is not { } entry) return;
        rust.SetAction(null);
        rust.SetState(RustUi.GridState.Loading);
        try
        {
            var person = await client.People.GetAsync(entry.PersonId, cancellation);
            if (cancellation.IsCancellationRequested || !ReferenceEquals(rust, _rust)) return;
            entry.Profile = person;
            Host.Title = person.Name;
            SendPerson();
            await LoadWorksAsync(rust, entry.Works.Begin(entry.Works.Filter), cancellation);
        }
        catch (OperationCanceledException) when (cancellation.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            Log.Error("Rust person load", ex);
            if (!cancellation.IsCancellationRequested && ReferenceEquals(rust, _rust))
                rust.SetState(RustUi.GridState.Error, "Couldn't load this person.");
        }
    }

    private async Task LoadFiltersAsync(RustUi rust, Bale.Core.SiloClient client, CancellationToken cancellation)
    {
        if (_entry is not { } entry) return;
        try
        {
            var filters = await client.People.FiltersAsync(entry.PersonId, TopMenuSettings.ShowAudiobooks(client), cancellation);
            if (cancellation.IsCancellationRequested || !ReferenceEquals(rust, _rust)) return;
            entry.Filters = filters;
            entry.FiltersLoaded = true;
            entry.ShowAudiobooks = filters.Contains(PersonMediaFilter.Audiobooks);
            if (!filters.Contains(entry.Works.Filter)) await ApplyFilterAsync(rust, PersonMediaFilter.All, cancellation);
            else SendHeader();
        }
        catch (OperationCanceledException) when (cancellation.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            Log.Error("Rust person filters", ex);
        }
    }

    /// <summary>PersonPage.ApplyFilterAsync: the works start again under the new filter; focus stays on its pill.</summary>
    private async Task ApplyFilterAsync(RustUi rust, PersonMediaFilter filter, CancellationToken cancellation)
    {
        if (_entry is not { } entry) return;
        if (filter == entry.Works.Filter && entry.Works.Error is null) return;
        entry.ReturnItemId = null;
        entry.ReturnItemIndex = 0;
        var request = entry.Works.Begin(filter);
        SendHeader();
        _restoring = true;
        try
        {
            await LoadWorksAsync(rust, request, cancellation);
        }
        finally
        {
            _restoring = false;
        }
    }

    private async Task LoadWorksAsync(RustUi rust, PersonWorksRequest request, CancellationToken cancellation)
    {
        if (_entry is not { } entry || Session.Client is not { } client) return;
        if (request.Append) rust.SetMore(RustUi.GridMore.Loading);
        else
        {
            _sent = 0;
            rust.SetItems(RustGridItems.Json([], null, CardOverlayPreset.Classic, null), append: false);
            Host.SetItems([], append: false);
            rust.SetState(RustUi.GridState.Loading);
        }
        try
        {
            var page = await client.People.WorksAsync(entry.PersonId, request.Filter, WorksArtwork, request.Continuation,
                entry.ShowAudiobooks, cancellation);
            if (cancellation.IsCancellationRequested || !ReferenceEquals(rust, _rust) || !entry.Works.Apply(request, page)) return;
        }
        catch (OperationCanceledException) when (cancellation.IsCancellationRequested)
        {
            return;
        }
        catch (Exception ex)
        {
            Log.Error("Rust person works", ex);
            if (cancellation.IsCancellationRequested || !ReferenceEquals(rust, _rust) || !entry.Works.Fail(request)) return;
        }
        Show(rust, entry, request.Append);
    }

    /// <summary>Gives Rust the cards it hasn't had, the counts, and the works' state.</summary>
    private void Show(RustUi rust, PersonPageEntry entry, bool append)
    {
        var works = entry.Works;
        if (!append) _sent = 0;
        // PersonPage.UpdateLayoutV2Counts: a filter's count once known.
        if (works.HasLoaded && (works.Total > 0 || !works.HasMore))
            entry.KnownWorkCounts[works.Filter] = works.Total > 0 ? works.Total : works.Items.Count;
        SendPerson();
        SendHeader();
        if (works.Items.Count == 0 && works.Error is { } error)
        {
            rust.SetAction(null);
            rust.SetState(RustUi.GridState.Error, error);
            return;
        }
        var fresh = works.Items.Skip(_sent).ToList();
        if (fresh.Count > 0 || _sent == 0)
        {
            foreach (var card in fresh)
                if (card.ImageUrl is { } uri) _pictures[card.ContentId] = uri;
            var prefs = MenuCardOverlays.Current;
            var metrics = prefs is null ? (CardOverlayMetrics?)null : CardOverlayMetrics.Measure(prefs.Preset, prefs.Style,
                LayoutV2.Tokens.Poster.Width, false, LayoutV2.Tokens.Poster.Width, XamlRoot?.RasterizationScale ?? RailSlotLayout.PixelScaleAt1080p);
            var items = fresh.Select(card => RustGridItems.From(card, Badges(card, prefs, metrics))).ToList();
            rust.SetItems(RustGridItems.Json(items, metrics, prefs?.Preset ?? CardOverlayPreset.Classic, null), _sent > 0);
            Host.SetItems(items.Select(item => item.Name), _sent > 0);
            _sent = works.Items.Count;
        }
        if (works.Items.Count == 0 && works.HasLoaded)
        {
            var empty = MediaGridEmptyState.Filmography;
            rust.SetAction(null);
            rust.SetState(RustUi.GridState.Empty, empty.Title, empty.Body);
        }
        else
        {
            rust.SetState(RustUi.GridState.Content);
        }
        rust.SetMore(works.Error is not null ? RustUi.GridMore.Failed
            : works.IsLoading ? RustUi.GridMore.Loading : RustUi.GridMore.Idle);
    }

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

    private void SendPerson()
    {
        if (_rust is not { } rust || _entry is not { } entry) return;
        if (entry.Profile?.PhotoUrl is { } photo) _pictures[photo.ToString()] = photo;
        rust.SetPerson(RustPersonItems.PersonJson(entry.Profile, entry.KnownWorkCounts, DateOnly.FromDateTime(DateTime.Today)));
    }

    private void SendHeader()
    {
        if (_rust is not { } rust || _entry is not { } entry) return;
        rust.SetHeader(RustPersonItems.HeaderJson(entry.Filters, entry.Works.Filter, entry.KnownWorkCounts));
    }

    private static void FocusReturnCard(RustUi rust, PersonPageEntry entry)
    {
        var items = entry.Works.Items;
        if (items.Count == 0 || entry.ReturnItemId is not { } id) return;
        var index = -1;
        for (var i = 0; i < items.Count; i++)
            if (items[i].ContentId == id) { index = i; break; }
        rust.FocusItem(index >= 0 ? index : Math.Clamp(entry.ReturnItemIndex, 0, items.Count - 1));
    }

    private void OnGridEvent(RustUi.GridEventKind kind, int first, int second, string text)
    {
        if (_rust is not { } rust || _entry is not { } entry || _life is not { } life) return;
        switch (kind)
        {
            case RustUi.GridEventKind.Activate:
                var items = entry.Works.Items;
                if (first < 0 || first >= items.Count || items[first].ContentId != text) return;
                entry.ReturnItemId = text;
                entry.ReturnItemIndex = first;
                OpenWork(items[first]);
                break;
            case RustUi.GridEventKind.Control:
                if (first >= 0 && first < entry.Filters.Count) _ = ApplyFilterAsync(rust, entry.Filters[first], life.Token);
                break;
            case RustUi.GridEventKind.ControlFocus:
                Host.FocusChanged(-1, text);
                break;
            case RustUi.GridEventKind.Bio:
                if (entry.Profile is { Bio: not null } person && !BiographyReader.IsOpen)
                {
                    var facts = person.Metadata(DateOnly.FromDateTime(DateTime.Today));
                    BiographyReader.ShowReader(new SynopsisReaderContent(person.Name,
                        facts.Count == 0 ? null : string.Join(" · ", facts), Tagline: null, Synopsis: person.Bio));
                }
                break;
            case RustUi.GridEventKind.BioFocus:
                Host.FocusChanged(-1, text);
                break;
            case RustUi.GridEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                {
                    if (_pictures.TryGetValue(key, out var uri)) _ = DeliverPictureAsync(rust, key, uri, life.Token);
                    else rust.Picture(key, null);
                }
                break;
            case RustUi.GridEventKind.Focus:
                _focusedCard = first;
                if (!_restoring && first >= 0 && first < entry.Works.Items.Count)
                {
                    entry.ReturnItemIndex = first;
                    entry.ReturnItemId = entry.Works.Items[first].ContentId;
                }
                Host.FocusChanged(first, text);
                break;
            case RustUi.GridEventKind.NearEnd:
                if (entry.Works.BeginMore() is { } more) _ = LoadWorksAsync(rust, more, life.Token);
                break;
            case RustUi.GridEventKind.Retry:
                if (entry.Profile is null && Session.Client is { } client) _ = LoadProfileAsync(rust, client, life.Token);
                else _ = LoadWorksAsync(rust, entry.Works.Begin(entry.Works.Filter), life.Token);
                break;
            case RustUi.GridEventKind.RetryMore:
                if (entry.Works.BeginMore(retry: true) is { } again) _ = LoadWorksAsync(rust, again, life.Token);
                break;
        }
    }

    /// <summary>PersonPage.OpenWork: Detail for the title (the Rust Detail where rust-detail draws it).</summary>
    private void OpenWork(MediaCard card)
    {
        DetailRoute.Navigate(Frame, card.ContentId, card.Type, new DetailLoadingEntry(card.ContentId, card.Type));
    }

    private async Task DeliverPictureAsync(RustUi rust, string key, Uri uri, CancellationToken cancellation)
    {
        string? path;
        try
        {
            path = await Artwork.CachedFileAsync(uri);
        }
        catch (Exception ex)
        {
            Log.Error("Rust person artwork", ex);
            path = null;
        }
        if (!cancellation.IsCancellationRequested && ReferenceEquals(rust, _rust)) rust.Picture(key, path);
    }

    private void OnHostKey(object sender, KeyRoutedEventArgs e)
    {
        if (_cardMenu.KeyDown(e)) return;
        _leaving = false;
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case RustUi.KeyReply.Handled:
                e.Handled = true;
                if (e.OriginalKey is VirtualKey.Escape or VirtualKey.GamepadB) _usedBackAt = Environment.TickCount64;
                break;
            case RustUi.KeyReply.LeaveUp:
                // Up from the bio (or the pills without one): the back bar, whose Down comes back to Host.
                BackBar.FocusFrom(Host);
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveBack:
                _leaving = true;
                break;
        }
    }

    private void OnHostKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (_cardMenu.KeyUp(e)) return;
        if (!_leaving && _rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
    }

    private readonly RustCardMenuHost _cardMenu;
    private int _focusedCard = -1;

    private RustCardTarget? FocusedCardTarget()
    {
        if (_entry is not { } entry || _focusedCard < 0 || _focusedCard >= entry.Works.Items.Count) return null;
        var index = _focusedCard;
        var before = entry.Works.Items[index];
        if (before.IsCollection) return null;
        return new RustCardTarget(
            before.ContentId,
            before.Flags,
            CardMenu.ForCard(before, false, string.Empty, landing: false),
            (updated, action) => entry.Works.Replace(index, (action == CardAction.Watched ? before.WithPlayed(updated.Played) : before) with { Flags = updated }),
            () => entry.Works.Replace(index, before),
            _rust?.FocusedArt());
    }

    private void OnSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnResuming(object? sender, object e) => _rust?.Resume();
}
