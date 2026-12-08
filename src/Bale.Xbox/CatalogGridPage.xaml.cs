using Bale.Xbox.Controls;
using System.Collections.ObjectModel;
using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Microsoft.Kiota.Abstractions;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>TvSectionBrowseScreen.kt: a reusable paged catalog surface, initially backed by Home/library sections.</summary>
public sealed partial class CatalogGridPage : Page, IRestoresFocus
{
#if DEBUG_SERVER
    internal string DebugRoute => _entry?.Source switch
    {
        LibraryCatalogSource source => $"library={source.Query.LibraryId ?? "all"} section={source.Title}"
            + $" sort={source.Query.Filter.Sort.Label}/{source.Query.Filter.Sort.DirectionLabel(source.Query.Filter.Descending)}"
            + $" filters={source.Query.Filter.Facets.ActiveCount} match={(source.Query.Filter.Facets.MatchAll ? "all" : "any")}"
            + $" prefix={source.Query.Filter.NamePrefix ?? "All"}"
            + (source.Query.CollectionId is { } collection ? $" collection={collection}" : string.Empty)
            + (source.Query.PersonalList is { } personal ? $" list={personal}" : string.Empty),
        SectionBrowseSource source => $"library={source.LibraryId ?? "all"} section={source.SectionId} ({source.Title})",
        { } source => $"section={source.Title}",
        _ => string.Empty,
    };
#endif

    private static readonly ArtworkWidths GridArtwork = ArtworkWidths.Tv1080 with { Poster = 276 };
    private readonly ObservableCollection<CardView> _cards = [];
    private readonly MediaGrid _grid;
    private readonly CardMenuHost _cardMenu;
    private readonly CancellationTokenSource _lifetime = new();
    private CatalogGridEntry _entry = null!;
    private bool _active;
    private bool _pagingCheckQueued;
    private int _lastFocusedIndex;
    private RailSlotLayout? _skeletonSlot;

    public CatalogGridPage()
    {
        InitializeComponent();
        MoreLoading.Margin = new Thickness(0, LayoutV2.Tokens.GapLarge, 0, 0);
        _grid = MediaGrid.Attach(Cards, _cards, MediaGridSpec.Posters, routed: true);
        if (LayoutV2.Enabled) ConfigureAlignedGrid();
        _cardMenu = new CardMenuHost(this, Cards, OpenCard, restoreGridCard: RestoreCardMenuFocus);
        _cardMenu.Changed += item => { if (item is CardView view) _entry.Results.UpdateCard(view.Card); };
        _grid.CardFocused += (index, _) => _lastFocusedIndex = index;
        _grid.ViewChanged += QueuePagingCheck;
        _grid.ViewChanged += QueueSectionArtwork;
        Cards.LayoutUpdated += (_, _) => QueueSectionArtwork();
        Cards.Loaded += (_, _) => { if (_entry is not null) SyncCards(); };
        Cards.ContainerContentChanging += (_, _) => QueuePagingCheck();
        Cards.SizeChanged += (sender, e) => { OnRootSizeChanged(sender, e); QueuePagingCheck(); };
        Loaded += OnLoaded;
        Unloaded += OnUnloaded;
    }

    private async void OnLoaded(object sender, RoutedEventArgs e)
    {
        // A nested Library grid is retained with the cached shell when Detail covers it. Loaded /
        // Unloaded can repeat during reparenting; use the actual tree, not an unconditional toggle.
        if (_active || !IsLoaded || Parent is null || _lifetime.IsCancellationRequested || _entry is null || !_entry.IsCurrent(Session.Client)) return;
        _active = true;
        if (_entry.Results.HasLoaded)
        {
            SyncCards();
            UpdateState();
            QueuePagingCheck();
        }
        else if (!_entry.Results.IsLoading && _entry.Results.Error is null && !_entry.Results.Unavailable)
        {
            await LoadAsync(_entry.Results.Begin());
        }
    }

    private void OnUnloaded(object sender, RoutedEventArgs e)
    {
        if (IsLoaded && Parent is not null) return;
        _active = false;
        _grid.CancelFocus();
        // Do not cancel the page lifetime here: a nested grid must still load pages after Back.
        _entry?.Results.StopLoading();
        if (IsSectionGrid) _ = ReleaseSectionArtworkAsync();
    }

    // Source-specific chrome lives in a partial, not in the section/grid renderer. ToolbarSlot and
    // SourceOverlay are Borders so Native AOT callers can fill Child without casting a presenter.
    partial void ConfigureSource();
    partial void UpdateSourceState();
    partial void RestoreSourceFocus(ref bool handled);
    partial void CleanupSource();

    protected override async void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        if (e.Parameter is not CatalogGridEntry entry) return;
        _entry = entry;
        _active = true;
        _prepareSectionArtwork = IsSectionGrid && Frame is PageFrame frame && !frame.WhenTransitionSettledAsync().IsCompleted;
        _grid.Spec = GridSpec;
        ConfigureSource();
        PageTitle.Text = UnavailableTitle.Text = entry.Source.Title;
        if (!entry.IsCurrent(Session.Client))
        {
            if (LayoutV2.Enabled) Cards.Visibility = Visibility.Visible;
            else UnavailablePanel.Visibility = Visibility.Visible;
            EmptyState.Show(MediaGridEmptyState.RowUnavailable);
            return;
        }

        if (!entry.Results.HasLoaded)
        {
            _initialRead = LoadAsync(entry.Results.Begin());
            await _initialRead;
        }
        else if (IsPersonalGrid)
        {
            await RefreshPersonalAsync();
        }
        else
        {
            SyncCards();
            UpdateState();
            // PageFrame calls IRestoresFocus after layout, before revealing the incoming page.
            QueuePagingCheck();
        }
    }

    private async Task LoadAsync(CatalogGridRequest request)
    {
        if (!_entry.IsCurrent(Session.Client)) return;
        var focusGeneration = _focusGeneration;
        UpdateState();
        try
        {
#if DEBUG_SERVER
            if (_librarySource is { IsPersonal: false, IsCollection: false }) DebugServer.ThrowIfCatalogFaulted();
#endif
            // A Section fits the same poster variant as Home. Keep its encoded disk keys
            // shared with the originating row.
            var artwork = IsSectionGrid ? ArtworkWidths.Tv1080 : GridArtwork;
            var page = await _entry.Source.LoadPageAsync(_entry.Client.Browse, artwork, request.Continuation, _lifetime.Token);
            if (!_active || _lifetime.IsCancellationRequested || !_entry.IsCurrent(Session.Client) || !_entry.Results.Apply(request, page)) return;
            SyncCards();
            UpdateState();
            // TvSectionBrowseScreen: only first entry/retry restores; later pages never take focus.
            if (focusGeneration == _focusGeneration &&
                (!request.Append || (_librarySource?.IsCollection == true && _entry.Results.LoadMoreError is not null)))
                RestoreFocus();
            QueuePagingCheck();
        }
        catch (OperationCanceledException) when (_lifetime.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            Log.Error("Catalog grid load", ex);
            // TvLibraryDetailViewModel.kt loadBrowse preserves server feedback and prefixes network
            // failures; collections and personal lists retain their separate error copy.
            var errorMessage = _librarySource is { IsPersonal: false, IsCollection: false }
                ? LibraryBrowseFeed.ErrorMessage(ex) : null;
            // screens/library/TvLibraryDetailScreen.kt / TvLibraryCollectionDetailScreen.kt keep
            // catalog failures retryable, including a 404 for a rejected preserved facet query.
            if (_active && _entry.IsCurrent(Session.Client) && _entry.Results.Fail(request,
                !IsPersonalGrid && _librarySource is null && ex is ApiException { ResponseStatusCode: 404 }, errorMessage))
            {
                UpdateState();
                if ((!request.Append || _librarySource?.IsCollection == true) && !_entry.Results.Unavailable)
                {
                    // TvPersonalScreens.kt PersonalInlineGrid gives an empty/error list's entry
                    // claim to Sort, keeping the controls reachable instead of focusing Retry.
                    if (IsInlinePersonalGrid)
                    {
                        if (focusGeneration == _focusGeneration) RestoreFocus();
                    }
                    else RestoreWhenReady(ErrorPanel, () => RetryButton.Focus(FocusState.Programmatic));
                }
            }
        }
    }

    /// <summary>
    /// The source's MediaGrid preset: Library Browse's grid posters, CatalogGrid's Home cards on the pushed pages
    /// (History, Section catalog, Collection detail) and the dense saved lists (D6).
    /// </summary>
    private MediaGridSpec GridSpec => _entry.Source switch
    {
        LibraryCatalogSource { IsPersonal: true } => MediaGridSpec.SavedList,
        HistoryCatalogSource or SectionBrowseSource or LibraryCatalogSource { IsCollection: true } => MediaGridSpec.Catalog,
        _ => MediaGridSpec.Posters,
    };

    private void SyncCards()
    {
        MeasureGrid();
        foreach (var card in _entry.Results.Items.Skip(_cards.Count))
        {
            _cards.Add(_grid.Card(card, _entry.Source.Title, deferArtwork: IsSectionGrid));
        }
    }

    private void MeasureGrid()
    {
        // TvLibraryDetailScreen.kt / TvSectionBrowseScreen.kt keep their columns. Cards.ActualWidth
        // already excludes the alphabet rail's margin; never reserve that space a second time.
        var viewport = (Root.ActualWidth > 0 ? Root.ActualWidth : Window.Current.Bounds.Width) - Cards.Margin.Left - Cards.Margin.Right;
        var slot = _grid.Measure(Cards.ActualWidth > 0 ? Math.Min(Cards.ActualWidth, viewport) : viewport);
        if (Skeleton.Visibility == Visibility.Visible && slot != _skeletonSlot)
        {
            _skeletonSlot = slot;
            Skeleton.ItemsSource = MediaGridSkeletonView.Rows(slot, LayoutV2.Enabled ? LayoutV2.Tokens : null);
        }
    }

    private void ShowSkeleton(bool visible)
    {
        if (!visible)
        {
            if (Skeleton.Visibility == Visibility.Collapsed) return;
            Skeleton.Visibility = Visibility.Collapsed;
            Skeleton.ItemsSource = null;
            _skeletonSlot = default;
            return;
        }

        Skeleton.Visibility = Visibility.Visible;
        MeasureGrid();
    }

    private void UpdateState()
    {
        var state = _entry.Results;
        var initialLoading = state.IsLoading && !state.HasLoaded;
        // TvLibraryDetailScreen.kt keeps the browse controls in the grid while a query loads and shows
        // an inline loading item under them. Hiding the grid would also hide the focused pill.
        var inlineLoading = initialLoading && _libraryToolbar is not null;
        // TVLibraryGridView.swift:193-208: Library Browse shows poster placeholders there, not a spinner.
        var skeleton = initialLoading && (_entry.Source is SectionBrowseSource
            || inlineLoading && _librarySource is { IsPersonal: false, IsCollection: false });
        var alignedLoading = initialLoading && LayoutV2.Enabled;
        LoadingRing.IsActive = !alignedLoading && initialLoading && !inlineLoading && !skeleton;
        LoadingSkeleton.Show(LoadingTiles, alignedLoading, tiles =>
        {
            var t = LayoutV2.Tokens;
            LoadingSkeleton.Rows(tiles, _grid.Slots, t.GridFirstArtTop, t.GridRowPitch, t.PosterRadius);
        });
        PageTitle.Opacity = alignedLoading ? 0 : 1;
        LoadingSkeleton.Show(_loadingTitle, alignedLoading, tiles => LoadingSkeleton.Title(tiles, LayoutV2.Tokens.GridTitleLine.Top));
        LoadingRing.Visibility = LoadingRing.IsActive ? Visibility.Visible : Visibility.Collapsed;
        UnavailablePanel.Visibility = state.Unavailable && !LayoutV2.Enabled ? Visibility.Visible : Visibility.Collapsed;
        ErrorPanel.Visibility = state.Error is not null && !state.Unavailable ? Visibility.Visible : Visibility.Collapsed;
        Cards.Visibility = (!initialLoading || inlineLoading || skeleton || alignedLoading) && !state.Unavailable && state.Error is null ? Visibility.Visible : Visibility.Collapsed;
        if (LayoutV2.Enabled && state.Unavailable) Cards.Visibility = Visibility.Visible;
        EmptyState.Show(state.Unavailable ? MediaGridEmptyState.RowUnavailable
            : state.HasLoaded && !state.IsLoading && state.Error is null && _cards.Count == 0 ? EmptyStateFor(_entry.Source) : null);
        MoreErrorPanel.Visibility = state.LoadMoreError is not null ? Visibility.Visible : Visibility.Collapsed;
        MoreLoading.IsActive = state.IsLoading && (state.HasLoaded || (!alignedLoading && inlineLoading && !skeleton));
        MoreLoading.Visibility = MoreLoading.IsActive ? Visibility.Visible : Visibility.Collapsed;
        ShowSkeleton(skeleton && !alignedLoading);
        UpdateSourceState();
    }

    private static MediaGridEmptyState EmptyStateFor(ICatalogGridSource source) => source switch
    {
        LibraryCatalogSource library => library.EmptyState,
        HistoryCatalogSource history => history.EmptyState,
        _ => MediaGridEmptyState.Row,
    };

    private void QueuePagingCheck()
    {
        if (!_active || _entry is null || _personalRefreshing || _pagingCheckQueued || !_entry.IsCurrent(Session.Client)
            || !_entry.Results.HasMore || _entry.Results.IsLoading || _entry.Results.LoadMoreError is not null) return;
        _pagingCheckQueued = true;
        _ = Dispatcher.RunAsync(CoreDispatcherPriority.Low, async () =>
        {
            _pagingCheckQueued = false;
            try
            {
                if (!_active || _personalRefreshing || !_entry.IsCurrent(Session.Client)) return;
                if (SearchResults.IsNearEnd(_grid.LastVisibleIndex(), _cards.Count) && _entry.Results.BeginMore() is { } request)
                {
                    await LoadAsync(request);
                }
            }
            catch (Exception ex)
            {
                Log.Error("Catalog grid paging", ex);
            }
        });
    }

    private void FocusAt(int index) => _grid.FocusAt(index, () => _active, animate: false);

    private void OnCardClick(object sender, ItemClickEventArgs e) => OpenCard(e.ClickedItem);

    private void OpenCard(object item)
    {
        if (item is not CardView view || !_entry.IsCurrent(Session.Client)) return;
        _entry.ReturnItemId = view.Card.ContentId;
        _entry.ReturnItemIndex = _cards.IndexOf(view);
        // A Library tab hosts this page in the shell's nested frame; details still cover the shell.
        // A pushed section grid has no current shell and uses its own (outer) PageFrame/journal.
        (ShellPage.Current?.Frame ?? Frame).Navigate(typeof(DetailPage), new DetailLoadingEntry(view.Card.ContentId, view.Card.Type));
    }

    public void RestoreFocus()
    {
        if (!_active || _entry is null || _personalRefreshing || !_entry.IsCurrent(Session.Client)) return;
        var handled = false;
        RestoreSourceFocus(ref handled);
        if (handled) return;
        if (_cards.Count == 0) return;
        var index = _cards.ToList().FindIndex(view => view.Card.ContentId == _entry.ReturnItemId);
        if (index < 0) index = Math.Clamp(_entry.ReturnItemIndex, 0, _cards.Count - 1);
        FocusAt(index);
    }

    /// <summary>
    /// Restarts the current source after its query changes. The source owns sort/filter state;
    /// the page owns clearing cards, fencing older responses and returning to the first result.
    /// Call on the UI thread, after updating the source, not from ConfigureSource.
    /// </summary>
    public Task ReloadAsync()
    {
        if (!_active || _entry is null || !_entry.IsCurrent(Session.Client)) return Task.CompletedTask;
        // A new sort/filter supersedes any in-flight personal return-target search.
        _personalRestoreVersion++;
        _personalRefreshing = false;
        CancelRouterFocus();
        _entry.ReturnItemId = null;
        _entry.ReturnItemIndex = 0;
        _lastFocusedIndex = 0;
        if (LayoutV2.Enabled) _grid.Scroller?.ChangeView(null, 0, null, true);
        _cards.Clear();
        return LoadAsync(_entry.Results.Begin());
    }

    private async void OnRetryClick(object sender, RoutedEventArgs e) => await ReloadAsync();

    private async void OnMoreRetryClick(object sender, RoutedEventArgs e)
    {
        if (_entry.Results.BeginMore(retry: true) is not { } request) return;
        // The footer disappears while loading. Hand focus back before removing its focused button.
        FocusAt(_lastFocusedIndex);
        await LoadAsync(request);
    }

    private void OnRootSizeChanged(object sender, SizeChangedEventArgs e)
    {
        if (_entry is not null && _entry.IsCurrent(Session.Client)) SyncCards();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        _active = false;
        _grid.CancelFocus();
        _lifetime.Cancel();
        _entry?.Results.StopLoading();
        CleanupSource();
        base.OnNavigatedFrom(e);
    }
}
