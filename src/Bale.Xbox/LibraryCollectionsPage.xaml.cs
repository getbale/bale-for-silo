using Bale.Xbox.Controls;
using System.Collections.ObjectModel;
using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.Foundation;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>screens/library/TvLibraryDetailScreen.kt CollectionsTab, including saved card entry and grouped headers.</summary>
public sealed partial class LibraryCollectionsPage : Page, IRestoresFocus
{
    private readonly ObservableCollection<LibraryCollectionRowView> _rows = [];
    private readonly List<CardView> _cards = [];
    private readonly Dictionary<CardView, LibraryCollectionCell> _cells = [];
    private readonly CancellationTokenSource _lifetime = new();
    private LibraryCollectionsEntry _entry = null!;
    private LibraryCollectionsGrid _grid = new([]);
    private bool _active;
    private bool _loading;
    private string? _error;
    private int _focusGeneration;

    public LibraryCollectionsPage()
    {
        InitializeComponent();
        // Layout v2 (ui-spec §2.3 rule 4): the group grids scroll in this page scroller, so it carries the grid's edge fade.
        if (LayoutV2.Enabled)
        {
            EdgeFade.Attach(Scroller, vertical: true);
            EmptyState.MoveToViewport(ScrollContent, Root);
        }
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

    protected override async void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        if (e.Parameter is not LibraryCollectionsEntry entry || !entry.IsCurrent) return;
        _entry = entry;
        _active = true;
        if (entry.Sections is null) await LoadAsync();
        else
        {
            BuildRows();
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
        UpdateState();
        try
        {
            var sections = await _entry.Client.LibraryBrowse.CollectionsAsync(_entry.LibraryId, _lifetime.Token);
            if (_lifetime.IsCancellationRequested || !_entry.IsCurrent) return;
            _entry.Sections = sections;
            BuildRows();
        }
        catch (OperationCanceledException) when (_lifetime.IsCancellationRequested) { }
        catch (Exception ex)
        {
            Log.Error("Library collections", ex);
            if (!_lifetime.IsCancellationRequested && _entry.IsCurrent)
                _error = string.IsNullOrWhiteSpace(ex.Message) ? "Failed to load collections" : ex.Message;
        }
        finally
        {
            _loading = false;
            if (!_lifetime.IsCancellationRequested && _entry.IsCurrent)
            {
                UpdateState();
                RestoreFocus();
            }
        }
    }

    // TVLibraryCollectionsView.swift:93-104: the MediaGrid's six grid-poster columns (LibraryCollectionsGrid.Columns) in the
    // scroller's padding; every group row is a SkylineMediaGridRowStyle GridView with the same slots.
    private RailSlotLayout Measure() => MediaGridLayout.Measure(
        (Root.ActualWidth > 0 ? Root.ActualWidth : Window.Current.Bounds.Width) - Scroller.Padding.Left - Scroller.Padding.Right,
        MediaGridSpec.Posters);

    private static void Size(CardView card, RailSlotLayout slot)
    {
        if (card.Width == slot.CardWidth) return;
        card.Update(card.Card, string.Empty, slot.CardWidth, MediaGridLayout.CardHeight(slot.CardWidth, card.Card.PosterAspectRatio),
            MediaGridSpec.Posters.Kind);
    }

    private void BuildRows()
    {
        _focusGeneration++;
        _grid = new LibraryCollectionsGrid(_entry.Sections ?? []);
        _cards.Clear();
        _cells.Clear();
        var slot = Measure();
        foreach (var cell in _grid.Cells)
        {
            var collection = cell.Collection;
            var item = new MediaCard(collection.Id, "collection", collection.Title, null, collection.Poster,
                null, null, null, null, null, null, null, null, [], null, null, null);
            var card = new CardView(item, string.Empty, slot.CardWidth, MediaGridLayout.CardHeight(slot.CardWidth, item.PosterAspectRatio),
                MediaGridSpec.Posters.Kind);
            _cards.Add(card);
            _cells[card] = cell;
        }
        _rows.Clear();
        foreach (var row in _grid.Rows)
            _rows.Add(new LibraryCollectionRowView(row.Header, row.Cells.Select(cell => _cards[cell.Index]).ToList()));
        UpdateState();
    }

    private void UpdateState()
    {
        bool loading = _loading && _cards.Count == 0;
        LoadingRing.IsActive = loading && !LayoutV2.Enabled;
        LoadingSkeleton.Show(LoadingTiles, loading && LayoutV2.Enabled, tiles =>
        {
            var t = LayoutV2.Tokens;
            var slots = Measure();
            double left = Scroller.Padding.Left;
            double top = Scroller.Padding.Top;
            LoadingSkeleton.Line(tiles, left, top, 60 * t.Unit, t.Caption);
            LoadingSkeleton.Rows(tiles, slots, top + t.Caption.LineHeight + t.GapSmall,
                slots.CardHeight + t.Body.LineHeight + t.GapLarge, t.PosterRadius, left);
        });
        LoadingRing.Visibility = LoadingRing.IsActive ? Visibility.Visible : Visibility.Collapsed;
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
            Reveal(container);
            return true;
        });
    }

    private void Reveal(ContentControl container)
    {
        if (container.ContentTemplateRoot is not FrameworkElement root || root.FindName("Art") is not FrameworkElement art) return;
        var offset = art.TransformToVisual(Scroller).TransformPoint(new Point(0, 0)).Y;
        var distance = LibraryCollectionsGrid.ScrollDistance(offset, art.ActualHeight, Scroller.ViewportHeight, Scroller.Padding.Top);
        if (Math.Abs(distance) > 0.5) Scroller.ChangeView(null, Scroller.VerticalOffset + distance, null, true);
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
        CardFocus.Apply(container, true);
        _entry.LastFocusedId = cell.Collection.Id;
        _entry.LastFocusedIndex = cell.Index;
        Reveal(container);
    }

    private void OnCollectionBlur(object sender, RoutedEventArgs e)
    {
        if (e.OriginalSource is ContentControl { Content: CardView } container) CardFocus.Apply(container, false);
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

    private void OnRootSizeChanged(object sender, SizeChangedEventArgs e)
    {
        if (_entry is null) return;
        var slot = Measure();
        foreach (var card in _cards) Size(card, slot);
    }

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
