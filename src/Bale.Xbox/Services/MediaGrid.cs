using System.Collections.ObjectModel;
using Bale.Core.Layout;
using Bale.Core.Browse;
using Bale.Xbox.Views;
using Windows.Foundation;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Services;

/// <summary>
/// The shared media grid (Stage 4; TVCatalogGrid.swift, CatalogGrid.swift). A page declares a GridView with
/// <c>SkylineMediaGridStyle</c> (Themes/MediaCards.xaml: the shared MediaCard template, the 20 epx column gap, a
/// wrap-grid panel) and attaches this with its <see cref="MediaGridSpec"/>. It owns what each grid page used to rebuild:
/// <list type="bullet">
/// <item>slot measurement (<see cref="MediaGridLayout"/> over RailSlotLayout) and every card's size, headroom and row gap;</item>
/// <item>the shared card focus (CardFocus: 1.05 lift, ring, caption brightening; TVCardFocusStyle.swift);</item>
/// <item>direction keys on legacy grids (routed pages use FocusRouter);</item>
/// <item>containers found among ItemsPanelRoot.Children (ContainerFromIndex returns null under Native AOT);</item>
/// <item>in layout v2, the grid's edge fade (<see cref="EdgeFade"/>).</item>
/// </list>
/// </summary>
internal sealed class MediaGrid
{
    // FocusRetry gives a move 60 layout passes; give up one pass before it stops.
    private const int FocusAttempts = 60;

    private readonly GridView _view;
    private readonly ObservableCollection<CardView> _items;
    private ScrollViewer? _scroller;
    private bool _loggedPanelFallback;
    private int _focusGeneration;
    private Func<double>? _leadHeight;
    private UIElement? _bringIntoViewSource;
    private CardView? _alignedFocus;
    private CardView? _realizingFocus;
    private GridRowScroll? _rowScroll;
    private LibraryCollectionsGrid? _sectionLayout;
    private readonly Dictionary<CardView, LibraryCollectionCell> _sectionCells = [];
    private int? _focusedSection;

    internal int[]? SectionRowStarts => _sectionLayout?.FocusRowStarts;
    private int SlotCount => _sectionLayout?.SlotCount ?? _items.Count;

    // The logical card list is shared by focus, activation and restoration. Only the wrap panel
    // sees the empty slots, so neither paging nor focus treats one as a card.
    internal void SetSections(LibraryCollectionsGrid? layout)
    {
        SetFocusedSection(null, null);
        _sectionLayout = layout;
        _sectionCells.Clear();
        if (layout is null)
        {
            _view.ItemsSource = _items;
        }
        else
        {
            var slots = new ObservableCollection<object>();
            for (var index = 0; index < layout.Cells.Count; index++)
            {
                var cell = layout.Cells[index];
                while (slots.Count < cell.Slot) slots.Add(new MediaGridGap());
                var card = _items[index];
                _sectionCells.Add(card, cell);
                slots.Add(card);
            }
            _view.ItemsSource = slots;
        }
        UpdateAlignedPadding();
    }

    private void PrepareSectionSlot(ContainerContentChangingEventArgs args)
    {
        var item = args.ItemContainer;
        var gap = args.Item is MediaGridGap;
        item.IsEnabled = !gap;
        item.IsTabStop = !gap;
        item.IsHitTestVisible = !gap;
        item.Opacity = gap ? 0 : args.Item is CardView card ? SectionOpacity(card) : 1;
    }

    private double SectionOpacity(CardView card) =>
        _focusedSection is { } section && _sectionCells.TryGetValue(card, out var cell) && cell.SectionIndex != section
            ? LayoutTokens.GridSectionDimOpacity : 1;

    private void SetFocusedSection(int? section, string? shelfName)
    {
        if (_focusedSection == section) return;
        _focusedSection = section;
        foreach (var item in Containers())
            if (item.Content is CardView card) item.Opacity = SectionOpacity(card);
        ShelfChanged?.Invoke(shelfName);
    }

    internal event Action<string?>? ShelfChanged;


    private double _alignedPitch;
    private bool _calendarRows;
    private bool _scrollingHeaderRows;

    private bool UsesTokenRows => UsesAlignedRows || _scrollingHeaderRows;

    private bool UsesAlignedRows => _leadHeight is not null;
    internal double AlignedLeadHeight => _leadHeight?.Invoke() ?? 0;
    internal static double AlignedSlotsInset => LayoutV2.Tokens.GridTopFade.Height - LayoutV2.Tokens.FocusReach;

    /// <summary>Use the landing's poster frame and two resting art lines for a B.2 grid.</summary>
    internal void UseAlignedRows(Func<double>? leadHeight = null)
    {
        AttachAlignedRows(LayoutV2.Poster, LayoutV2.Tokens.GridRowPitch, LayoutV2.Tokens.GridTopFade,
            leadHeight);
    }

    internal void UseCalendarRows()
    {
        _calendarRows = true;
        var tokens = LayoutV2.Tokens;
        AttachAlignedRows(LayoutV2.Wide, tokens.CalendarGridPitch,
            new LayoutBand(tokens.CalendarGridTop - tokens.FocusReach, tokens.CalendarGridTop), null);
    }

    /// <summary>Token-sized poster rows below a scrolling header, with the grid's normal focus reveal.</summary>
    internal void UseScrollingHeaderRows()
    {
        _scrollingHeaderRows = true;
        var tokens = LayoutV2.Tokens;
        UseTokenRows(LayoutV2.Poster, tokens.GridRowPitch);
        _view.Padding = new Thickness(Slot.SideInset, 0, Slot.TrailingInset, tokens.Platform.Height - tokens.SafeBottom);
        EdgeFade.Attach(_view, vertical: true, topFade: tokens.InfoBoxTopFade);
    }

    private void AttachAlignedRows(RailSlotLayout slots, double pitch, LayoutBand fade, Func<double>? leadHeight)
    {
        _leadHeight = leadHeight ?? (() => 0);
        _view.Margin = LayoutV2.TopGap(fade.Top);
        EdgeFade.Attach(_view, vertical: true, topFade: _calendarRows ? null : fade);
        UseTokenRows(slots, pitch);
        _items.CollectionChanged += (_, _) => UpdateAlignedPadding();
        UpdateAlignedPadding();
    }

    private void UseTokenRows(RailSlotLayout slots, double pitch)
    {
        _alignedPitch = pitch;
        Slot = slots;
        _view.UseLayoutRounding = false;
        var style = new Style(typeof(GridViewItem)) { BasedOn = _view.ItemContainerStyle };
        // Give the virtualizing panel the same slot size even if WinRT projects it only as Panel.
        style.Setters.Add(new Setter(FrameworkElement.WidthProperty, Slot.CardWidth));
        style.Setters.Add(new Setter(FrameworkElement.HeightProperty, _alignedPitch));
        style.Setters.Add(new Setter(FrameworkElement.MarginProperty, new Thickness(0, 0, Slot.Gap, 0)));
        _view.ItemContainerStyle = style;
        _view.ContainerContentChanging += PrepareAlignedCard;
    }

    private void UpdateAlignedPadding()
    {
        var rows = SlotCount > Slot.VisibleSlots ? 2 : 1;
        var tokens = LayoutV2.Tokens;
        var inset = _calendarRows ? 0 : AlignedSlotsInset;
        var bottom = tokens.Platform.Height - _view.Margin.Top - inset - rows * _alignedPitch;
        var padding = new Thickness(Slot.SideInset, 0, Slot.TrailingInset, Math.Max(0, bottom));
        if (_view.Padding != padding) _view.Padding = padding;
    }

    private void PrepareAlignedCard(ListViewBase sender, ContainerContentChangingEventArgs args)
    {
        if (args.InRecycleQueue) return;
        if (_sectionLayout is not null)
        {
            PrepareSectionSlot(args);
            if (args.Item is MediaGridGap) return;
        }
        if (UsesAlignedRows && ScrollViewer.GetBringIntoViewOnFocusChange(args.ItemContainer))
            ScrollViewer.SetBringIntoViewOnFocusChange(args.ItemContainer, false);
        if (args.ItemContainer.ContentTemplateRoot is FrameworkElement root)
        {
            LayoutV2.PrepareCard(root, Slot);
            if (_calendarRows && root.FindName("CaptionSubtitle") is TextBlock caption)
                LayoutV2.TextLine(caption, LayoutV2.Tokens.Caption);
        }
        else if (args.Phase == 0)
            args.RegisterUpdateCallback(PrepareAlignedCard);
    }

    private MediaGrid(GridView view, ObservableCollection<CardView> items, MediaGridSpec spec, bool routed)
    {
        _view = view;
        _items = items;
        Spec = spec;
        Slot = spec.Frame;
        view.ItemsSource = items;
        view.GotFocus += OnGotFocus;
        view.LostFocus += OnLostFocus;
        view.Unloaded += (_, _) => SetFocusedSection(null, null);
        if (!routed) view.PreviewKeyDown += OnPreviewKeyDown;
        view.Loaded += (_, _) => { ApplyPanel(); HookScroller(); };
        view.ContainerContentChanging += (_, _) => { ApplyPanel(); HookScroller(); };
        // Layout v2 (ui-spec §2.3 rule 4): the grid fades across the top and bottom margins, from each safe line to the screen edge.
        EdgeFade.Attach(view, vertical: true);
    }

    /// <summary>Attaches the shared grid behaviour and binds <paramref name="items"/> as the grid's ItemsSource.</summary>
    public static MediaGrid Attach(GridView view, ObservableCollection<CardView> items, MediaGridSpec spec, bool routed = false) =>
        new(view, items, spec, routed);

    /// <summary>The page's preset. Changing it takes effect at the next <see cref="Measure"/>.</summary>
    public MediaGridSpec Spec { get; set; }

    /// <summary>The last measurement: columns, slot and card width.</summary>
    private RailSlotLayout Slot { get; set; }

    public int Columns => Slot.VisibleSlots;
    internal RailSlotLayout Slots => Slot;

    /// <summary>Up from the first row (the page's header, chips or tab bar); true when the page took the move.</summary>
    public Func<int, bool>? UpFromTop { get; set; }

    /// <summary>While true the grid leaves direction keys alone (a card menu owns input).</summary>
    public Func<bool>? Paused { get; set; }

    /// <summary>A card took focus (its index in the items).</summary>
    public event Action<int, CardView>? CardFocused;

    /// <summary>The grid's own ScrollViewer scrolled.</summary>
    public event Action? ViewChanged;

    /// <summary>The grid's own ScrollViewer, once its template exists.</summary>
    public ScrollViewer? Scroller
    {
        get
        {
            HookScroller();
            return _scroller;
        }
    }

    public static GridDirection? Direction(VirtualKey key) => key switch
    {
        VirtualKey.Left or VirtualKey.GamepadDPadLeft or VirtualKey.GamepadLeftThumbstickLeft => GridDirection.Left,
        VirtualKey.Right or VirtualKey.GamepadDPadRight or VirtualKey.GamepadLeftThumbstickRight => GridDirection.Right,
        VirtualKey.Up or VirtualKey.GamepadDPadUp or VirtualKey.GamepadLeftThumbstickUp => GridDirection.Up,
        VirtualKey.Down or VirtualKey.GamepadDPadDown or VirtualKey.GamepadLeftThumbstickDown => GridDirection.Down,
        _ => null,
    };

    /// <summary>
    /// Measures the slots for a grid <paramref name="width"/> wide (its own padding is subtracted) and resizes every card.
    /// Whole-epx slots and column-wide cards also fit when CsWinRT projects the panel only as its base type and it
    /// sizes every slot from its first container.
    /// </summary>
    public RailSlotLayout Measure(double width)
    {
        if (!UsesTokenRows) Slot = MediaGridLayout.Measure(width - _view.Padding.Left - _view.Padding.Right, Spec);
        ApplyPanel();
        foreach (var view in _items) Resize(view);
        return Slot;
    }

    /// <summary>A card for <paramref name="card"/> at the measured slot width.</summary>
    public CardView Card(MediaCard card, string rowTitle, bool deferArtwork = false) =>
        new(card, rowTitle, Slot.CardWidth, CardHeight(card), Spec.Kind, owner: null, layout: UsesTokenRows ? LayoutV2.Tokens : null, deferArtwork: deferArtwork);

    public IEnumerable<ContentControl> Containers() =>
        _view.ItemsPanelRoot?.Children.OfType<ContentControl>().Where(item => item.Content is CardView) ?? [];

    public ContentControl? Container(CardView view) => Containers().FirstOrDefault(item => ReferenceEquals(item.Content, view));

    internal int Count => _view.Visibility == Visibility.Visible ? _items.Count : 0;

    internal int? IndexAtSource(DependencyObject? source)
    {
        for (var node = source; node is not null && !ReferenceEquals(node, _view); node = VisualTreeHelper.GetParent(node))
            if (node is ContentControl { Content: CardView card } item && ReferenceEquals(
                VisualTreeHelper.GetParent(item), _view.ItemsPanelRoot))
                return XamlFocusRouter.Index(_items.IndexOf(card));
        return null;
    }

    internal IEnumerable<CardView> VisibleCards()
    {
        if (Scroller is not { ViewportHeight: > 0 } scroller) yield break;
        foreach (var container in Containers())
        {
            var top = container.TransformToVisual(scroller).TransformPoint(new Point(0, 0)).Y;
            if (top < scroller.ViewportHeight && top + container.ActualHeight > 0 && container.Content is CardView card)
                yield return card;
        }
    }

    /// <summary>The last card whose container shows in the grid's viewport; -1 when none does (paging checks).</summary>
    public int LastVisibleIndex() => VisibleCards().Select(_items.IndexOf).DefaultIfEmpty(-1).Max();

    /// <summary>
    /// Focuses the card at <paramref name="index"/> and brings it into view, realizing it first when needed. A later
    /// FocusAt or <see cref="CancelFocus"/>, a false <paramref name="wanted"/> or the grid unloading drops a pending move;
    /// <paramref name="giveUp"/> runs if the card never realizes.
    /// </summary>
    public void FocusAt(int index, Func<bool>? wanted = null, Func<bool>? giveUp = null, bool animate = true)
    {
        if (index < 0 || index >= _items.Count) return;
        var target = _items[index];
        CancelFocus();
        var generation = _focusGeneration;
        if (wanted?.Invoke() == false) return;
        var originalOffset = UsesAlignedRows ? (Scroller is null ? null : _rowScroll?.Anchor) : null;
        if (TryFocus(target, index, animate, originalOffset)) return;
        if (UsesAlignedRows) _realizingFocus = target;
        else _view.ScrollIntoView(target);
        var attempts = FocusAttempts;
        FocusRetry.Until(_view, () =>
        {
            if (generation != _focusGeneration) return true;
            // Containers recycle independently of the data. Appends keep this index, while a replaced
            // or removed card must retire its deferred move.
            if (wanted?.Invoke() == false || index >= _items.Count || !ReferenceEquals(_items[index], target)
                || TryFocus(target, index, animate, originalOffset))
            {
                _realizingFocus = null;
                return true;
            }
            if (UsesAlignedRows) AlignRow(index, animate: false, originalOffset);
            if (--attempts > 0) return false;
            _realizingFocus = null;
            return giveUp?.Invoke() ?? true;
        }, stopped: () =>
        {
            if (generation == _focusGeneration) _realizingFocus = null;
        });
    }

    /// <summary>Drops a pending <see cref="FocusAt"/>: the viewer or another focus request took over.</summary>
    public void CancelFocus()
    {
        _focusGeneration++;
        _realizingFocus = null;
    }

    private bool TryFocus(CardView target, int index, bool animate, double? originalOffset)
    {
        if (Container(target) is not { } container || !container.Focus(FocusState.Programmatic)) return false;
        if (UsesAlignedRows)
        {
            _alignedFocus = target;
            AlignRow(index, animate, originalOffset);
        }
        else if (animate) container.StartBringIntoView();
        else container.StartBringIntoView(new BringIntoViewOptions { AnimationDesired = false });
        return true;
    }

    private void AlignRow(int index, bool animate, double? originalOffset = null)
    {
        if (Scroller is not { } scroller || _rowScroll is not { } rows) return;
        var slot = _sectionLayout?.Cells[index].Slot ?? index;
        var offset = CatalogGridLayout.RestingOffset(slot, SlotCount, Columns, _alignedPitch,
            AlignedLeadHeight, scroller.VerticalOffset, originalOffset ?? rows.Destination);
        rows.To(offset, animate);
    }

    private double CardHeight(MediaCard card) => UsesTokenRows ? Slot.CardHeight
        : MediaGridLayout.CardHeight(Slot.CardWidth, card.PosterAspectRatio);

    private void Resize(CardView view)
    {
        if (view.Width == Slot.CardWidth && view.Kind == Spec.Kind) return;
        view.Update(view.Card, view.RowTitle, Slot.CardWidth, CardHeight(view.Card), Spec.Kind);
    }

    private void ApplyPanel()
    {
        var root = _view.ItemsPanelRoot;
        if (UsesAlignedRows && !ReferenceEquals(root, _bringIntoViewSource))
        {
            if (_bringIntoViewSource is { } old) old.BringIntoViewRequested -= OnCardBringIntoView;
            _bringIntoViewSource = root;
            if (root is not null) root.BringIntoViewRequested += OnCardBringIntoView;
        }
        if (root is ItemsWrapGrid panel)
        {
            if (panel.MaximumRowsOrColumns != Slot.VisibleSlots) panel.MaximumRowsOrColumns = Slot.VisibleSlots;
            if (panel.ItemWidth != Slot.Pitch) panel.ItemWidth = Slot.Pitch;
            if (UsesTokenRows && panel.ItemHeight != _alignedPitch)
                panel.ItemHeight = _alignedPitch;
        }
        else if (root is not null && !_loggedPanelFallback)
        {
            _loggedPanelFallback = true;
            Log.Info("Media grid panel not projected as ItemsWrapGrid; using measured card widths");
        }
    }

    private void OnCardBringIntoView(UIElement sender, BringIntoViewRequestedEventArgs args)
    {
        // Card focus owns row alignment. Leave the normal reveal in place for header and footer controls.
        if (IndexAtSource(args.TargetElement) is not null) args.Handled = true;
    }

    private void HookScroller()
    {
        if (_scroller is not null || Rail.FindChild<ScrollViewer>(_view) is not { } scroller) return;
        _scroller = scroller;
        _rowScroll = new GridRowScroll(scroller);
        scroller.ViewChanged += (_, _) => ViewChanged?.Invoke();
    }

    private void OnPreviewKeyDown(object sender, KeyRoutedEventArgs e)
    {
        try
        {
            if (e.Handled || Paused?.Invoke() == true || e.OriginalSource is not ContentControl { Content: CardView view }
                || Direction(e.Key) is not { } direction) return;
            var index = _items.IndexOf(view);
            if (index < 0) return;
            e.Handled = true;
            // A direction belongs to the viewer, not an earlier deferred focus request.
            CancelFocus();
            if (direction == GridDirection.Up && index < Slot.VisibleSlots && UpFromTop?.Invoke(index) == true) return;
            var target = CatalogGridNavigation.Move(index, _items.Count, Slot.VisibleSlots, direction);
            if (target != index) FocusAt(target);
        }
        catch (Exception ex)
        {
            e.Handled = true;
            Log.Error("Media grid navigation", ex);
        }
    }

    private void OnGotFocus(object sender, RoutedEventArgs e)
    {
        if (e.OriginalSource is not ContentControl { Content: CardView view } item
            || item.FocusState == FocusState.Unfocused) return;
        ApplyFocus(item, focused: true);
        var index = _items.IndexOf(view);
        if (index < 0) return;
        // GotFocus is posted after Focus() returns. A routed move has already positioned this card.
        if (_realizingFocus is not null && !ReferenceEquals(_realizingFocus, view)) return;
        if (UsesAlignedRows && !ReferenceEquals(_alignedFocus, view)) AlignRow(index, animate: false);
        _alignedFocus = null;
        if (_sectionCells.TryGetValue(view, out var cell)) SetFocusedSection(cell.SectionIndex, cell.ShelfName);
        CardFocused?.Invoke(index, view);
    }

    private void ApplyFocus(ContentControl item, bool focused)
    {
        if (!UsesTokenRows)
        {
            CardFocus.Apply(item, focused);
            return;
        }

        if (item.ContentTemplateRoot is FrameworkElement root) LayoutV2.SetLandingCaptionFocus(root, focused);
        CardFocus.ApplyRingOnly(item, focused);
    }

    private void OnLostFocus(object sender, RoutedEventArgs e)
    {
        if (e.OriginalSource is ContentControl { Content: CardView } item && item.FocusState == FocusState.Unfocused)
            ApplyFocus(item, focused: false);
        if (_focusedSection is not null && IndexAtSource(FocusManager.GetFocusedElement() as DependencyObject) is null)
            SetFocusedSection(null, null);
    }
}
