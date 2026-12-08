using Bale.Xbox.Controls;
using System.Collections.ObjectModel;
using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.Foundation;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>screens/library/TvLibraryDetailScreen.kt CollectionsTab, on Bale's B.2 grid-page layout with a header.</summary>
public sealed partial class LibraryCollectionsPage : Page, IRestoresFocus
{
    private readonly ObservableCollection<LibraryCollectionRowView> _rows = [];
    private readonly List<CardView> _cards = [];
    private readonly Dictionary<CardView, LibraryCollectionCell> _cells = [];
    private readonly CancellationTokenSource _lifetime = new();
    private readonly Grid _alignedHeader = new() { VerticalAlignment = VerticalAlignment.Top, IsHitTestVisible = false };
    private readonly TextBlock _pageTitle = new();
    private readonly TextBlock _collectionCount = new() { Visibility = Visibility.Collapsed };
    private readonly Canvas _loadingTitle = new() { IsHitTestVisible = false, Visibility = Visibility.Collapsed };
    private Style? _rowItemContainerStyle;
    private LibraryCollectionsEntry _entry = null!;
    private LibraryCollectionsGrid _grid = new([], LayoutV2.Poster.VisibleSlots);
    private bool _active;
    private bool _loading;
    private string? _error;
    private int _focusGeneration;
    private readonly GridRowScroll _rowScroll;

    public LibraryCollectionsPage()
    {
        InitializeComponent();
        ConfigureAlignedGrid();
        _rowScroll = new GridRowScroll(Scroller);
        Rows.ItemsSource = _rows;
        Rows.GettingFocus += OnGridGettingFocus;
        // theme/Layout.kt rememberTvGridBringIntoViewSpec owns scrolling, not UWP's geometric reveal.
        Rows.BringIntoViewRequested += (_, args) => args.Handled = true;
        Loaded += OnLoaded;
        Unloaded += (_, _) =>
        {
            if (IsLoaded && Parent is not null) return;
            _active = false;
            _focusGeneration++;
        };
    }

    private void ConfigureAlignedGrid()
    {
        var tokens = LayoutV2.Tokens;
        UseLayoutRounding = false;

        // Layout v2 (ui-spec §2.3 rule 4, B.2 item 2): fixed edge-fade mask with top stop at the header.
        Scroller.Margin = LayoutV2.TopGap(tokens.GridTopFade.Top);
        Scroller.Padding = new Thickness(0, MediaGrid.AlignedSlotsInset, 0,
            Math.Max(0, tokens.Platform.Height - tokens.GridTopFade.Top - MediaGrid.AlignedSlotsInset - 2 * tokens.GridRowPitch));
        EdgeFade.Attach(Scroller, vertical: true, topFade: tokens.GridTopFade);

        var titleLine = new Grid
        {
            Height = tokens.PageTitle.LineHeight,
            ColumnSpacing = tokens.GapMedium,
            Margin = new Thickness(tokens.ContentLeft, tokens.GridTitleLine.Top,
                tokens.Platform.Width - tokens.ContentRight, 0),
            VerticalAlignment = VerticalAlignment.Top,
        };
        var title = new Grid
        {
            HorizontalAlignment = HorizontalAlignment.Left,
            ColumnSpacing = tokens.GapMedium,
        };
        title.ColumnDefinitions.Add(new ColumnDefinition());
        title.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        LayoutV2.TextLine(_pageTitle, tokens.PageTitle);
        _pageTitle.FontFamily = LayoutV2.Inter;
        _pageTitle.FontWeight = FontWeights.Bold;
        _pageTitle.Foreground = LayoutV2.White;
        LayoutV2.TextLine(_collectionCount, tokens.Body);
        _collectionCount.FontFamily = LayoutV2.Inter;
        _collectionCount.Foreground = LayoutV2.CaptionColor;
        _collectionCount.VerticalAlignment = VerticalAlignment.Center;
        Grid.SetColumn(_collectionCount, 1);
        title.Children.Add(_pageTitle);
        title.Children.Add(_collectionCount);
        titleLine.Children.Add(title);

        _alignedHeader.Height = tokens.GridTitleLine.Bottom;
        _alignedHeader.Children.Add(titleLine);
        _alignedHeader.Children.Add(_loadingTitle);
        Root.Children.Insert(1, _alignedHeader);
    }

    protected override async void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        if (e.Parameter is not LibraryCollectionsEntry entry || !entry.IsCurrent) return;
        _entry = entry;
        _pageTitle.Text = entry.Title;
        _active = true;
        if (entry.Sections is null) await LoadAsync();
        else
        {
            BuildRows();
            UpdateState();
            RestoreFocus();
        }
    }

    private async void OnLoaded(object sender, RoutedEventArgs e)
    {
        // The cached shell can unload/reparent its nested tab during an outer collection visit.
        if (_active || !IsLoaded || Parent is null || _lifetime.IsCancellationRequested || _entry?.IsCurrent != true) return;
        _active = true;
        if (_entry.Sections is null && !_loading && _error is null) await LoadAsync();
    }

    private async Task LoadAsync()
    {
        if (_loading || !_active || !_entry.IsCurrent) return;
        _loading = true;
        _error = null;
        var focusGeneration = _focusGeneration;
        bool restoreFocus = false;
        UpdateState();
        try
        {
            var read = _entry.Client.LibraryBrowse.CollectionsAsync(_entry.LibraryId, _lifetime.Token);
            // The nested frame prepares the incoming page at zero opacity. A fast read can finish
            // during that preparation, before any skeleton reaches the screen.
            var transition = PageFrame.WhenPageTransitionsSettleAsync(Frame as PageFrame);
            await Task.WhenAll(read, transition);
            if (_lifetime.IsCancellationRequested || !_entry.IsCurrent) return;
            _entry.Sections = await read;
            restoreFocus = focusGeneration == _focusGeneration;
            BuildRows();
        }
        catch (OperationCanceledException) when (_lifetime.IsCancellationRequested) { }
        catch (Exception ex)
        {
            Log.Error("Library collections", ex);
            if (!_lifetime.IsCancellationRequested && _entry.IsCurrent)
            {
                _error = string.IsNullOrWhiteSpace(ex.Message) ? "Failed to load collections" : ex.Message;
                restoreFocus = focusGeneration == _focusGeneration;
            }
        }
        finally
        {
            _loading = false;
            if (!_lifetime.IsCancellationRequested && _entry.IsCurrent)
            {
                UpdateState();
                if (restoreFocus) RestoreFocus();
            }
        }
    }

    private void OnGroupHeaderLoading(FrameworkElement sender, object args)
    {
        if (sender is not TextBlock header) return;
        var tokens = LayoutV2.Tokens;
        header.Foreground = LayoutV2.CaptionColor;
        header.Margin = new Thickness(tokens.ContentLeft, tokens.FocusReach,
            tokens.Platform.Width - tokens.ContentRight, Math.Max(0, tokens.GapSmall - tokens.FocusReach));
    }

    private void OnRowGridLoading(FrameworkElement sender, object args)
    {
        if (sender is GridView grid) ConfigureRowGrid(grid);
    }

    private void OnRowGridLoaded(object sender, RoutedEventArgs e)
    {
        if (sender is GridView grid) ConfigureRowGrid(grid);
    }

    private void OnRowContainerContentChanging(ListViewBase sender, ContainerContentChangingEventArgs args)
    {
        if (sender is GridView grid) ConfigureRowGrid(grid);
        if (args.InRecycleQueue) return;
        if (args.ItemContainer.ContentTemplateRoot is FrameworkElement root)
            LayoutV2.PrepareCard(root, LayoutV2.Poster);
        else if (args.Phase == 0)
            args.RegisterUpdateCallback(OnRowContainerContentChanging);
    }

    // ui-spec B.2 item 2: each row uses the rail's 8-column poster slots with full-width padding so column 1 and
    // column 8 focus rings sit inside the GridView's internal scroller without left/right clipping.
    private void ConfigureRowGrid(GridView grid)
    {
        var slot = LayoutV2.Poster;
        var tokens = LayoutV2.Tokens;
        grid.UseLayoutRounding = false;
        var padding = new Thickness(slot.SideInset, 0, slot.TrailingInset, 0);
        if (grid.Padding != padding) grid.Padding = padding;
        if (_rowItemContainerStyle is null && grid.ItemContainerStyle is not null)
        {
            var style = new Style(typeof(GridViewItem)) { BasedOn = grid.ItemContainerStyle };
            style.Setters.Add(new Setter(FrameworkElement.MarginProperty, new Thickness(0, 0, slot.Gap, 0)));
            _rowItemContainerStyle = style;
        }
        if (_rowItemContainerStyle is not null && !ReferenceEquals(grid.ItemContainerStyle, _rowItemContainerStyle))
            grid.ItemContainerStyle = _rowItemContainerStyle;
        if (grid.ItemsPanelRoot is ItemsWrapGrid panel)
        {
            if (panel.MaximumRowsOrColumns != slot.VisibleSlots) panel.MaximumRowsOrColumns = slot.VisibleSlots;
            if (panel.ItemWidth != slot.Pitch) panel.ItemWidth = slot.Pitch;
            if (panel.ItemHeight != tokens.GridRowPitch) panel.ItemHeight = tokens.GridRowPitch;
        }
    }

    private void BuildRows()
    {
        _focusGeneration++;
        var slot = LayoutV2.Poster;
        _grid = new LibraryCollectionsGrid(_entry.Sections ?? [], slot.VisibleSlots);
        _cards.Clear();
        _cells.Clear();
        foreach (var cell in _grid.Cells)
        {
            var collection = cell.Collection;
            var item = new MediaCard(collection.Id, "collection", collection.Title, null, collection.Poster,
                null, null, null, null, null, null, null, null, [], null, null, null);
            var card = new CardView(item, string.Empty, slot.CardWidth, slot.CardHeight,
                MediaGridSpec.Posters.Kind, owner: null, layout: LayoutV2.Tokens);
            _cards.Add(card);
            _cells[card] = cell;
        }
        _rows.Clear();
        foreach (var row in _grid.Rows)
            _rows.Add(new LibraryCollectionRowView(row.Header, row.Cells.Select(cell => _cards[cell.Index]).ToList()));
    }

    private void UpdateState()
    {
        bool loading = _loading && _cards.Count == 0;
        LoadingSkeleton.Grid(LoadingTiles, _loadingTitle, loading, LayoutV2.Poster);
        _pageTitle.Opacity = loading ? 0 : 1;
        var countText = !loading ? _grid.CountText : null;
        _collectionCount.Text = countText ?? string.Empty;
        _collectionCount.Visibility = countText is not null ? Visibility.Visible : Visibility.Collapsed;
        EmptyState.Show(!_loading && _error is null && _entry.Sections is not null && _cards.Count == 0 ? MediaGridEmptyState.LibraryCollections : null);
        ErrorPanel.Visibility = _error is not null && _cards.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        ErrorMessage.Text = _error ?? string.Empty;
    }

    internal bool ShowsLibrary(string libraryId, string? mediaScope) => _entry?.IsCurrent == true
        && _entry.LibraryId == libraryId && _entry.MediaScope == mediaScope;

    internal void FocusContent() => RestoreFocus();

    public void RestoreFocus()
    {
        if (!_active || _entry?.IsCurrent != true) return;
        if (_cards.Count > 0) FocusAt(RememberedCollection());
        else if (_error is not null)
        {
            var generation = ++_focusGeneration;
            FocusRetry.Until(ErrorPanel, () => !_active || generation != _focusGeneration || RetryButton.Focus(FocusState.Programmatic));
        }
    }

    private void FocusAt(int index, Func<bool>? wanted = null)
    {
        if (index < 0 || index >= _cards.Count) return;
        var view = _cards[index];
        var generation = ++_focusGeneration;
        FocusRetry.Until(Rows, () =>
        {
            if (!_active || generation != _focusGeneration || !_entry.IsCurrent || wanted?.Invoke() == false) return true;
            var container = Containers(Rows).FirstOrDefault(item => ReferenceEquals(item.Content, view));
            if (container?.Focus(FocusState.Programmatic) != true) return false;
            if (_cells.TryGetValue(view, out var cell)) Reveal(container, cell);
            return true;
        });
    }

    private void Reveal(ContentControl container, LibraryCollectionCell cell)
    {
        if (container.ContentTemplateRoot is not FrameworkElement root || root.FindName("Art") is not FrameworkElement art) return;
        var tokens = LayoutV2.Tokens;
        var artInScroller = art.TransformToVisual(Scroller).TransformPoint(new Point(0, 0)).Y;
        var artTop = Scroller.VerticalOffset + artInScroller;
        var firstArt = tokens.GridFirstArtTop - tokens.GridTopFade.Top;
        var secondArt = tokens.GridSecondArtTop - tokens.GridTopFade.Top;
        var isFirstRow = _grid.Cells.Count > 0 && cell.Row == _grid.Cells[0].Row;
        // SC-1..3: slide through the shared row scroll owner; the target comes from the pending destination.
        var target = LibraryCollectionsGrid.AlignedScrollOffset(artTop, firstArt, secondArt, _rowScroll.Anchor, isFirstRow);
        _rowScroll.To(target);
    }

    private void OnGridGettingFocus(UIElement sender, GettingFocusEventArgs args)
    {
        try
        {
            // CollectionsTab's enter requester applies to every entry, not only the initial load.
            if (_cards.Count == 0 || Within(args.OldFocusedElement, Rows)
                || args.NewFocusedElement is not ContentControl { Content: CardView }) return;
            var target = Containers(Rows).FirstOrDefault(item => ReferenceEquals(item.Content, _cards[RememberedCollection()]));
            if (target is not null && !ReferenceEquals(target, args.NewFocusedElement)) args.TrySetNewFocusedElement(target);
        }
        catch (Exception ex) { Log.Error("Collection grid entry", ex); }
    }

    private void OnCollectionFocus(object sender, RoutedEventArgs e)
    {
        if (e.OriginalSource is not ContentControl { Content: CardView card } container || !_cells.TryGetValue(card, out var cell)) return;
        ApplyCardFocus(container, focused: true);
        _entry.LastFocusedId = cell.Collection.Id;
        _entry.LastFocusedIndex = cell.Index;
        Reveal(container, cell);
    }

    private void OnCollectionBlur(object sender, RoutedEventArgs e)
    {
        if (e.OriginalSource is ContentControl { Content: CardView } container) ApplyCardFocus(container, focused: false);
    }

    private static void ApplyCardFocus(ContentControl container, bool focused)
    {
        if (container.ContentTemplateRoot is FrameworkElement root) LayoutV2.SetLandingCaptionFocus(root, focused);
        CardFocus.ApplyRingOnly(container, focused);
    }

    private void OnCollectionClick(object sender, ItemClickEventArgs e)
    {
        if (e.ClickedItem is not CardView card || !_cells.TryGetValue(card, out var cell) || !_entry.IsCurrent) return;
        _entry.LastFocusedId = cell.Collection.Id;
        _entry.LastFocusedIndex = cell.Index;
        OpenCollection(cell);
    }

    private void OpenCollection(LibraryCollectionCell cell)
    {
        if (ShellPage.Current is not { } shell || !_entry.IsCurrent) return;
        _focusGeneration++;
        // navigation/TvAppNavigation.kt opens an outer collection route; Back returns to the cached
        // Collections tab, whose saved ID is restored through ShellPage + IRestoresFocus/FocusRetry.
        var source = LibraryCatalogSource.Collection(_entry.LibraryId, _entry.MediaScope, cell.Collection, _entry.Client.LibraryBrowse);
        shell.Frame.Navigate(typeof(CatalogGridPage), new CatalogGridEntry(source, _entry.Client));
    }

    private async void OnRetryClick(object sender, RoutedEventArgs e) => await LoadAsync();

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        _active = false;
        _focusGeneration++;
        _lifetime.Cancel();
        base.OnNavigatedFrom(e);
    }

    private static IEnumerable<ContentControl> Containers(DependencyObject root)
    {
        if (root is ContentControl { Content: CardView } container) yield return container;
        for (var index = 0; index < VisualTreeHelper.GetChildrenCount(root); index++)
            foreach (var child in Containers(VisualTreeHelper.GetChild(root, index))) yield return child;
    }

    private static bool Within(DependencyObject? element, DependencyObject ancestor)
    {
        for (var node = element; node is not null; node = VisualTreeHelper.GetParent(node))
            if (ReferenceEquals(node, ancestor)) return true;
        return false;
    }
}
