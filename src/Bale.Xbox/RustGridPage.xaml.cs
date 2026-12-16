#if DEBUG_SERVER
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Microsoft.Kiota.Abstractions;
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
/// The grid pages native/bale-ui draws (ui-pages.md B.2 item 2; RustGridPages.Supports: History, Watchlist, Favorites,
/// Explore all, a Collection, a library's Collections and Browse), for the debug switch `rust-grid` (docs/debug-tools.md);
/// CatalogGridPage otherwise. The same source, results and return card as CatalogGridPage: this page loads, pages and
/// fetches artwork, Rust draws the cards and the title line's pills and moves focus; the Sort panel and Filter modal stay
/// XAML (LibraryBrowseOverlay) over it.
/// </summary>
public sealed partial class RustGridPage : Page, IBackHandler, IRestoresFocus, IRustSurface
{
    /// <summary>A system Back this soon after the page used a Back key is the same press.</summary>
    private const long SamePressMs = 500;

    /// <summary>CatalogGridPage's SavedListCaption.</summary>
    private const string SavedListCaption = "No recommendations yet — showing your saved titles.";

    // Picture keys (disk cache identities) to their artwork: what the open page may ask for.
    private readonly Dictionary<string, Uri> _pictures = new(StringComparer.Ordinal);
    private CatalogGridEntry? _entry;
    private ContainerVisual? _container;

    private RustPageLayer? _layer;

    RustPageLayer? IRustSurface.RustLayer => _layer;
    private DebugRustUi? _rust;
    private CancellationTokenSource? _life;
    private int _sent;
    // While the list reloads and pages to the return card: Rust's focus (on its first card until then) isn't the card to
    // come back to.
    private bool _restoring;
    private CatalogGridResults? _quietRead;
    private long _usedBackAt = -SamePressMs;
    private bool _leaving;
    // OnNavigatedTo since the last Loaded: a personal list reloads on such a visit (CatalogGridPage.OnNavigatedTo), not
    // when the shell's frame only reloads its content.
    private bool _navigated;
    // The saved lists' and a Collection's sort and filters.
    private LibraryCatalogSource? _library;
    private LibraryBrowseOverlay? _overlay;
    private bool _filterOpening;
    private IReadOnlyList<RustGridControl> _controls = [];
    // The pill focus is on, or null: kept through a reload the pill started.
    private int? _control;
    // A Collections list's collections, in card order.
    private IReadOnlyList<LibraryCollection> _collections = [];
    private readonly RustCardMenuHost _cardMenu;
    private int _focusedCard = -1;

    public RustGridPage()
    {
        InitializeComponent();
        AccentGradient.Attach(Root);
        Loaded += OnLoaded;
        Unloaded += OnUnloaded;
        Host.SizeChanged += OnHostSizeChanged;
        Host.KeyDown += OnHostKey;
        Host.KeyUp += OnHostKeyUp;
        Host.GotFocus += (_, _) => _rust?.SetFocused(true);
        Host.LostFocus += (_, _) => _rust?.SetFocused(false);
        _cardMenu = new RustCardMenuHost(this, Root, Host, () => _rust, FocusedCardTarget);
    }

    internal bool DebugIsOpen => _rust is not null;

    public void RestoreFocus()
    {
        if (_overlay?.IsOpen == true) return;
        Host.Focus(FocusState.Programmatic);
    }

    /// <summary>In the shell's own frame (For You's saved lists, a library's Collections), under its top bar.</summary>
    private bool Inline => ShellPage.Current is { } shell && !ReferenceEquals(Frame, shell.Frame);

    public bool OnBack()
    {
        if (_overlay?.OnBack() == true) return true;
        if (Environment.TickCount64 - _usedBackAt < SamePressMs) return true;
        if (_leaving || _rust is null) return false;
        // A Back that came without a key, such as a TV remote's.
        return _rust.Key(VirtualKey.Escape, down: true, repeat: false) == DebugRustUi.KeyReply.Handled;
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        _entry = e.Parameter as CatalogGridEntry;
        _navigated = true;
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        _overlay?.Close(restore: false);
        base.OnNavigatedFrom(e);
    }

    /// <summary>
    /// For You picked this saved list again (CatalogGridPage.EnterInlinePersonal): the fallback caption follows the pick
    /// and focus starts on the first card again.
    /// </summary>
    internal bool EnterInlinePersonal(string kind, bool fallback)
    {
        if (_entry is not { InlinePersonal: true } entry || !entry.IsCurrent(Session.Client) || _library?.Query.PersonalList != kind)
            return false;
        entry.SavedListFallback = fallback;
        entry.ReturnItemId = null;
        entry.ReturnItemIndex = 0;
        entry.ReturnLine = 0;
        SendHeader();
        if (entry.Results.Items.Count > 0) _rust?.FocusItem(0);
        RestoreFocus();
        return true;
    }

    /// <summary>This library's Browse is the page (CatalogGridPage.ShowsLibrary).</summary>
    internal bool ShowsLibrary(string libraryId, string? mediaScope) => _entry is { } entry && entry.IsCurrent(Session.Client)
        && _library?.Query is { CollectionId: null, PersonalList: null } query && query.LibraryId == libraryId
        && query.MediaType == mediaScope;

    internal bool ShowsLibraryCollections(string libraryId, string? mediaScope) =>
        _entry is { Source: LibraryCollectionsSource source } entry && entry.IsCurrent(Session.Client)
        && source.LibraryId == libraryId && source.MediaScope == mediaScope;

    /// <summary>
    /// The open Sort panel or Filter modal's keys, as CatalogGridPage routes them; null otherwise (Rust takes the keys
    /// at Host).
    /// </summary>
    internal FocusRoute? RouteFocus(DependencyObject? source, XamlFocusRouter.Input input)
    {
        if (_overlay is not { } overlay || overlay.RouterPanel() is not { } panel) return null;
        var map = new FocusMap([], FocusBackDestination.Pop) with { Overlay = new FocusOverlay(panel.Zone) };
        return XamlFocusRouter.Apply(map, [], source, input, panel, closeOverlay: () => overlay.OnBack(),
            namedEdge: edge => { if (edge == LibraryBrowseOverlay.FacetBack) overlay.ReturnToFacets(); });
    }

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private async void OnLoaded(object sender, RoutedEventArgs e)
    {
        if (_rust is { IsOpen: false }) Close();
        if (_rust is not null || _entry is not { } entry) return;
        var navigated = _navigated;
        _navigated = false;
        var compositor = Window.Current.Compositor;
        _container = compositor.CreateContainerVisual();
        _rust = DebugRustUi.OpenGrid(compositor, _container, (float)Host.ActualWidth, (float)Host.ActualHeight, PixelScale,
            entry.Source.Title, OnGridEvent);
        _layer = RustPageLayer.Attach(Host, _container);
        Host.Title = entry.Source.Title;
        ConfigureOverlay(entry);
        Application.Current.Suspending += OnSuspending;
        Application.Current.Resuming += OnResuming;
        RestoreFocus();
        if (_rust is null) return;
        _life = new CancellationTokenSource();
        if (!entry.IsCurrent(Session.Client))
        {
            var unavailable = MediaGridEmptyState.RowUnavailable;
            _rust.SetState(DebugRustUi.GridState.Empty, unavailable.Title, unavailable.Body);
            return;
        }
        SendHeader();
        if (entry.Results.HasLoaded)
        {
            // Back from Detail (or the shell's frame coming back): the results kept, focus on the card left.
            Show(_rust, entry, append: false);
            if (navigated && RustGridPages.RefreshesOnReturn(entry.Source))
            {
                await RefreshReturnAsync(_rust, entry, _life.Token);
                return;
            }
            if (entry.Results.HasMore && entry.Results.LoadMoreError is null && !entry.Results.IsLoading
                && entry.Results.BeginMore() is { } more)
                _ = LoadAsync(_rust, more, _life.Token);
            return;
        }
        await RefreshAsync(_rust, _life.Token);
    }

    private void ConfigureOverlay(CatalogGridEntry entry)
    {
        if (_overlay is not null || entry.Source is not LibraryCatalogSource library) return;
        _library = library;
        var overlay = new LibraryBrowseOverlay
        {
            UseRust = DebugRustGrid.Enabled,
            FocusHost = () =>
            {
                var took = Host.Focus(FocusState.Programmatic);
                _rust?.SetFocused(true);
                DebugNavigationHistory.Shared.Add("focus", $"grid menu closed: host focus {(took ? "taken" : "refused")}");
                // Temporary trace: who moves focus in the second after the menu closes.
                var until = Environment.TickCount64 + 1000;
                void Trace(object? _, GettingFocusEventArgs a)
                {
                    if (Environment.TickCount64 > until) { FocusManager.GettingFocus -= Trace; return; }
                    static string Name(DependencyObject? o) => o is FrameworkElement f ? $"{f.GetType().Name}#{f.Name}" : o?.GetType().Name ?? "null";
                    DebugNavigationHistory.Shared.Add("focus", $"trace {Name(a.OldFocusedElement)} -> {Name(a.NewFocusedElement)} state={a.FocusState} dir={a.Direction} input={a.InputDevice}");
                }
                FocusManager.GettingFocus += Trace;
                // XAML moves focus off the hidden menu after this call returns; take it back once that has happened.
                _ = Dispatcher.RunAsync(Windows.UI.Core.CoreDispatcherPriority.Low, () =>
                {
                    if (_rust is null || _overlay?.IsOpen == true) return;
                    if (ReferenceEquals(FocusManager.GetFocusedElement(XamlRoot), Host)) return;
                    var again = Host.Focus(FocusState.Programmatic);
                    _rust?.SetFocused(true);
                    DebugNavigationHistory.Shared.Add("focus", $"grid menu closed: focus taken back from fallback {(again ? "ok" : "refused")}");
                });
            },
        };
        _overlay = overlay;
        OverlaySlot.Child = overlay;
        OverlaySlot.Visibility = Visibility.Visible;
        var browse = RustGridPages.IsLibraryBrowse(library);
        overlay.Configure(library, browse && LibraryBrowseSettings.Preserve(entry.Client, library.Query));
        overlay.PreserveChanged += preserve =>
        {
            if (browse) LibraryBrowseSettings.SetPreserve(entry.Client, library.Query, preserve);
        };
        overlay.FilterChanged += filter => _ = ChangeFilterAsync(filter);
        overlay.PanelClosed += filter =>
        {
            // Back to the pill that opened it.
            if (IndexOf(filter ? RustGridControlKind.Filter : RustGridControlKind.Sort) is { } index) _rust?.FocusControl(index);
            RestoreFocus();
        };
    }

    private void OnUnloaded(object sender, RoutedEventArgs e) => Close();

    private void Close()
    {
        Application.Current.Suspending -= OnSuspending;
        Application.Current.Resuming -= OnResuming;
        _life?.Cancel();
        _life?.Dispose();
        _life = null;
        _quietRead = null;
        _entry?.Results.StopLoading();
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

    /// <summary>
    /// Loads the list afresh, as CatalogGridPage's personal grids do on every visit (a return from Detail drops what
    /// changed there), then pages until the return card is found and puts focus on it.
    /// </summary>
    private async Task RefreshAsync(DebugRustUi rust, CancellationToken cancellation)
    {
        if (_entry is not { } entry) return;
        _quietRead = null;
        // PM-Grid-1: a library's Browse enters on Sort the first time (CatalogGridPage's _libraryInitialFocus).
        var initialSort = RustGridPages.IsLibraryBrowse(entry.Source) && !entry.Results.HasLoaded;
        _restoring = true;
        try
        {
            rust.SetState(DebugRustUi.GridState.Loading);
            await LoadAsync(rust, entry.Results.Begin(), cancellation);
            while (!cancellation.IsCancellationRequested && entry.ReturnItemId is { } target
                && !entry.Results.Items.Any(card => card.ContentId == target) && entry.Results.BeginMore() is { } next)
            {
                await LoadAsync(rust, next, cancellation);
            }
        }
        finally
        {
            _restoring = false;
        }
        if (cancellation.IsCancellationRequested || !ReferenceEquals(rust, _rust)) return;
        if (_control is { } control && control < _controls.Count)
        {
            // A pill's change keeps focus on that pill (CatalogGridPage's _libraryReloadFocus).
            rust.FocusControl(control);
            return;
        }
        if (initialSort && entry.Results.Error is null && !entry.Results.Unavailable && IndexOf(RustGridControlKind.Sort) is { } first)
        {
            rust.FocusControl(first);
            return;
        }
        if (entry.Results.Items.Count == 0 || entry.Results.Error is not null)
        {
            // An empty saved list, and an inline one that failed, enter on Sort (TvPersonalScreens.kt PersonalInlineGrid);
            // a pushed one that failed on Retry, which Rust focuses itself.
            var failed = entry.Results.Error is not null && !entry.Results.Unavailable;
            if ((!failed || entry.InlinePersonal) && IndexOf(RustGridControlKind.Sort) is { } sort) rust.FocusControl(sort);
            return;
        }
        FocusReturnCard(rust, entry);
    }

    private static void FocusReturnCard(DebugRustUi rust, CatalogGridEntry entry)
    {
        var index = ReturnIndex(entry);
        if (index >= 0) rust.FocusItem(index);
    }

    private static int ReturnIndex(CatalogGridEntry entry)
    {
        var items = entry.Results.Items;
        if (items.Count == 0) return -1;
        var index = entry.ReturnItemId is { } id ? IndexOf(items, id) : -1;
        return index >= 0 ? index : Math.Clamp(entry.ReturnItemIndex, 0, items.Count - 1);
    }

    /// <summary>Starts the source again after its query changed, at the top (CatalogGridPage.ReloadAsync).</summary>
    private Task ReloadAsync()
    {
        if (_rust is not { } rust || _entry is not { } entry || _life is not { } life || !entry.IsCurrent(Session.Client))
            return Task.CompletedTask;
        entry.ReturnItemId = null;
        entry.ReturnItemIndex = 0;
        entry.ReturnLine = 0;
        return RefreshAsync(rust, life.Token);
    }

    // History and saved lists refresh on return. Keep the displayed data and its activation targets
    // together until the new results include the remembered card, even when it is several pages in.
    private async Task RefreshReturnAsync(DebugRustUi rust, CatalogGridEntry entry, CancellationToken cancellation)
    {
        var fresh = new CatalogGridResults();
        _quietRead = fresh;
        try
        {
            var request = fresh.Begin();
            while (true)
            {
                await LoadAsync(rust, request, cancellation, fresh);
                if (cancellation.IsCancellationRequested || !ReferenceEquals(_quietRead, fresh)
                    || !ReferenceEquals(rust, _rust) || !entry.IsCurrent(Session.Client)) return;
                if (fresh.Error is not null || fresh.LoadMoreError is not null) return;
                if (entry.ReturnItemId is not { } target || fresh.Items.Any(card => card.ContentId == target)
                    || fresh.BeginMore() is not { } next) break;
                request = next;
            }
            entry.Results = fresh;
            Show(rust, entry, append: false);
        }
        finally
        {
            if (ReferenceEquals(_quietRead, fresh)) _quietRead = null;
        }
    }

    private async Task LoadAsync(DebugRustUi rust, CatalogGridRequest request, CancellationToken cancellation,
        CatalogGridResults? staged = null)
    {
        if (_entry is not { } entry) return;
        var results = staged ?? entry.Results;
        if (staged is null && request.Append) rust.SetMore(DebugRustUi.GridMore.Loading);
        try
        {
            if (RustGridPages.IsLibraryBrowse(entry.Source)) DebugServer.ThrowIfCatalogFaulted();
            var page = await entry.Source.LoadPageAsync(entry.Client.Browse, RustGridPages.Artwork(entry.Source), request.Continuation,
                cancellation);
            if (cancellation.IsCancellationRequested || !ReferenceEquals(rust, _rust) || !results.Apply(request, page)) return;
        }
        catch (OperationCanceledException) when (cancellation.IsCancellationRequested)
        {
            return;
        }
        catch (Exception ex)
        {
            Log.Error("Rust grid load", ex);
            var unavailable = RustGridPages.NotFoundIsUnavailable(entry.Source) && ex is ApiException { ResponseStatusCode: 404 };
            if (cancellation.IsCancellationRequested || !ReferenceEquals(rust, _rust)
                || !results.Fail(request, unavailable, RustGridPages.FailureMessage(entry.Source, ex))) return;
        }
        if (staged is null && ReferenceEquals(results, entry.Results)) Show(rust, entry, request.Append);
    }

    /// <summary>Gives Rust the items it hasn't had and the state of the results.</summary>
    private void Show(DebugRustUi rust, CatalogGridEntry entry, bool append)
    {
        var results = entry.Results;
        if (!append)
        {
            _sent = 0;
            _pictures.Clear();
        }
        if (RustGridPages.ShowsError(entry.Source, results) && (!append || results.Error is null))
        {
            SendHeader();
            rust.SetAction(RustGridPages.ErrorAction(entry.Source));
            rust.SetState(DebugRustUi.GridState.Error, RustGridPages.ErrorText(entry.Source, results));
            return;
        }
        var fresh = results.Items.Skip(_sent).ToList();
        if (fresh.Count > 0 || _sent == 0)
        {
            foreach (var card in fresh)
                if (card.ImageUrl is { } uri) _pictures[ArtworkIdentity.Of(uri)] = uri;
            // A Collections list: shelves, no badges (ui-pages.md B.2 item 2).
            var shelves = entry.Source is LibraryCollectionsSource && results.CollectionSections is { } sections
                ? RustGridPages.Shelves(sections) : default;
            _collections = shelves.Collections ?? [];
            var prefs = entry.Source is LibraryCollectionsSource ? null : MenuCardOverlays.Current;
            var metrics = Metrics(prefs);
            var items = fresh.Select((card, i) => RustGridItems.From(card, Badges(card, prefs, metrics)) with
            {
                Picture = card.ImageUrl is { } image ? ArtworkIdentity.Of(image) : null,
                Section = shelves.Shelf is { } shelf && _sent + i < shelf.Count ? shelf[_sent + i] : 0,
            }).ToList();
            rust.SetItems(RustGridItems.Json(items, metrics, prefs?.Preset ?? CardOverlayPreset.Classic, shelves.Names), _sent > 0,
                !append && entry.ReturnItemId is not null ? ReturnIndex(entry) : -1, entry.ReturnLine);
            Host.SetItems(items.Select(item => item.Name), _sent > 0);
            _sent = results.Items.Count;
        }
        SendHeader();
        if (results.Items.Count == 0 && (results.HasLoaded || results.Unavailable))
        {
            var empty = RustGridPages.EmptyState(entry.Source, results);
            rust.SetAction(RustGridPages.EmptyAction(entry.Source, results));
            rust.SetState(DebugRustUi.GridState.Empty, empty.Title, empty.Body);
        }
        else
        {
            rust.SetState(DebugRustUi.GridState.Content);
        }
        rust.SetMore(results.LoadMoreError is not null ? DebugRustUi.GridMore.Failed
            : results.IsLoading ? DebugRustUi.GridMore.Loading : DebugRustUi.GridMore.Idle);
    }

    // The badge preset's metrics at the poster card's width, as CardOverlayLayer measures them; null without badges.
    private CardOverlayMetrics? Metrics(CardOverlayPreferences? prefs) => prefs is not null
        ? CardOverlayMetrics.Measure(prefs.Preset, prefs.Style, LayoutV2.Tokens.Poster.Width, false, LayoutV2.Tokens.Poster.Width,
            XamlRoot?.RasterizationScale ?? RailSlotLayout.PixelScaleAt1080p)
        : null;

    private static IReadOnlyList<RustGridBadge> Badges(MediaCard card, CardOverlayPreferences? prefs, CardOverlayMetrics? metrics)
    {
        if (prefs is null || metrics is not { } m) return Array.Empty<RustGridBadge>();
        var uppercase = m.Uppercase;
        return prefs.Resolve(card.OverlayValues).Select(badge =>
        {
            var (fill, ink, edge) = CardOverlayLayer.ColorsFor(prefs, badge);
            return new RustGridBadge(badge.Position, RustGridItems.BadgeText(badge, prefs.Preset, uppercase),
                RustGridItems.Argb(fill), RustGridItems.Argb(ink), RustGridItems.Argb(edge));
        }).ToList();
    }

    private static int IndexOf(IReadOnlyList<MediaCard> items, string id)
    {
        for (var i = 0; i < items.Count; i++)
            if (items[i].ContentId == id) return i;
        return -1;
    }

    private void OnGridEvent(DebugRustUi.GridEventKind kind, int first, int second, string text)
    {
        if (_rust is not { } rust || _entry is not { } entry || _life is not { } life) return;
        switch (kind)
        {
            case DebugRustUi.GridEventKind.Activate:
                var items = entry.Results.Items;
                if (first < 0 || first >= items.Count || items[first].ContentId != text || !entry.IsCurrent(Session.Client)) return;
                entry.ReturnItemId = text;
                entry.ReturnItemIndex = first;
                entry.ReturnLine = rust.ReturnSlot;
                // A Library tab's pages live in the shell's frame; Detail and a Collection still cover the shell.
                var frame = ShellPage.Current?.Frame ?? Frame;
                if (entry.Source is LibraryCollectionsSource collections)
                {
                    if (first < _collections.Count)
                    {
                        var collection = new CatalogGridEntry(collections.OpenCollection(_collections[first]), entry.Client);
                        frame.Navigate(GridPages.For(collection.Source), collection);
                    }
                    return;
                }
                if (items[first].Collection is { } target)
                {
                    var source = LibraryCatalogSource.Collection(target.LibraryId ?? string.Empty, null,
                        target.ToLibraryCollection(items[first].Title, items[first].ImageUrl), entry.Client.LibraryBrowse);
                    frame.Navigate(GridPages.For(source), new CatalogGridEntry(source, entry.Client));
                    return;
                }
                DetailRoute.Navigate(frame, text, items[first].Type, new DetailLoadingEntry(text, items[first].Type));
                break;
            case DebugRustUi.GridEventKind.Control:
                if (first >= 0 && first < _controls.Count) _ = UseControlAsync(first, _controls[first]);
                break;
            case DebugRustUi.GridEventKind.Action:
                _ = ClearFiltersAsync();
                break;
            case DebugRustUi.GridEventKind.Letter:
                _ = PickLetterAsync(first, second != 0);
                break;
            case DebugRustUi.GridEventKind.ControlFocus:
                // While the page reloads, Rust holds focus on the first pill only because nothing else can take it:
                // not the user's choice, so not the pill to come back to (an A–Z pick from a card, PM-Grid-3).
                if (!_restoring) _control = first;
                _focusedCard = -1;
                Host.FocusChanged(-1, text);
                break;
            case DebugRustUi.GridEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                {
                    if (_pictures.TryGetValue(key, out var uri)) _ = DeliverPictureAsync(rust, key, uri, life.Token);
                    else rust.Picture(key, null);
                }
                break;
            case DebugRustUi.GridEventKind.Focus:
                _control = null;
                _focusedCard = first;
                if (!_restoring && first >= 0 && first < entry.Results.Items.Count)
                {
                    entry.ReturnItemIndex = first;
                    entry.ReturnLine = rust.ReturnSlot;
                    entry.ReturnItemId = entry.Results.Items[first].ContentId;
                }
                Host.FocusChanged(first, text);
                break;
            case DebugRustUi.GridEventKind.NearEnd:
                if (_quietRead is null && entry.Results.BeginMore() is { } more) _ = LoadAsync(rust, more, life.Token);
                break;
            case DebugRustUi.GridEventKind.Retry:
                _ = RefreshAsync(rust, life.Token);
                break;
            case DebugRustUi.GridEventKind.RetryMore:
                if (entry.Results.BeginMore(retry: true) is { } again) _ = LoadAsync(rust, again, life.Token);
                break;
        }
    }

    // Artwork's disk cache, as the XAML cards use it; Rust decodes the file at the size it draws.
    private async Task DeliverPictureAsync(DebugRustUi rust, string key, Uri uri, CancellationToken cancellation)
    {
        string? path;
        var cached = false;
        try
        {
            path = await Artwork.CachedFileAsync(uri, out cached);
        }
        catch (Exception ex)
        {
            Log.Error("Rust grid artwork", ex);
            path = null;
        }
        if (!cancellation.IsCancellationRequested && ReferenceEquals(rust, _rust)) rust.Picture(key, path, cached);
    }

    private void OnHostSizeChanged(object sender, SizeChangedEventArgs e) =>
        _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);

    private void OnHostKey(object sender, KeyRoutedEventArgs e)
    {
        if (_cardMenu.KeyDown(e)) return;
        _leaving = false;
        // The key itself: XAML reads a controller's A as Space and its D-pad as arrows.
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case DebugRustUi.KeyReply.Handled:
                e.Handled = true;
                if (e.OriginalKey is VirtualKey.Escape or VirtualKey.GamepadB) _usedBackAt = Environment.TickCount64;
                break;
            case DebugRustUi.KeyReply.LeaveUp:
                // Up from the first row or the pills: the top bar, as on CatalogGridPage. A pushed page's Back, whose Down
                // comes back to Host (BackBar remembers it), where Rust still has its card; inline, the shell's selected
                // tab.
                if (Inline) ShellPage.Current?.FocusSelectedTab();
                else BackBar.FocusFrom(Host);
                e.Handled = true;
                break;
            case DebugRustUi.KeyReply.LeaveBack:
                // Unhandled: Bale's own Back takes it (App.GoBack), by way of OnBack.
                _leaving = true;
                break;
        }
    }

    private void OnHostKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (_cardMenu.KeyUp(e)) return;
        // A press that leaves belongs to Bale to its end.
        if (!_leaving && _rust?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
    }

    private RustCardTarget? FocusedCardTarget()
    {
        if (_entry is not { } entry || entry.Source is LibraryCollectionsSource || _control is not null
            || _focusedCard < 0 || _focusedCard >= entry.Results.Items.Count) return null;
        var index = _focusedCard;
        var before = entry.Results.Items[index];
        if (before.IsCollection) return null;
        return new RustCardTarget(
            before.ContentId,
            before.Flags,
            CardMenu.ForCard(before, false, string.Empty, landing: false),
            (updated, action) => entry.Results.Replace(index, (action == CardAction.Watched ? before.WithPlayed(updated.Played) : before) with { Flags = updated }),
            () => entry.Results.Replace(index, before),
            _rust?.FocusedArt());
    }

    /// <summary>The count, caption and pills as CatalogGridPage shows them (its toolbar, media kinds and caption).</summary>
    private void SendHeader()
    {
        if (_rust is not { } rust || _entry is not { } entry) return;
        var results = entry.Results;
        var error = RustGridPages.ShowsError(entry.Source, results);
        var shown = !error || RustGridPages.HeaderWithError(entry.Source);
        _controls = shown ? RustGridPages.Controls(entry.Source, entry.InlinePersonal && _library?.Query.PersonalList == "favorites") : [];
        var count = shown ? RustGridPages.Count(entry.Source, results, _collections.Count) : null;
        var caption = entry is { InlinePersonal: true, SavedListFallback: true } ? SavedListCaption : null;
        rust.SetHeader(RustGridPages.HeaderJson(count, caption, _controls,
            _library is { } library && RustGridPages.IsLibraryBrowse(library) ? RustGridPages.LetterOf(library.Query.Filter) : null));
    }

    private int? IndexOf(RustGridControlKind kind)
    {
        for (var i = 0; i < _controls.Count; i++)
            if (_controls[i].Kind == kind) return i;
        return null;
    }

    private async Task UseControlAsync(int index, RustGridControl control)
    {
        if (_library is not { } library || _overlay is not { } overlay || _entry is not { } entry || !entry.IsCurrent(Session.Client))
            return;
        switch (control.Kind)
        {
            case RustGridControlKind.Movies or RustGridControlKind.TvShows:
                // TvPersonalScreens.kt TvFavoritesInline: focus stays on the pill through the reload.
                var mediaType = control.Kind == RustGridControlKind.Movies ? "movie" : "series";
                if (library.Query.MediaType == mediaType) return;
                library.SetFavoriteMediaType(mediaType);
                _control = index;
                await ReloadAsync();
                break;
            case RustGridControlKind.Sort:
                overlay.OpenSort();
                break;
            case RustGridControlKind.Filter:
                await OpenFiltersAsync(library, overlay);
                break;
            case RustGridControlKind.Clear:
                // TvLibraryBrowseControls.kt claims Filter before clearing.
                _control = IndexOf(RustGridControlKind.Filter);
                if (_control is { } filter) _rust?.FocusControl(filter);
                await ChangeFilterAsync(library.Query.Filter.ApplyFacets(new()));
                break;
        }
    }

    /// <summary>
    /// The empty page's or the error's Clear filters: facets and letter cleared, sort kept; focus to Sort from the empty
    /// page (TVLibraryGridView.swift:293-299), to Filter from the error (CatalogGridPage).
    /// </summary>
    private async Task ClearFiltersAsync()
    {
        if (_library is not { } library || _entry is not { } entry || !entry.IsCurrent(Session.Client)) return;
        var error = entry.Results.Error is not null;
        _control = IndexOf(error ? RustGridControlKind.Filter : RustGridControlKind.Sort);
        var cleared = library.Query.Filter.ApplyFacets(new());
        if (LibraryBrowsePreferences.Serialize(cleared) == LibraryBrowsePreferences.Serialize(library.Query.Filter)
            && cleared.NamePrefix == library.Query.Filter.NamePrefix)
        {
            // Nothing to clear: the same query again, as tvOS's Clear does.
            await ReloadAsync();
            return;
        }
        await ChangeFilterAsync(cleared);
    }

    /// <summary>
    /// An A–Z pick (PM-Grid-3): the grid reloads at the letter, focus on its first card when the column was opened from
    /// a card, else back on "Jump to letter".
    /// </summary>
    private async Task PickLetterAsync(int entry, bool fromCard)
    {
        if (_library is not { } library || entry < 0 || entry >= RustGridPages.Letters.Count) return;
        _control = fromCard ? null : IndexOf(RustGridControlKind.Jump);
        var filter = library.Query.Filter.SelectPrefix(RustGridPages.Letters[entry]);
        if (filter.NamePrefix == library.Query.Filter.NamePrefix)
        {
            // The same letter: nothing reloads; focus already went back.
            if (fromCard) _control = null;
            return;
        }
        await ChangeFilterAsync(filter, prefixChanged: true);
    }

    private async Task OpenFiltersAsync(LibraryCatalogSource library, LibraryBrowseOverlay overlay)
    {
        if (_filterOpening || _life is not { } life) return;
        _filterOpening = true;
        try
        {
            var options = await library.FiltersAsync(life.Token);
            if (ReferenceEquals(_overlay, overlay) && _entry?.IsCurrent(Session.Client) == true) overlay.OpenFilter(options);
        }
        catch (OperationCanceledException) when (life.IsCancellationRequested) { }
        catch (Exception ex)
        {
            Log.Error("Library facets", ex);
            // The fixed Decade / Watch Status / Dynamic Range facets remain available offline.
            if (ReferenceEquals(_overlay, overlay) && _entry?.IsCurrent(Session.Client) == true) overlay.OpenFilter(null);
        }
        finally { _filterOpening = false; }
    }

    private async Task ChangeFilterAsync(LibraryBrowseFilter filter, bool prefixChanged = false)
    {
        if (_library is not { } library || _entry is not { } entry || !entry.IsCurrent(Session.Client)) return;
        if (!prefixChanged && library.Query.Filter.NamePrefix == filter.NamePrefix
            && LibraryBrowsePreferences.Serialize(library.Query.Filter) == LibraryBrowsePreferences.Serialize(filter))
        {
            _overlay?.Update();
            return;
        }
        library.SetFilter(filter);
        if (!library.IsPersonal) LibraryBrowseSettings.Save(entry.Client, library.Query);
        _overlay?.Update();
        SendHeader();
        await ReloadAsync();
    }

    private void OnSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnResuming(object? sender, object e) => _rust?.Resume();
}
#endif
