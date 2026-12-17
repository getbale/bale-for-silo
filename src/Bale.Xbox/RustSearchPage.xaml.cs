using System.Text.Json;
using Bale.Core.Browse;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.System;
using Windows.UI.Composition;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// Search drawn by native/bale-ui (ui-pages.md B.2 item 5), for the debug switch `rust-search` (docs/debug-tools.md);
/// SearchPage otherwise. The same query, filters, people and results as SearchPage (SearchResults, SearchFocus): this
/// page searches and pages and fetches artwork, Rust draws the filters, the count, the People rail and the results and
/// moves focus among them. Rust also draws and edits the text field (RustTextFields; QueryBox stays as its invisible
/// twin and keeps the query); the Clear button stays XAML, beside it.
/// </summary>
public sealed partial class RustSearchPage : Page, IBackHandler, IRestoresFocus, IRustSurface
{
    /// <summary>A system Back this soon after the page used a Back key is the same press.</summary>
    private const long SamePressMs = 500;

    // TvSearchViewModel.kt searches any non-blank query after a 300ms pause.
    private static readonly TimeSpan TypingPause = TimeSpan.FromMilliseconds(300);
    private static readonly ArtworkWidths SearchArtwork = ArtworkWidths.Tv1080 with { Poster = 276 };

    private readonly DispatcherTimer _typing = new() { Interval = TypingPause };
    private readonly SearchResults _state = new();
    private readonly SearchFocus _focus = new();
    // Picture keys (content ids, and the people's photo URLs) to their artwork.
    private readonly Dictionary<string, Uri> _pictures = new(StringComparer.Ordinal);
    private IReadOnlyList<SearchMediaFilter> _filters = (SearchMediaFilter[])[SearchMediaFilter.All, SearchMediaFilter.Movies, SearchMediaFilter.Series];
    private SearchMediaFilter _filter = SearchMediaFilter.All;
    private IReadOnlyList<SearchPerson> _people = [];
    private ContainerVisual? _container;
    private readonly RustTextFields _fields;

    private RustPageLayer? _layer;

    RustPageLayer? IRustSurface.RustLayer => _layer;
    private RustUi? _rust;
    private CancellationTokenSource? _life;
    private CancellationTokenSource? _search;
    private int _sent;
    private long _usedBackAt = -SamePressMs;
    private bool _ready;
    private bool _focusedOnce;
    private bool _filtersLoaded;
    // RT-3/RT-5: a return from Detail or a person's page waits for Rust to be open again.
    private bool _restorePending;

    private bool ShowAudiobooks => _filters.Contains(SearchMediaFilter.Audiobooks);

    public RustSearchPage()
    {
        InitializeComponent();
        _failure = new RustPageFailure(Root, () => OnLoaded(this, new RoutedEventArgs()));
        _fields = new RustTextFields(Host);
        AccentGradient.Attach(Root);
        ConfigureField();
        Loaded += OnLoaded;
        Unloaded += (_, _) => Close();
        Host.SizeChanged += (_, e) =>
        {
            _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
            _fields.Sync();
        };
        Host.KeyDown += OnHostKey;
        Host.KeyUp += OnHostKeyUp;
        // Rust draws the grid's focus only while Host has focus and the field doesn't.
        Host.GotFocus += (_, _) => _rust?.SetFocused(_fields.Active is null);
        Host.LostFocus += (_, _) =>
        {
            _rust?.SetFocused(false);
            // Focus left the page's Rust part (the top bar, Clear): the field no longer types, and its keyboard closes.
            if (Host.FocusState == FocusState.Unfocused) _fields.Focus(null);
        };
        // TvSearchScreen.kt: a search field; Left and Right move the caret, Right at the end reaches Clear.
        _fields.Add(new RustTextFields.Field
        {
            Id = "query",
            Twin = QueryBox,
            Look = RustTextFields.FieldLook.Search,
            Icon = "search",
            Scope = "search",
            Caret = "always",
            PageKeys = false,
        });
        _fields.Activating += field =>
        {
            _focus.NoteZone(FocusMap.SearchField);
            _rust?.SetFocused(false);
            _fields.Focus(field);
        };
        QueryBox.SizeChanged += (_, _) => _fields.Sync();
        _cardMenu = new RustCardMenuHost(this, Root, Host, () => _rust, FocusedCardTarget);
        QueryBox.GotFocus += (_, _) => _focus.NoteZone(FocusMap.SearchField);
        ClearButton.GotFocus += (_, _) => _focus.NoteZone(FocusMap.SearchField);
        _typing.Tick += async (_, _) =>
        {
            _typing.Stop();
            await SearchAsync(QueryBox.Text.Trim());
        };
        QueryBox.PlaceholderText = SearchText.Prompt(_filters);
        _ready = true;
    }

    /// <summary>SearchPage.ConfigureAlignedSearch's field: half the content width, a button high, on the search line.</summary>
    private void ConfigureField()
    {
        var tokens = LayoutV2.Tokens;
        UseLayoutRounding = false;
        FieldGroup.Margin = new Thickness(tokens.ContentLeft, tokens.SearchHeaderTop, 0, 0);
        FieldGroup.Height = tokens.ButtonHeight;
        QueryBox.Width = tokens.SearchFieldWidth;
        QueryBox.Height = tokens.ButtonHeight;
        QueryBox.MinHeight = 0;
        QueryBox.FontSize = tokens.Body.Size;
        QueryBox.FontFamily = LayoutV2.Inter;
        QueryBox.CornerRadius = new CornerRadius(tokens.ButtonRadius);
        QueryBox.Padding = new Thickness(0, 0, tokens.GapMedium, 0);
        ClearButton.Width = ClearButton.Height = tokens.PillHeight;
        ClearButton.CornerRadius = new CornerRadius(tokens.TabRadius);
        ClearButton.VerticalAlignment = VerticalAlignment.Center;
        ClearButton.Margin = new Thickness(tokens.GapSmall, 0, 0, 0);
    }

    /// <summary>The field's width as Rust leaves it: the text box and, while it shows, Clear.</summary>
    private static double FieldWidth(bool clear)
    {
        var tokens = LayoutV2.Tokens;
        return tokens.SearchFieldWidth + (clear ? tokens.GapSmall + tokens.PillHeight : 0);
    }

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    internal bool HasFocusInField => FocusManager.GetFocusedElement() is DependencyObject focused
        && (ReferenceEquals(focused, QueryBox) || ReferenceEquals(focused, ClearButton)
            || (ReferenceEquals(focused, Host) && _fields.Active is not null));

    /// <summary>The field, as Down from the top bar and Back from below it reach it (PM-Search-1, BK-4).</summary>
    internal void FocusField()
    {
        // Nothing below the field looks focused while it has focus, and the page is back at its top (the People rail
        // shows again): Rust's focus waits on the selected filter, which Down from the field enters.
        _rust?.FocusControl(Math.Max(0, IndexOf(_filters, _filter)));
        _rust?.SetFocused(false);
        // While Rust draws the field, focus on QueryBox goes to Host and makes the Rust field the active one.
        QueryBox.Focus(FocusState.Programmatic);
    }

    /// <summary>Focus into Rust's part of the page (filters, people, results): the field stops typing.</summary>
    private void FocusGrid()
    {
        _fields.Focus(null);
        _rust?.SetFocused(true);
        Host.Focus(FocusState.Programmatic);
    }

    private readonly RustPageFailure _failure;

    /// <summary>RT-3/RT-5/RT-7: back from Detail on the result that opened it, back from a person's page on that person.</summary>
    public void RestoreFocus()
    {
        if (_failure.Focus()) return;
        _restorePending = true;
        if (_rust is not null) ApplyRestore();
    }

    private void ApplyRestore()
    {
        if (!_restorePending || _rust is not { } rust) return;
        _restorePending = false;
        if (_focus.ReturnsToPerson)
        {
            if (_focus.ResolvePerson(_people.Select(person => person.Id).ToArray()) is { } person)
            {
                rust.FocusPerson(person);
                FocusGrid();
            }
            else FocusField();
            return;
        }
        if (_focus.ReturnsToResult && _focus.ResolveResult(_state.Items.Select(card => card.ContentId).ToArray()) is { } index)
        {
            rust.FocusItem(index);
            FocusGrid();
            return;
        }
        FocusField();
    }

    public bool OnBack()
    {
        if (Environment.TickCount64 - _usedBackAt < SamePressMs) return true;
        // BK-4: Back from below the field goes to the field; from the field the shell takes Search back to Home.
        if (Host.FocusState != FocusState.Unfocused && _fields.Active is null)
        {
            FocusField();
            return true;
        }
        return false;
    }

    /// <summary>
    /// The field's directions (the shell's router asks; Host's own keys go to Rust): Up to the top bar, Down into
    /// Rust's filters (the selected one), Right from the end of the text to Clear and Left back. The caret keeps the
    /// rest of Left and Right.
    /// </summary>
    internal FocusRoute? RouteFocus(DependencyObject? source, XamlFocusRouter.Input input)
    {
        var inBox = XamlFocusRouter.Within(source, QueryBox);
        var onClear = XamlFocusRouter.Within(source, ClearButton);
        if (!inBox && !onClear) return null;
        switch (input.Key)
        {
            case FocusInput.Up:
                ShellPage.Current?.FocusSelectedTab();
                return new FocusRoute(FocusRouteKind.Stop);
            case FocusInput.Down:
                EnterFilters();
                return new FocusRoute(FocusRouteKind.Stop);
            case FocusInput.Right when inBox:
                if (ClearButton.Visibility != Visibility.Visible || QueryBox.SelectionLength != 0
                    || QueryBox.SelectionStart < QueryBox.Text.Length) return null;
                ClearButton.Focus(FocusState.Keyboard);
                return new FocusRoute(FocusRouteKind.Stop);
            case FocusInput.Left when onClear:
                QueryBox.Focus(FocusState.Programmatic);
                return new FocusRoute(FocusRouteKind.Stop);
            case FocusInput.Right or FocusInput.Left when onClear:
                return new FocusRoute(FocusRouteKind.Stop);
            default:
                return null;
        }
    }

    /// <summary>Down from the field: the selected filter [selected], as SearchPage's map.</summary>
    private void EnterFilters()
    {
        if (_rust is not { } rust) return;
        rust.FocusControl(Math.Max(0, IndexOf(_filters, _filter)));
        FocusGrid();
    }

    private static int IndexOf(IReadOnlyList<SearchMediaFilter> filters, SearchMediaFilter filter)
    {
        for (var i = 0; i < filters.Count; i++)
            if (filters[i] == filter) return i;
        return -1;
    }

    private async void OnLoaded(object sender, RoutedEventArgs e)
    {
        if (_rust is { IsOpen: false }) Close();
        if (_rust is not null) return;
        var compositor = Window.Current.Compositor;
        _container = compositor.CreateContainerVisual();
        var container = _container;
        _rust = RustPageFailure.Open(() => RustUi.OpenGrid(compositor, container, (float)Host.ActualWidth,
            (float)Host.ActualHeight, PixelScale, "Search", OnGridEvent));
        if (_rust is null)
        {
            _container?.Dispose();
            _container = null;
            // The field stays hidden with the page: ST-6 shows the error state alone.
            FieldGroup.Visibility = Visibility.Collapsed;
            _failure.Show();
            return;
        }
        FieldGroup.Visibility = Visibility.Visible;
        _failure.Hide();
        _layer = RustPageLayer.Attach(Host, _container);
        // Rust draws the field from here on; QueryBox stays laid out, invisible, and keeps the query.
        QueryBox.Opacity = 0;
        _fields.Attach(_rust!);
        // Rust draws focus only while Host has it (the field usually has it here).
        _rust?.SetFocused(Host.FocusState != FocusState.Unfocused);
        Host.Title = "Search";
        Application.Current.Suspending += OnSuspending;
        Application.Current.Resuming += OnResuming;
        _life = new CancellationTokenSource();
        var life = _life.Token;
        _sent = 0;
        Show(reset: true);
        SendPeople();
        if (!_focusedOnce)
        {
            // Focus alone never opens the keyboard (TvSearchScreen.kt's read-only-until-Select field).
            _focusedOnce = true;
            FocusField();
        }
        else ApplyRestore();
        await LoadFiltersAsync(life);
    }

    private void Close()
    {
        Application.Current.Suspending -= OnSuspending;
        Application.Current.Resuming -= OnResuming;
        _typing.Stop();
        _life?.Cancel();
        CancelSearch();
        _state.CancelPending();
        _pictures.Clear();
        _life?.Dispose();
        _life = null;
        _fields.Detach();
        _layer?.Detach();
        _layer = null;
        _rust?.Dispose();
        _rust = null;
        _container?.Dispose();
        _container = null;
        Host.Clear();
        _sent = 0;
    }

    /// <summary>SearchPage.LoadFiltersAsync: the library-derived filters, Audiobooks only when Settings shows them.</summary>
    private async Task LoadFiltersAsync(CancellationToken life)
    {
        if (life.IsCancellationRequested || _filtersLoaded || Session.Client is not { } client) return;
        try
        {
            var tabs = await client.Browse.LoadLibraryTabsAsync(life);
            if (life.IsCancellationRequested) return;
            var filters = SearchMediaFilter.FromTabs(LibraryTabs.Visible(tabs, TopMenuSettings.ShowAudiobooks(client)));
            _filtersLoaded = true;
            if (_filters.SequenceEqual(filters)) return;
            var showAudiobooks = ShowAudiobooks;
            _filters = filters;
            var changedFilter = !_filters.Contains(_filter);
            if (changedFilter) _filter = SearchMediaFilter.All;
            QueryBox.PlaceholderText = SearchText.Prompt(_filters);
            _fields.Sync();
            // TvSearchViewModel.kt re-runs a live query when the available media scope changes.
            if ((changedFilter || showAudiobooks != ShowAudiobooks) && !string.IsNullOrWhiteSpace(QueryBox.Text))
                await SearchAsync(QueryBox.Text.Trim());
            else Show(reset: false);
        }
        catch (Exception ex)
        {
            if (!life.IsCancellationRequested) Log.Error("Rust search libraries", ex);
        }
    }

    private void OnQueryChanged(object sender, TextChangedEventArgs e)
    {
        ClearButton.Visibility = QueryBox.Text.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        if (!_ready) return;
        _typing.Stop();
        _search?.Cancel();
        // A different query: the remembered result and person belong to the old results (RT-4 never follows them).
        _focus.Reset();
        _focus.NoteZone(FocusMap.SearchField);
        _state.ChangeQuery(QueryBox.Text, _filter);
        SetPeople([]);
        if (_life is not null && _state.Query.Length > 0) _typing.Start();
        Show(reset: true);
    }

    private void OnClearClick(object sender, RoutedEventArgs e)
    {
        // TvSearchScreen.kt onClearQuery: focus back to the field, the query cleared, the keyboard open.
        QueryBox.Focus(FocusState.Programmatic);
        QueryBox.Text = string.Empty;
        try
        {
            if (_fields.Active is not null) _fields.ShowKeyboard();
            else InputPane.GetForCurrentView().TryShow();
        }
        catch (Exception ex) { Log.Error("Rust search clear keyboard", ex); }
    }

    private void CancelSearch()
    {
        _search?.Cancel();
        _search?.Dispose();
        _search = null;
    }

    private async Task SearchAsync(string query)
    {
        if (_life is null) return;
        var life = _life.Token;
        _typing.Stop();
        CancelSearch();
        var request = _state.BeginSearch(query, _filter);
        SetPeople([]);
        if (request is null || Session.Client is not { } client)
        {
            Show(reset: true);
            return;
        }
        _search = new CancellationTokenSource();
        var cancellation = _search.Token;
        var showAudiobooks = ShowAudiobooks;
        Show(reset: true);
        // TvSearchViewModel.kt runs people independently: they cannot delay or fail the title grid.
        _ = SearchPeopleAsync(client.Browse, request, showAudiobooks, cancellation);
        try
        {
#if DEBUG_SERVER
            DebugServer.ThrowIfSearchFaulted();
#endif
            var page = await client.Browse.SearchPageAsync(request.Query, SearchArtwork, request.Type,
                showAudiobooks: showAudiobooks, cancellationToken: cancellation);
            if (life.IsCancellationRequested || cancellation.IsCancellationRequested) return;
            if (_state.ApplyPage(request, page)) Show(reset: true);
        }
        catch (OperationCanceledException) when (cancellation.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            if (life.IsCancellationRequested || cancellation.IsCancellationRequested) return;
            Log.Error("Rust search", ex);
            if (_state.Fail(request, ex))
            {
                Show(reset: true);
                // ST-2: a failed search focuses Retry, unless the viewer is typing in the field.
                if (SearchFocus.FocusRetryAfterFailure(_focus.FocusedZone) && _rust is { } rust
                    && _state.Feedback(_filters)?.ActionLabel is not null)
                {
                    rust.FocusItem(-1);
                    FocusGrid();
                }
            }
        }
    }

    private async Task SearchPeopleAsync(BrowseFeed feed, SearchRequest request, bool showAudiobooks, CancellationToken cancellation)
    {
        try
        {
            var people = await feed.SearchPeopleAsync(request.Query, request.Type, showAudiobooks, cancellation);
            if (!cancellation.IsCancellationRequested && _state.ApplyPeople(request.Generation, people))
            {
                SetPeople(people);
                Show(reset: false);
            }
        }
        catch (OperationCanceledException) when (cancellation.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            if (!cancellation.IsCancellationRequested) Log.Error("Rust search people", ex);
        }
    }

    private void SetPeople(IReadOnlyList<SearchPerson> people)
    {
        _people = people;
        SendPeople();
    }

    private void IndexPeople()
    {
        foreach (var person in _people)
            if (person.PhotoUrl is { } photo) _pictures[photo.ToString()] = photo;
    }

    private void SendPeople()
    {
        IndexPeople();
        _rust?.SetPeople(RustSearchItems.PeopleJson(_people));
    }

    private async Task LoadMoreAsync(bool retry)
    {
        if (_life is null || Session.Client is not { } client || _state.BeginMore(retry) is not { } request) return;
        // Restore keeps completed results and their continuation, but Close disposed the old search.
        var life = _life.Token;
        var cancellation = (_search ??= new CancellationTokenSource()).Token;
        Show(reset: false);
        try
        {
#if DEBUG_SERVER
            DebugServer.ThrowIfSearchFaulted();
#endif
            var page = await client.Browse.SearchPageAsync(request.Query, SearchArtwork, request.Type,
                request.Continuation, ShowAudiobooks, cancellationToken: cancellation);
            if (life.IsCancellationRequested || cancellation.IsCancellationRequested) return;
            if (_state.ApplyPage(request, page)) Show(reset: false);
        }
        catch (OperationCanceledException) when (cancellation.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            if (life.IsCancellationRequested || cancellation.IsCancellationRequested) return;
            Log.Error("Rust search page", ex);
            if (_state.Fail(request, ex)) Show(reset: false);
        }
    }

    /// <summary>
    /// SearchPage.UpdatePresentation for Rust: the header (filters, count), then the results (all again when
    /// <paramref name="reset"/>, else the new ones) and the page's state: the skeleton while the first page comes, the
    /// feedback message (Retry for an error), the next page's state.
    /// </summary>
    private void Show(bool reset)
    {
        if (_rust is not { } rust) return;
        rust.SetHeader(RustSearchItems.HeaderJson(_filters, _filter, _state.Status, FieldWidth(QueryBox.Text.Length > 0)));
        var items = _state.Items;
        if (reset || _sent > items.Count)
        {
            // People can arrive before the first title page. Keep their keys when replacing the cards.
            _pictures.Clear();
            IndexPeople();
            _sent = 0;
        }
        if (_sent == 0 || items.Count > _sent)
        {
            var fresh = items.Skip(_sent).ToList();
            foreach (var card in fresh)
                if (card.ImageUrl is { } uri) _pictures[card.ContentId] = uri;
            var prefs = MenuCardOverlays.Current;
            var metrics = prefs is null ? (CardOverlayMetrics?)null : CardOverlayMetrics.Measure(prefs.Preset, prefs.Style,
                LayoutV2.Tokens.Poster.Width, false, LayoutV2.Tokens.Poster.Width, XamlRoot?.RasterizationScale ?? RailSlotLayout.PixelScaleAt1080p);
            var rustItems = fresh.Select(card => RustGridItems.From(card, Badges(card, prefs, metrics))).ToList();
            rust.SetItems(RustGridItems.Json(rustItems, metrics, prefs?.Preset ?? CardOverlayPreset.Classic, null), _sent > 0);
            Host.SetItems(rustItems.Select(item => item.Name), _sent > 0);
            _sent = items.Count;
        }
        if (_state.Feedback(_filters) is { } feedback)
        {
            rust.SetAction(null);
            // B.2 item 4: an error is its heading alone, with Retry.
            if (feedback.ActionLabel is not null) rust.SetState(RustUi.GridState.Error, feedback.Title);
            else rust.SetState(RustUi.GridState.Empty, feedback.Title, feedback.Body);
        }
        else if (_state.IsSearching && items.Count == 0) rust.SetState(RustUi.GridState.Loading);
        else rust.SetState(RustUi.GridState.Content);
        rust.SetMore(_state.IsLoadingMore ? RustUi.GridMore.Loading
            : items.Count > 0 && _state.Error is not null ? RustUi.GridMore.Failed : RustUi.GridMore.Idle);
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

    private void OnGridEvent(RustUi.GridEventKind kind, int first, int second, string text)
    {
        if (_rust is not { } rust || _life is not { } life) return;
        var items = _state.Items;
        switch (kind)
        {
            case RustUi.GridEventKind.Activate:
                if (first < 0 || first >= items.Count || items[first].ContentId != text) return;
                _focus.RememberResult(text, first);
                _focus.NoteOpened(FocusMap.SearchResults);
                var card = items[first];
                ShellPage.Current?.OpenDetail(card.Type == "episode" && card.SeriesId is { } series ? series : card.ContentId, card.Type);
                break;
            case RustUi.GridEventKind.Control:
                if (first >= 0 && first < _filters.Count) _ = ApplyFilterAsync(_filters[first]);
                break;
            case RustUi.GridEventKind.ControlFocus:
                // FocusField parks Rust's focus on the selected filter: that is not a move while the field types.
                if (_fields.Active is not null) break;
                _focus.NoteZone(FocusMap.SearchFilters);
                Host.FocusChanged(-1, text);
                break;
            case RustUi.GridEventKind.Person:
                if (first < 0 || first >= _people.Count) return;
                _focus.RememberPerson(_people[first].Id, first);
                _focus.NoteOpened(FocusMap.SearchPeople);
                var entry = new PersonPageEntry(_people[first].Id);
                ShellPage.Current?.Frame.Navigate(RustPersonSwitch.Enabled ? typeof(RustPersonPage) : typeof(PersonPage), entry);
                break;
            case RustUi.GridEventKind.PersonFocus:
                if (first >= 0 && first < _people.Count) _focus.RememberPerson(_people[first].Id, first);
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
                if (first >= 0 && first < items.Count) _focus.RememberResult(items[first].ContentId, first);
                else _focus.NoteZone(FocusMap.SearchRetry);
                Host.FocusChanged(first, text);
                // SearchPage's rule (TvCatalogGrid.kt): the next page within six cards of the last one on screen, and only
                // while the viewer is in the results. Rust's own NearEnd (four rows) would load it at once, while focus
                // is still in the field.
                if (first >= 0 && Host.FocusState != FocusState.Unfocused && SearchResults.IsNearEnd(second, items.Count))
                    _ = LoadMoreAsync(retry: false);
                break;
            case RustUi.GridEventKind.Retry:
                // TvSearchViewModel.kt submitSearch: the action goes; focus stays on the selected filter.
                rust.FocusControl(Math.Max(0, IndexOf(_filters, _filter)));
                _ = SearchAsync(QueryBox.Text.Trim());
                break;
            case RustUi.GridEventKind.RetryMore:
                _ = LoadMoreAsync(retry: true);
                break;
        }
    }

    /// <summary>SearchPage.OnFilterClick: a new filter starts the search again; focus stays on its pill.</summary>
    private async Task ApplyFilterAsync(SearchMediaFilter filter)
    {
        if (filter != _filter)
        {
            _focus.Reset();
            _focus.NoteZone(FocusMap.SearchFilters);
        }
        _filter = filter;
        await SearchAsync(QueryBox.Text.Trim());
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
            Log.Error("Rust search artwork", ex);
            path = null;
        }
        if (!cancellation.IsCancellationRequested && ReferenceEquals(rust, _rust)) rust.Picture(key, path);
    }

    private void OnHostKey(object sender, KeyRoutedEventArgs e)
    {
        if (_fields.Active is not null)
        {
            FieldKey(e);
            return;
        }
        if (_cardMenu.KeyDown(e)) return;
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case RustUi.KeyReply.Handled:
                e.Handled = true;
                if (e.OriginalKey is VirtualKey.Escape or VirtualKey.GamepadB) _usedBackAt = Environment.TickCount64;
                break;
            case RustUi.KeyReply.LeaveUp:
                // Up from the filters: the field (PM-Search-1), without the keyboard.
                FocusField();
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveBack:
                // BK-4: Back from below the field goes to the field; the next Back leaves Search.
                FocusField();
                _usedBackAt = Environment.TickCount64;
                e.Handled = true;
                break;
        }
    }

    /// <summary>
    /// A key while the Rust field types: the field's first (the caret, Backspace, Select opening the keyboard, Back
    /// closing it), then the field's directions as the XAML field had them (RouteFocus): Up to the top bar, Down into
    /// the filters, Right at the end of the text to Clear. Back the field leaves is the shell's (BK-4).
    /// </summary>
    private void FieldKey(KeyRoutedEventArgs e)
    {
        if (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown) == RustUi.KeyReply.Handled)
        {
            e.Handled = true;
            if (e.OriginalKey is VirtualKey.Escape or VirtualKey.GamepadB) _usedBackAt = Environment.TickCount64;
            return;
        }
        int vertical = SettingsInput.VerticalStep(e.OriginalKey), horizontal = SettingsInput.HorizontalStep(e.OriginalKey);
        if (vertical < 0)
        {
            ShellPage.Current?.FocusSelectedTab();
            e.Handled = true;
        }
        else if (vertical > 0)
        {
            EnterFilters();
            e.Handled = true;
        }
        else if (horizontal > 0)
        {
            if (ClearButton.Visibility == Visibility.Visible) ClearButton.Focus(FocusState.Keyboard);
            e.Handled = true;
        }
        else if (horizontal < 0) e.Handled = true;
    }

    private void OnHostKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (_cardMenu.KeyUp(e)) return;
        if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
    }

    private readonly RustCardMenuHost _cardMenu;
    private int _focusedCard = -1;

    private RustCardTarget? FocusedCardTarget()
    {
        var items = _state.Items;
        if (_focusedCard < 0 || _focusedCard >= items.Count) return null;
        var index = _focusedCard;
        var before = items[index];
        if (before.IsCollection) return null;
        return new RustCardTarget(
            before.ContentId,
            before.Flags,
            CardMenu.ForCard(before, false, string.Empty, landing: false),
            (updated, action) => _state.Replace(index, (action == CardAction.Watched ? before.WithPlayed(updated.Played) : before) with { Flags = updated }),
            () => _state.Replace(index, before),
            _rust?.FocusedArt());
    }

    private void OnSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnResuming(object? sender, object e) => _rust?.Resume();
}
