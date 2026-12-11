using Bale.Xbox.Controls;
using System.Collections.ObjectModel;
using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.Foundation;
using Windows.UI.Core;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>Search, reached from the top bar's search icon (guide §6.7). Results update as you type.</summary>
public sealed partial class SearchPage : Page, IRestoresFocus
{
    // TvSearchViewModel.kt searches any non-blank query after a 300ms pause.
    private static readonly TimeSpan TypingPause = TimeSpan.FromMilliseconds(300);

    private ListView People => PeopleSection.List;
    // Keep TvArtworkDimens.GridPosterWidth (138 dp at Android’s insets) as the artwork request width.
    private static readonly ArtworkWidths SearchArtwork = ArtworkWidths.Tv1080 with { Poster = 276 };

    private readonly DispatcherTimer _typing = new() { Interval = TypingPause };
    private readonly SearchResults _state = new();
    private readonly ObservableCollection<CardView> _cards = [];
    private readonly MediaGrid _results;
    private readonly CardMenuHost _cardMenu;
    private readonly Rail _filterRail;
    private readonly Rail _peopleRail;
    private IReadOnlyList<SearchMediaFilter> _filters = (SearchMediaFilter[])[SearchMediaFilter.All, SearchMediaFilter.Movies, SearchMediaFilter.Series];
    private List<SearchFilterView> _filterViews = [];
    private List<SearchPersonView> _peopleViews = [];
    private SearchMediaFilter _filter = SearchMediaFilter.All;
    private bool _ready;
    private bool _focusedOnce;
    private bool _filtersLoaded;
    private bool _loadingFilters;
    private bool _resultBringIntoViewHooked;
    private bool _pagingCheckQueued;
    private CancellationTokenSource? _search;

    private bool ShowAudiobooks => _filters.Contains(SearchMediaFilter.Audiobooks);

    public SearchPage()
    {
        InitializeComponent();
        AccentGradient.Attach(SearchRoot);
        LoadingMoreRing.Margin = new Thickness(0, LayoutV2.Tokens.GapLarge, 0, 0);
        // Directions go through the shared focus router (SearchPage.FocusRouter.cs, FocusMap.Search).
        _results = MediaGrid.Attach(Results, _cards, MediaGridSpec.Search, routed: true);
        ConfigureAlignedSearch();
        _results.Measure(RailSlotLayout.XboxCanvasWidth);
        Results.SizeChanged += (_, e) => _results.Measure(e.NewSize.Width);
        _cardMenu = new CardMenuHost(this, Results, OpenResult);
        _cardMenu.Changed += item => { if (item is CardView view) _state.UpdateCard(view.Card); };
        _results.Paused = () => _cardMenu.IsOpen;
        _results.CardFocused += (index, card) =>
        {
            HookResults();
            _focus.RememberResult(card.Card.ContentId, index);
            QueuePagingCheck();
        };
        _results.ViewChanged += QueuePagingCheck;
        _filterRail = Rail.Attach(Filters);
        _filterRail.Pin = false;
        _filterRail.EntryItem = () => _filterViews.FirstOrDefault(view => view.Selected);
        _filterRail.Entered += ScrollHeaderIntoView;
        _peopleRail = PeopleSection.Attach();
        _peopleRail.Entered += ScrollHeaderIntoView;
        SetFilterViews();
        _ready = true;

        // Focus alone never opens the keyboard (TvSearchScreen.kt's read-only-until-Select field).
        // Keep PreventKeyboardDisplayOnProgrammaticFocus in XAML for both this move and chips → field.
        Loaded += async (_, _) =>
        {
            if (!_focusedOnce)
            {
                _focusedOnce = true;
                QueryBox.Focus(FocusState.Programmatic);
            }

            await LoadFiltersAsync();
        };
        _typing.Tick += async (_, _) =>
        {
            _typing.Stop();
            await SearchAsync(QueryBox.Text.Trim());
        };
        QueryBox.GotFocus += NoteFieldFocus;
        ClearButton.GotFocus += NoteFieldFocus;
        Filters.GotFocus += NoteFiltersFocus;
        Results.Loaded += (_, _) => HookResults();
        Results.ContainerContentChanging += (_, _) => QueuePagingCheck();
        Results.SizeChanged += (_, _) => QueuePagingCheck();
    }

    private async Task LoadFiltersAsync()
    {
        if (_filtersLoaded || _loadingFilters || Session.Client is not { } client)
        {
            return;
        }

        _loadingFilters = true;
        try
        {
            // TvSearchViewModel.kt: the Audiobooks chip, like the top menu's tab, waits for Settings › General › Show Audiobooks.
            var filters = SearchMediaFilter.FromTabs(LibraryTabs.Visible(await client.Browse.LoadLibraryTabsAsync(),
                TopMenuSettings.ShowAudiobooks(client)));
            _filtersLoaded = true;
            if (_filters.SequenceEqual(filters))
            {
                return;
            }

            var focusedChip = FilterButtons().FirstOrDefault(chip => chip.FocusState != FocusState.Unfocused);
            var showAudiobooks = ShowAudiobooks;
            _filters = filters;
            var changedFilter = !_filters.Contains(_filter);
            if (changedFilter)
            {
                _filter = SearchMediaFilter.All;
            }

            SetFilterViews();
            if (focusedChip is not null)
            {
                FocusRetry.Until(Filters, FocusSelectedFilter);
            }

            // TvSearchViewModel.kt re-runs a live query when the available media scope changes.
            if ((changedFilter || showAudiobooks != ShowAudiobooks) && !string.IsNullOrWhiteSpace(QueryBox.Text))
            {
                await SearchAsync(QueryBox.Text.Trim());
            }
            else
            {
                UpdatePresentation();
            }
        }
        catch (Exception ex)
        {
            // TvSearchViewModel.kt keeps its video-only defaults if libraries cannot be fetched.
            Log.Error("Search libraries", ex);
        }
        finally
        {
            _loadingFilters = false;
        }
    }

    private void SetFilterViews()
    {
        _filterViews = _filters.Select(filter => new SearchFilterView(filter) { Selected = filter == _filter }).ToList();
        _filterRail.Remembered = null;
        Filters.ItemsSource = _filterViews;
        QueryBox.PlaceholderText = SearchText.Prompt(_filters);
        EmptyBody.Text = SearchText.Description(_filters);
    }

    private IEnumerable<ToggleButton> FilterButtons() =>
        Filters.ItemsPanelRoot?.Children.OfType<DependencyObject>()
            .Select(container => FocusManager.FindFirstFocusableElement(container)).OfType<ToggleButton>() ?? [];

    private bool FocusSelectedFilter() => _filterRail.Focus();

    private void HookResults()
    {
        if (!_resultBringIntoViewHooked && Results.ItemsPanelRoot is { } panel)
        {
            // Handle below the inner ScrollViewer so it sees the adjusted rectangle.
            panel.BringIntoViewRequested += OnResultBringIntoViewRequested;
            _resultBringIntoViewHooked = true;
        }
    }

    private void ScrollHeaderIntoView()
    {
        HookResults();
        // TvSearchScreen.kt brings header item zero back on entry to people/chips, not on Left/Right.
        _results.Scroller?.ChangeView(null, 0, null);
    }

    private void OnResultBringIntoViewRequested(UIElement sender, BringIntoViewRequestedEventArgs args)
    {
        try
        {
            if (args.TargetElement is ContentControl { Content: CardView })
            {
                // TvSearchScreen-style minimal scrolling, with 44px above and 80px below each result.
                var r = args.TargetRect;
                args.TargetRect = new Rect(r.X, r.Y - 44, r.Width, r.Height + 44 + 80);
            }
        }
        catch (Exception ex)
        {
            Log.Error("Search bring into view", ex);
        }
    }

    private async void OnFilterClick(object sender, RoutedEventArgs e)
    {
        if (sender is not ToggleButton { DataContext: SearchFilterView view })
        {
            return;
        }

        if (_filter != view.Filter)
        {
            _focus.Reset();
            _focus.NoteZone(FocusMap.SearchFilters);
        }

        _filter = view.Filter;
        foreach (var other in _filterViews)
        {
            other.Selected = ReferenceEquals(other, view);
        }

        await SearchAsync(QueryBox.Text.Trim());
    }

    private void OnClearClick(object sender, RoutedEventArgs e)
    {
        // TvSearchScreen.kt onClearQuery: focus goes back to the field first (the button is about to
        // collapse), then the query clears and the keyboard opens, so voice input is one press away.
        QueryBox.Focus(FocusState.Programmatic);
        QueryBox.Text = string.Empty;
        try { InputPane.GetForCurrentView().TryShow(); }
        catch (Exception ex) { Log.Error("Search clear keyboard", ex); }
    }

    private void FocusResultAt(int index, Func<bool>? wanted = null, bool animate = true)
    {
        // Do not let deferred realization steal focus after the viewer moves or changes the query.
        var generation = _state.Generation;
        var origin = FocusManager.GetFocusedElement();
        _results.FocusAt(index, () => generation == _state.Generation && ReferenceEquals(origin, FocusManager.GetFocusedElement())
            && wanted?.Invoke() != false, animate: animate);
    }

    private void OnQueryChanged(object sender, TextChangedEventArgs e)
    {
        ClearButton.Visibility = QueryBox.Text.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        if (!_ready)
        {
            return;
        }

        _typing.Stop();
        _search?.Cancel();
        // A different query: the remembered result and person belong to the old results (RT-4 never follows them).
        _focus.Reset();
        _focus.NoteZone(FocusMap.SearchField);
        _state.ChangeQuery(QueryBox.Text, _filter);
        ClearPeople();
        if (_state.Query.Length == 0)
        {
            SyncCards(reset: true);
        }
        else
        {
            _typing.Start();
        }

        UpdatePresentation();
    }

    private async Task SearchAsync(string query)
    {
        _typing.Stop();
        _search?.Cancel();
        _search?.Dispose();
        _search = null;
        var request = _state.BeginSearch(query, _filter);
        ClearPeople();
        if (request is null || Session.Client is not { } client)
        {
            SyncCards(reset: true);
            UpdatePresentation();
            return;
        }

        var search = _search = new CancellationTokenSource();
        var showAudiobooks = ShowAudiobooks;
        UpdatePresentation();
        // TvSearchViewModel.kt runs people independently: they cannot delay or fail the title grid.
        _ = SearchPeopleAsync(client.Browse, request, showAudiobooks, search.Token);
        try
        {
#if DEBUG_SERVER
            DebugServer.ThrowIfSearchFaulted();
#endif
            var page = await client.Browse.SearchPageAsync(request.Query, SearchArtwork, request.Type,
                showAudiobooks: showAudiobooks, cancellationToken: search.Token);
            if (!search.IsCancellationRequested && _state.ApplyPage(request, page))
            {
                SyncCards(reset: true);
                UpdatePresentation();
                QueuePagingCheck();
            }
        }
        catch (OperationCanceledException) when (search.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            Log.Error("Search", ex);
            if (_state.Fail(request, ex))
            {
                UpdatePresentation();
                // ST-2: a failed search focuses Retry, unless the viewer is typing in the field.
                if (SearchFocus.FocusRetryAfterFailure(_focus.FocusedZone) && RetryButton.Visibility == Visibility.Visible)
                {
                    var generation = _state.Generation;
                    FocusRetry.Until(RetryButton, () => generation != _state.Generation
                        || RetryButton.Visibility != Visibility.Visible || RetryButton.Focus(FocusState.Programmatic));
                }
            }
        }
    }

    private async Task SearchPeopleAsync(BrowseFeed feed, SearchRequest request, bool showAudiobooks, CancellationToken cancellationToken)
    {
        try
        {
            var people = await feed.SearchPeopleAsync(request.Query, request.Type, showAudiobooks, cancellationToken);
            if (!cancellationToken.IsCancellationRequested && _state.ApplyPeople(request.Generation, people))
            {
                _peopleViews = people.Select(person => new SearchPersonView(person)).ToList();
                _peopleRail.Remembered = null;
                People.ItemsSource = _peopleViews;
                PeopleSection.Visibility = people.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
                UpdatePresentation();
            }
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            Log.Error("Search people", ex);
        }
    }

    private void ClearPeople()
    {
        if (FocusManager.GetFocusedElement() is ContentControl { Content: SearchPersonView })
        {
            FocusSelectedFilter();
        }

        _peopleViews = [];
        _peopleRail.Remembered = null;
        People.ItemsSource = null;
        PeopleSection.Visibility = Visibility.Collapsed;
    }

    private void SyncCards(bool reset)
    {
        // Preserve the console-verified chip focus after a filter reload. Capture at mutation time,
        // not before the await: restoring a chip the viewer already left would steal their focus.
        var focused = FocusManager.GetFocusedElement() as Control;
        var headerFocus = focused is ToggleButton or TextBox or ContentControl { Content: SearchPersonView }
            || ReferenceEquals(focused, RetryButton) ? focused : null;
        var resultFocus = reset && focused is ContentControl { Content: CardView };
        if (reset)
        {
            if (resultFocus)
            {
                // TvSearchScreen.kt keeps focus on a stable content target. Removing the focused
                // container otherwise sends UWP to the first control, QueryBox. Park on the selected
                // chip until the new result is realized, or stay there if the results are empty.
                FocusSelectedFilter();
            }

            _cards.Clear();
        }

        foreach (var card in _state.Items.Skip(_cards.Count))
        {
            _cards.Add(_results.Card(card, "Search"));
        }

        HookResults();
        if (resultFocus && _cards.Count > 0)
        {
            FocusResultAt(0);
        }
        else if (headerFocus?.FocusState == FocusState.Unfocused)
        {
            headerFocus.Focus(FocusState.Programmatic);
        }
    }

    private void QueuePagingCheck()
    {
        if (_pagingCheckQueued || !_state.HasMore || _state.IsSearching || _state.IsLoadingMore || _state.Error is not null)
        {
            return;
        }

        _pagingCheckQueued = true;
        _ = Dispatcher.RunAsync(CoreDispatcherPriority.Low, async () =>
        {
            _pagingCheckQueued = false;
            await LoadMoreIfNeededAsync();
        });
    }

    private async Task LoadMoreIfNeededAsync()
    {
        HookResults();
        if (_results.Scroller is null || Session.Client is not { } client || _search is not { } search)
        {
            return;
        }

        if (!SearchResults.IsNearEnd(_results.LastVisibleIndex(), _cards.Count) || _state.BeginMore() is not { } request)
        {
            return;
        }

        UpdatePresentation();
        try
        {
#if DEBUG_SERVER
            DebugServer.ThrowIfSearchFaulted();
#endif
            var page = await client.Browse.SearchPageAsync(request.Query, SearchArtwork, request.Type,
                request.Continuation, ShowAudiobooks, cancellationToken: search.Token);
            if (!search.IsCancellationRequested && _state.ApplyPage(request, page))
            {
                // Never replace ItemsSource, clear the collection, or focus a card while appending.
                SyncCards(reset: false);
                UpdatePresentation();
                QueuePagingCheck();
            }
        }
        catch (OperationCanceledException) when (search.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            Log.Error("Search page", ex);
            if (_state.Fail(request, ex))
            {
                UpdatePresentation();
            }
        }
    }

    private void UpdatePresentation()
    {
        Status.Text = _state.Status ?? string.Empty;
        LoadingSkeleton.Show(LoadingTiles, _state.IsSearching && _cards.Count == 0, tiles =>
        {
            var t = LayoutV2.Tokens;
            LoadingSkeleton.Rows(tiles, LayoutV2.Poster, t.GridFirstArtTop, t.GridRowPitch, t.PosterRadius);
        });
        LoadingMoreRing.IsActive = _state.IsLoadingMore;
        LoadingMoreRing.Visibility = _state.IsLoadingMore ? Visibility.Visible : Visibility.Collapsed;
        var feedback = _state.Feedback(_filters);
        var showRetry = feedback?.ActionLabel is not null;
        if (!showRetry && RetryButton.FocusState != FocusState.Unfocused)
        {
            // TvSearchScreen.kt removes the action while loading; retain a stable content target.
            FocusSelectedFilter();
        }

        RetryButton.Visibility = showRetry ? Visibility.Visible : Visibility.Collapsed;
        EmptyState.Visibility = feedback is null ? Visibility.Collapsed : Visibility.Visible;
        if (feedback is not null)
        {
            EmptyTitle.Text = feedback.Title;
            EmptyBody.Text = feedback.Body;
            RetryButton.Content = feedback.ActionLabel ?? string.Empty;
        }
        // TvSearchScreen.kt never moves focus on a debounced response: typing stays in the field. A failed
        // search outside the field focuses Retry (SearchAsync, ST-2). The router's map orders the rest.
    }

    private void OnFeedbackFocus(object sender, RoutedEventArgs e)
    {
        // TvSearchScreen.kt brings header item zero back when the feedback action gets focus.
        NoteRetryFocus();
        ScrollHeaderIntoView();
    }

    private async void OnRetryClick(object sender, RoutedEventArgs e)
    {
        // TvSearchViewModel.kt submitSearch resets the current query/filter (including people),
        // never the failed cursor. The action disappears; keep focus on the selected chip.
        FocusSelectedFilter();
        await SearchAsync(QueryBox.Text.Trim());
    }

    private void OnPersonFocus(object sender, RoutedEventArgs e)
    {
        if (e.OriginalSource is ContentControl { Content: SearchPersonView person } item)
        {
            _focus.RememberPerson(person.Person.Id, _peopleViews.IndexOf(person));
            CardFocus.Apply(item, focused: true);
            if (item.ContentTemplateRoot is FrameworkElement root && root.FindName("PersonName") is TextBlock name)
            {
                name.Opacity = 1;
            }
        }
    }

    private void OnPersonBlur(object sender, RoutedEventArgs e)
    {
        if (e.OriginalSource is ContentControl { Content: SearchPersonView } item)
        {
            CardFocus.Apply(item, focused: false);
            if (item.ContentTemplateRoot is FrameworkElement root && root.FindName("PersonName") is TextBlock name)
            {
                name.Opacity = 0.88;
            }
        }
    }

    private void OnPersonClick(object sender, ItemClickEventArgs e)
    {
        if (e.ClickedItem is SearchPersonView person)
        {
            _peopleRail.Remembered = person;
            _focus.RememberPerson(person.Person.Id, _peopleViews.IndexOf(person));
            _focus.NoteOpened(FocusMap.SearchPeople);
            ShellPage.Current?.Frame.Navigate(typeof(PersonPage), new PersonPageEntry(person.Person.Id));
        }
    }

    /// <summary>
    /// RT-3/RT-5/RT-7: Back from Detail lands on the result that opened it, found by content id (else its neighbour
    /// at the old index); Back from a person page lands on that person. The card is placed without scroll animation.
    /// </summary>
    public void RestoreFocus()
    {
        if (_focus.ReturnsToPerson)
        {
            if (_focus.ResolvePerson(_peopleViews.Select(view => view.Person.Id).ToArray()) is { } personIndex)
            {
                var person = _peopleViews[personIndex];
                People.ScrollIntoView(person);
                FocusRetry.Until(People, () => !_peopleViews.Contains(person) || _peopleRail.FocusItem(person));
            }
            return;
        }

        if (_focus.ReturnsToResult && _focus.ResolveResult(ResultIds()) is { } index)
        {
            // Not FocusResultAt: during the page return focus still moves between the outgoing and incoming page,
            // so "focus unchanged since the request" would drop the restore (seen on 0.2.958.1: a person took it).
            var generation = _state.Generation;
            _results.FocusAt(index, () => generation == _state.Generation, animate: false);
        }
    }

    private void OnResultClick(object sender, ItemClickEventArgs e) => OpenResult(e.ClickedItem);

    private void OpenResult(object item)
    {
        if (item is CardView { Card: var card } view)
        {
            if (_cards.IndexOf(view) is var index and >= 0) _focus.RememberResult(card.ContentId, index);
            _focus.NoteOpened(FocusMap.SearchResults);
            ShellPage.Current?.OpenDetail(card.Type == "episode" && card.SeriesId is { } series ? series : card.ContentId, card.Type);
        }
    }
}
