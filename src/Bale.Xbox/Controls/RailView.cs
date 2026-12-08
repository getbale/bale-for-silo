using System.Collections;
using System.Collections.Specialized;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Xbox.Services;
using Windows.Foundation;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Animation;

namespace Bale.Xbox.Controls;

/// <summary>
/// A card row drawn from the Rust rail model (ui-spec §2.3 rule 7; docs/rust-port.md "Rail model (phase 2)"), in place of
/// the stock ListView: every position comes from <see cref="RailModel"/> (card i at <c>X(i) − offset</c>, the exact extent),
/// never from XAML layout. A fixed pool of <see cref="RailItem"/> views shows the cards around the offset and is rebound as
/// the row moves (<see cref="RailRealization"/>); the card to focus is bound before focus moves to it; the row's offset is
/// one transform the view sets or animates itself, so nothing moves the row without input.
/// <para>Left/Right: <see cref="RailModel.Step"/> with the held-key pacing of <see cref="RailScrollState"/> (a held key moves
/// one card per scroll animation); the ends stop. Up/Down belong to the page. The model is time-free: animation and pacing
/// live here. Layout numbers are cached after each model change, so nothing calls native code per frame.</para>
/// <para>Tree: this control → a Grid (the edge fade clips it) → <see cref="RailViewport"/> (clips to the row, captured by the
/// fade) → <see cref="RailStrip"/> (the cards, moved by one TranslateTransform).</para>
/// </summary>
public sealed partial class RailView : UserControl
{
    /// <summary>
    /// One card step's scroll: the platform ChangeView animation the stock rail used has no public duration; this is
    /// RailScrollState's stand-in pace for it, with a decelerating curve.
    /// </summary>
    internal static readonly TimeSpan ScrollDuration = TimeSpan.FromMilliseconds(RailScrollState.DefaultPaceMs);

    private readonly RailSlotLayout _layout;
    private readonly Func<Thickness> _padding;
    private readonly RailViewport _viewport;
    private readonly RailStrip _strip;
    private readonly TranslateTransform _translate = new();
    private readonly List<RailItem> _pool = new();
    private readonly RailScrollState _scroll = new();
    private RailModel? _model;
    private IList? _items;
    private INotifyCollectionChanged? _observed;
    private DataTemplateSelector? _selector;
    private DataTemplate? _template;
    private Action<FrameworkElement>? _prepareCard;
    private TranslateTransform? _animationRebase;
    private bool _hasFocus;

    // The model's numbers after its last change (RailModel reads them natively on every get).
    private int _count;
    private int _focus;
    private double _offset;
    private double _maxOffset;
    private double _extent;
    private double _pitch;
    private double _sideInset;

    // The strip's own position: where it rests, or the animation it runs (its value is computed, never read back).
    private double _shown;
    private Storyboard? _storyboard;
    private int _animation;
    private double _animationFrom;
    private double _animationTo;
    private long _animationStart;

    /// <param name="layout">The row's slot layout (the model's input).</param>
    /// <param name="padding">The rail padding the stock list would have: its top and bottom are the focus headroom above and
    /// below the cards (MediaRail's configured ListView, RailLayout / layout v2), so the row keeps its exact height.</param>
    internal RailView(RailSlotLayout layout, Func<Thickness> padding)
    {
        _layout = layout;
        _padding = padding;
        Name = "Cards";
        IsTabStop = false;
        HorizontalContentAlignment = HorizontalAlignment.Stretch;
        VerticalContentAlignment = VerticalAlignment.Top;
        _strip = new RailStrip(this) { RenderTransform = _translate };
        _viewport = new RailViewport(this, _strip);
        var fadeRoot = new Grid();
        fadeRoot.Children.Add(_viewport);
        Content = fadeRoot;
        _model = new RailModel(layout, 0, exploreAll: false);
        Refresh();
        PreviewKeyDown += OnPreviewKeyDown;
        GettingFocus += OnGettingFocus;
        GotFocus += OnGotFocus;
        LostFocus += OnLostFocus;
        Unloaded += (_, _) =>
        {
            FinishAnimation();
            _hasFocus = false;
        };
    }

    internal RailSlotLayout Layout => _layout;

    /// <summary>The row's cards (an ObservableCollection: refreshes rebind the pool), or null to show nothing.</summary>
    internal IList? Items
    {
        get => _items;
        set
        {
            if (ReferenceEquals(_items, value)) return;
            if (_observed is not null) _observed.CollectionChanged -= OnItemsChanged;
            _items = value;
            _observed = value as INotifyCollectionChanged;
            if (_observed is not null) _observed.CollectionChanged += OnItemsChanged;
            ItemsChanged();
        }
    }

    internal DataTemplateSelector? ItemTemplateSelector
    {
        get => _selector;
        set
        {
            _selector = value;
            foreach (var view in _pool) view.ContentTemplateSelector = value;
        }
    }

    internal DataTemplate? ItemTemplate
    {
        get => _template;
        set
        {
            _template = value;
            foreach (var view in _pool) view.ContentTemplate = value;
        }
    }

    // Episode skeletons occupy slots in the strip while staying outside the focus zone.
    internal DataTemplate? PlaceholderTemplate { get; set; }

    internal static object Placeholder { get; } = new();

    internal IEnumerable<object> Cards => _items?.Cast<object>() ?? [];

    internal object? CardAt(int index) => index >= 0 && index < _count ? _items?[index] : null;

    internal Action<object>? ReleaseUnboundCard { get; set; }

    internal event Action? Entered;

    /// <summary>
    /// Change an episode window without moving its surviving anchor (PM-Series-6, FR-11). Rebase both ends
    /// of a running scroll so a response arriving during a key step does not finish the animation early.
    /// </summary>
    internal void ReplaceWindow(IList items, object? anchor)
    {
        var oldIndex = IndexOf(anchor);
        var newIndex = anchor is null ? -1 : items.IndexOf(anchor);
        if (_model is null || oldIndex < 0 || newIndex < 0)
        {
            Items = items;
            return;
        }
        var slot = RailRealization.SlotOf(oldIndex, _offset, _pitch);
        _items = items; // Episode windows are immutable lists, published in one operation.
        _model.SetCount(items.Count, exploreAll: false);
        _model.FocusAt(newIndex, slot);
        var delta = EpisodeSeasonWindow.OffsetDelta(oldIndex, newIndex, _pitch);
        var canRebase = _storyboard is not null && Math.Abs(_model.Offset - (_offset + delta)) < 0.001;
        RemapViews();
        if (!canRebase)
        {
            PlaceModelOffset();
            return;
        }

        if (delta != 0)
        {
            if (_animationRebase is null)
            {
                _animationRebase = new TranslateTransform();
                var group = new TransformGroup();
                group.Children.Add(_translate);
                group.Children.Add(_animationRebase);
                _strip.RenderTransform = group;
            }
            _animationRebase.X -= delta;
            _animationFrom += delta;
            _animationTo += delta;
            _shown += delta;
        }
        Refresh();
        Realize(VisualOffset(), _offset, _focus, FocusedIndex());
        OffsetChanged?.Invoke();
    }

    /// <summary>Prepares current and future card templates with the row's layout v2 geometry.</summary>
    internal void ConfigureCardPreparation(Action<FrameworkElement> prepareCard)
    {
        _prepareCard = prepareCard;
        // A landing rail may have bound its first window before layout v2 was configured.
        foreach (var view in _pool)
        {
            if (view.Index < 0 || ReferenceEquals(view.Content, Placeholder)) continue;
            view.NeedsPrepare = true;
            MeasureCard(view);
        }
        _strip.InvalidateMeasure();
    }

    /// <summary>While true, focus entering the row from outside is not redirected to <see cref="Remembered"/> (Home's focus memory routes it).</summary>
    internal Func<bool>? SuppressEntryRedirect { get; set; }

    /// <summary>The item focus last sat on; where focus returns when it enters the row from outside.</summary>
    internal object? Remembered { get; set; }

    /// <summary>A card took focus: its view and its item.</summary>
    internal event Action<ContentControl, object>? ItemFocused;

    /// <summary>A card was pressed (A, Enter, Space, or a tap) and no one else handled the press (the card menu takes media cards).</summary>
    internal event Action<object>? ItemInvoked;

    /// <summary>The row's offset (its destination) changed: the artwork window moves with it.</summary>
    internal event Action? OffsetChanged;

    /// <summary>Left (-1) or Right (+1) was pressed at that end of the row; focus stays put.</summary>
    internal event Action<int>? EdgeReached;

    /// <summary>The whole-slot offset the row stands at, or is animating to.</summary>
    internal double Offset => _offset;

    internal int Count => _count;

    /// <summary>The model's windows at the row's offset (destination of a running animation).</summary>
    internal RailWindows RowWindows => _model?.Windows() ?? default;

    /// <summary>The views showing a card now, left to right.</summary>
    internal IEnumerable<ContentControl> Containers => _pool.Where(view => view.Index >= 0).OrderBy(view => view.Index);

    internal int IndexOf(object? item) => item is null || _items is null ? -1 : _items.IndexOf(item);

    /// <summary>The view showing <paramref name="item"/> now, or null when it is not bound.</summary>
    internal ContentControl? ContainerFor(object? item) =>
        item is null ? null : _pool.FirstOrDefault(view => view.Index >= 0 && ReferenceEquals(view.Content, item));

    internal object? ItemAtSource(DependencyObject? source) => ViewOf(source) is { Index: >= 0 } view ? view.Content : null;

    internal int? IndexAtSource(DependencyObject? source) => ViewOf(source) is { Index: >= 0 } view ? view.Index : null;

    /// <summary>
    /// Focus <paramref name="item"/> (null: the first card in a visible slot), scrolling the least that shows it, which keeps
    /// the row where it stands when the card is in view (Up/Down into a row, a return to a remembered card). The card is
    /// bound before focus moves to it; <paramref name="animate"/> slides the row, else it is placed.
    /// </summary>
    internal bool FocusItem(object? item, FocusState state, bool animate = false)
    {
        if (_model is null || _count == 0) return false;
        var index = item is null ? Math.Clamp((int)Math.Round(_offset / _pitch), 0, _count - 1) : IndexOf(item);
        if (index < 0 || ReferenceEquals(CardAt(index), Placeholder)) return false;
        var keep = FocusedIndex();
        _model.FocusIndex(index);
        return Move(index, keep, state, animate);
    }

    /// <summary>Focus a resolved focus-memory position (§6.7 rule 4): its offset is placed at once, then the card is bound and focused.</summary>
    internal bool FocusAt(FocusMemoryPosition position, FocusState state)
    {
        if (_model is null || _count == 0) return false;
        var keep = FocusedIndex();
        _model.FocusAt(position);
        return Move(_model.Focus, keep, state, animate: false);
    }

    /// <summary>
    /// A move the focus router resolved (Home's map): <paramref name="horizontal"/> steps keep the held-key pacing; the row
    /// scrolls the least that shows the card, as a Left/Right step does.
    /// </summary>
    internal bool RouteTo(int index, int horizontal, bool repeat)
    {
        if (_model is null || index < 0 || index >= _count || ReferenceEquals(CardAt(index), Placeholder)) return false;
        if (horizontal != 0 && !PrepareStep(horizontal, repeat)) return true;
        var keep = FocusedIndex();
        if (keep >= 0) SyncFocus(keep);
        _model.FocusIndex(index);
        return Move(index, keep, FocusState.Keyboard, animate: true);
    }

    /// <summary>Puts the row at a resolved focus-memory position without focusing it (a row the return does not focus).</summary>
    internal void PlaceAt(FocusMemoryPosition position)
    {
        if (_model is null) return;
        _model.FocusAt(position);
        PlaceModelOffset();
    }

    /// <summary>
    /// Puts the row back on an offset saved when the page left: exactly that offset while the
    /// remembered card shows there (RailSlotLayout.RestoreOffset), else the nearest that shows it. No waits: the extent is exact.
    /// </summary>
    internal void PlaceSaved(double savedOffset, object? remembered)
    {
        if (_model is null) return;
        var index = IndexOf(remembered);
        var offset = _layout.RestoreOffset(savedOffset, index, _count, _maxOffset, force: true) ?? _layout.SnapOffset(_count, savedOffset);
        var focus = index >= 0 ? index : Math.Clamp((int)Math.Round(offset / _pitch), 0, Math.Max(0, _count - 1));
        _model.FocusAt(focus, RailRealization.SlotOf(focus, offset, _pitch));
        PlaceModelOffset();
    }

    /// <summary>Gates a horizontal step like Rail.PrepareHorizontalStep: a held key waits for the running scroll (RailScrollState).</summary>
    internal bool PrepareStep(int step, bool wasKeyDown)
    {
        var now = Environment.TickCount64;
        if (_scroll.ShouldDrop(step, wasKeyDown, now)) return false;
        _scroll.Stepped(now, wasKeyDown);
        return true;
    }

    /// <summary>Stops a running scroll on its destination (a page switching modes or leaving).</summary>
    internal void Settle() => FinishAnimation();

    /// <summary>Drops the cards and the model (the page's tree is being released); the view shows nothing afterwards.</summary>
    internal void Release()
    {
        FinishAnimation();
        Items = null;
        foreach (var view in _pool)
        {
            view.Index = -1;
            view.Content = null;
            view.Visibility = Visibility.Collapsed;
            view.IsTabStop = false;
        }
        Remembered = null;
        _model?.Dispose();
        _model = null;
    }

    private void OnItemsChanged(object? sender, NotifyCollectionChangedEventArgs e)
    {
        try { ItemsChanged(); }
        catch (Exception ex) { Log.Error("Rail view items", ex); }
    }

    /// <summary>
    /// The cards changed (first fill, a quiet refresh, a card moved to the front): the model's count follows (focus clamps,
    /// the offset snaps into range and keeps focus shown), each view keeps its card where that card still is, and the pool
    /// is rebound around the offset. The page re-focuses by identity afterwards where it needs to.
    /// </summary>
    private void ItemsChanged()
    {
        if (_model is null) return;
        var count = _items?.Count ?? 0;
        var explore = count > 0 && _items![count - 1] is Views.ExploreAllView;
        _model.SetCount(explore ? count - 1 : count, explore);
        RemapViews();
        PlaceModelOffset();
    }

    private void RemapViews()
    {
        foreach (var view in _pool)
        {
            if (view.Index < 0) continue;
            // There can be several skeletons with the same sentinel. Rebind those by slot, not identity.
            if (ReferenceEquals(view.Content, Placeholder))
            {
                Unbind(view);
                continue;
            }
            view.Index = _items is null || view.Content is null ? -1 : _items.IndexOf(view.Content);
            if (view.Index < 0) Unbind(view);
        }
    }

    private void PlaceModelOffset()
    {
        if (_model is null) return;
        Refresh();
        Realize(_offset, _offset, _focus, FocusedIndex());
        Place(_offset);
        OffsetChanged?.Invoke();
    }

    /// <summary>Binds the move's views, focuses <paramref name="index"/>'s view, then animates or places the row.</summary>
    private bool Move(int index, int keep, FocusState state, bool animate)
    {
        var from = VisualOffset();
        Refresh();
        Realize(from, _offset, index, keep);
        var view = _pool.FirstOrDefault(candidate => candidate.Index == index);
        var focused = view is not null && (Rail.HasFocusWithin(view) || view.Focus(state));
        if (animate) AnimateTo(_offset);
        else Place(_offset);
        OffsetChanged?.Invoke();
        return focused;
    }

    /// <summary>The model's focus follows a card that took focus another way (the focus engine, the page) at the row's offset.</summary>
    private void SyncFocus(int index)
    {
        if (_model is null || index < 0 || index >= _count || index == _focus) return;
        var slot = RailRealization.SlotOf(index, _offset, _pitch);
        if (slot >= 0 && slot < _layout.VisibleSlots) _model.FocusAt(index, slot);
        else _model.FocusIndex(index);
        Refresh();
    }

    private void Refresh()
    {
        if (_model is null) return;
        _count = _model.Count;
        _focus = _model.Focus;
        _offset = _model.Offset;
        _maxOffset = _model.MaxOffset;
        _extent = _model.Extent;
        _pitch = _model.Pitch;
        _sideInset = _model.X(0);
        var pool = _model.PoolSize;
        while (_pool.Count < pool)
        {
            var view = new RailItem(this) { ContentTemplateSelector = _selector, ContentTemplate = _template };
            _pool.Add(view);
            _strip.Children.Add(view);
        }
        _strip.InvalidateMeasure();
    }

    /// <summary>Rebinds the pool for a move from <paramref name="from"/> to <paramref name="to"/> (RailRealization).</summary>
    private void Realize(double from, double to, int focus, int keep)
    {
        if (_model is null) return;
        if (_items is null || _count == 0)
        {
            foreach (var view in _pool) Unbind(view);
            return;
        }
        var range = RailRealization.Range(_model.Windows(from), _model.Windows(to), focus, keep, _pool.Count, _count);
        var next = RailRealization.Assign(_pool.Select(view => view.Index).ToArray(), range);
        for (var i = 0; i < _pool.Count; i++)
        {
            var view = _pool[i];
            if (next[i] < 0)
            {
                Unbind(view);
                continue;
            }
            var item = _items[next[i]];
            if (view.Index == next[i] && ReferenceEquals(view.Content, item) && view.Visibility == Visibility.Visible) continue;
            Bind(view, next[i], item);
        }
        _strip.InvalidateArrange();
    }

    private void Bind(RailItem view, int index, object? item)
    {
        view.Index = index;
        var placeholder = ReferenceEquals(item, Placeholder);
        if (!ReferenceEquals(view.Content, item))
        {
            CardCaptionScroll.Stop(view);
            if (view.Content is { } previous) ReleaseUnboundCard?.Invoke(previous);
            if (PlaceholderTemplate is not null)
            {
                view.Content = null;
                view.ContentTemplate = placeholder ? PlaceholderTemplate : _template;
            }
            view.Content = item;
        }
        view.Visibility = Visibility.Visible;
        view.IsTabStop = !placeholder;
        view.IsHitTestVisible = !placeholder;
        // Builds the card's template now (focus may move to it before the next layout pass); the strip measures the same way.
        view.HorizontalContentAlignment = placeholder ? HorizontalAlignment.Stretch : HorizontalAlignment.Left;
        view.Width = placeholder ? _layout.CardWidth : double.NaN;
        view.Height = placeholder ? _layout.CardHeight : double.NaN;
        view.NeedsPrepare = !placeholder && _prepareCard is not null;
        MeasureCard(view);
    }

    /// <summary>Measures the card, applying layout v2 as soon as the bound card's template exists.</summary>
    internal void MeasureCard(RailItem view)
    {
        view.Measure(RailStrip.Unbounded);
        if (!view.NeedsPrepare || _prepareCard is not { } prepare || view.ContentTemplateRoot is not FrameworkElement root) return;
        view.NeedsPrepare = false;
        prepare(root);
        // A focus event can precede the completed template. Reapply the landing card state to the prepared root.
        if (CardFocus.IsLandingRailCard(view))
            CardFocus.ApplyRingOnly(view, Rail.HasFocusWithin(view));
        // The caption line height and ring margins changed. The strip needs the prepared DesiredSize.
        view.Measure(RailStrip.Unbounded);
    }

    /// <summary>The view leaves the row. Its card stays set (no template churn when it is bound again) until the tree is released.</summary>
    private void Unbind(RailItem view)
    {
        view.Index = -1;
        view.NeedsPrepare = false;
        if (view.Visibility == Visibility.Collapsed) return;
        CardCaptionScroll.Stop(view);
        if (ReleaseUnboundCard is { } release && view.Content is { } item)
        {
            release(item);
            view.Content = null;
        }
        view.IsTabStop = false;
        view.Visibility = Visibility.Collapsed;
    }

    private int FocusedIndex() => ViewOf(FocusManager.GetFocusedElement() as DependencyObject)?.Index ?? -1;

    /// <summary>The card's left edge in the strip (RailModel.X, from the cached inset and pitch).</summary>
    internal double X(int index) => _sideInset + index * _pitch;

    internal double Extent => _extent;

    internal Thickness Headroom => _padding();

    /// <summary>The configured padding changed (RailLayout, layout v2): measure the row again.</summary>
    internal void InvalidateHeadroom() => _viewport.InvalidateMeasure();

    // ---- Offset: placed or animated, never read back from XAML. ----

    /// <summary>Where the strip is now: at rest, or the running animation's value at this moment (its curve is known).</summary>
    private double VisualOffset()
    {
        if (_storyboard is null) return _shown;
        var progress = Math.Clamp((Environment.TickCount64 - _animationStart) / ScrollDuration.TotalMilliseconds, 0, 1);
        return _animationFrom + (_animationTo - _animationFrom) * (1 - Math.Pow(1 - progress, 3));
    }

    private void Place(double offset)
    {
        StopStoryboard();
        _scroll.Reset();
        _shown = offset;
        _translate.X = -offset;
    }

    private void AnimateTo(double target)
    {
        var now = Environment.TickCount64;
        var from = VisualOffset();
        StopStoryboard();
        if (_scroll.Begin(from, target, _maxOffset, now) is not { } to)
        {
            _scroll.Reset();
            _shown = target;
            _translate.X = -target;
            return;
        }

        _shown = from;
        _translate.X = -from;
        var animation = new DoubleAnimation
        {
            From = -from,
            To = -to,
            Duration = new Duration(ScrollDuration),
            EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut },
        };
        Storyboard.SetTarget(animation, _translate);
        Storyboard.SetTargetProperty(animation, "X");
        var board = new Storyboard();
        board.Children.Add(animation);
        var generation = ++_animation;
        board.Completed += (_, _) =>
        {
            if (generation == _animation) FinishAnimation();
        };
        _storyboard = board;
        _animationFrom = from;
        _animationTo = to;
        _animationStart = now;
        board.Begin();
    }

    private void FinishAnimation()
    {
        if (_storyboard is null) return;
        var to = _animationTo;
        StopStoryboard();
        _shown = to;
        _translate.X = -to;
        _scroll.ViewChanged(isIntermediate: false, Environment.TickCount64);
        // The cards the start of the slide still needed are free again: keep the destination's edges and one ahead bound.
        if (_model is not null) Realize(to, to, _focus, FocusedIndex());
    }

    private void StopStoryboard()
    {
        if (_storyboard is not { } board) return;
        var at = VisualOffset();
        _storyboard = null;
        _animation++;
        if (_animationRebase is not null) _animationRebase.X = 0;
        // Hold the value the animation reached as the base value before stopping it, so nothing jumps.
        _translate.X = -at;
        _shown = at;
        board.Stop();
    }

    // ---- Input and focus. ----

    private void OnPreviewKeyDown(object sender, KeyRoutedEventArgs e)
    {
        try
        {
            var step = e.Key switch
            {
                VirtualKey.Left or VirtualKey.GamepadDPadLeft or VirtualKey.GamepadLeftThumbstickLeft => -1,
                VirtualKey.Right or VirtualKey.GamepadDPadRight or VirtualKey.GamepadLeftThumbstickRight => 1,
                _ => 0,
            };
            if (step == 0 || ViewOf(e.OriginalSource as DependencyObject) is not { Index: >= 0 } view || _model is null) return;
            // Left/Right never leave the row, and the focus engine never makes a geometric move inside it.
            e.Handled = true;
            if (!PrepareStep(step, e.KeyStatus.WasKeyDown)) return;
            SyncFocus(view.Index);
            if (ReferenceEquals(CardAt(view.Index + step), Placeholder)) return;
            var result = _model.Step(step);
            if (!result.Moved)
            {
                EdgeReached?.Invoke(step);
                return;
            }
            Move(result.Index, view.Index, FocusState.Keyboard, animate: true);
        }
        catch (Exception ex)
        {
            e.Handled = true;
            Log.Error("Rail view step", ex);
        }
    }

    private void OnGettingFocus(UIElement sender, GettingFocusEventArgs args)
    {
        // Runs inside the focus engine: nothing here may throw.
        try
        {
            if (SuppressEntryRedirect?.Invoke() == true || IsInside(args.OldFocusedElement) || !IsInside(args.NewFocusedElement)
                || ContainerFor(Remembered) is not { } target || ReferenceEquals(target, args.NewFocusedElement)) return;
            args.TrySetNewFocusedElement(target);
        }
        catch (Exception ex)
        {
            Log.Error("Rail view entry focus", ex);
        }
    }

    private void OnGotFocus(object sender, RoutedEventArgs e)
    {
        try
        {
            if (ViewOf(e.OriginalSource as DependencyObject) is not { Index: >= 0, Content: { } item } view) return;
            var entered = !_hasFocus;
            _hasFocus = true;
            Remembered = item;
            if (view.Index != _focus && _model is not null)
            {
                // Focus came another way (the focus engine, a page restore): keep the row on its slot grid with the card shown.
                var slot = RailRealization.SlotOf(view.Index, _offset, _pitch);
                if (slot >= 0 && slot < _layout.VisibleSlots) SyncFocus(view.Index);
                else
                {
                    _model.FocusIndex(view.Index);
                    var from = VisualOffset();
                    Refresh();
                    Realize(from, _offset, view.Index, -1);
                    AnimateTo(_offset);
                    OffsetChanged?.Invoke();
                }
            }
            if (entered) Entered?.Invoke();
            ItemFocused?.Invoke(view, item);
        }
        catch (Exception ex)
        {
            Log.Error("Rail view focus", ex);
        }
    }

    private void OnLostFocus(object sender, RoutedEventArgs e) =>
        _hasFocus = IsInside(FocusManager.GetFocusedElement() as DependencyObject);

    internal void Invoke(RailItem view)
    {
        if (view.Index >= 0 && view.Content is { } item) ItemInvoked?.Invoke(item);
    }

    /// <summary>The pool view holding <paramref name="element"/>.</summary>
    private RailItem? ViewOf(DependencyObject? element)
    {
        for (var node = element; node is not null; node = VisualTreeHelper.GetParent(node))
        {
            if (node is RailItem view && ReferenceEquals(view.Owner, this)) return view;
            if (ReferenceEquals(node, this)) return null;
        }
        return null;
    }

    private bool IsInside(DependencyObject? element)
    {
        for (var node = element; node is not null; node = VisualTreeHelper.GetParent(node))
            if (ReferenceEquals(node, this)) return true;
        return false;
    }

    /// <summary>The rail view holding <paramref name="element"/>, if any (debug readouts).</summary>
    internal static RailView? Of(DependencyObject? element)
    {
        for (var node = element; node is not null; node = VisualTreeHelper.GetParent(node))
            if (node is RailView view) return view;
        return null;
    }

#if DEBUG_SERVER
    /// <summary>Where the strip shows now (bale-debug.sh scroll-row): the model's offset, or where scroll-row parked it.</summary>
    internal double DebugShownOffset => VisualOffset();

    internal double DebugMaxOffset => _maxOffset;

    internal double DebugPitch => _pitch;

    /// <summary>
    /// bale-debug.sh scroll-row: shows the strip at <paramref name="offset"/> (off the card grid on purpose) without moving the
    /// model, binding the cards that offset shows. Focus stays; the next step slides from here to the model's offset.
    /// </summary>
    internal void DebugPark(double offset)
    {
        if (_model is null) return;
        StopStoryboard();
        _scroll.Reset();
        Realize(_shown, offset, _focus, FocusedIndex());
        _shown = offset;
        _translate.X = -offset;
    }

    /// <summary>Names the row in navlog "rail" lines (Home and library rows: their row number).</summary>
    internal string DebugName { get; set; } = "rail";

    private string? _debugLastNote;

    /// <summary>The model's numbers (epx) for navlog "rail" lines: never a title, id or URL.</summary>
    internal string DebugState()
    {
        var bound = _pool.Where(view => view.Index >= 0).Select(view => view.Index).ToArray();
        var realized = bound.Length == 0 ? "-" : $"{bound.Min()}-{bound.Max()}";
        return $"items={_count} offset={Rail.Epx(_offset)} shown={Rail.Epx(VisualOffset())} extent={Rail.Epx(_extent)}"
            + $" max={Rail.Epx(_maxOffset)} focus={_focus} pool={_pool.Count} realized={realized} bound={bound.Length}"
            + $"{(_storyboard is not null ? " animating" : string.Empty)} kind=model";
    }

    /// <summary>A step of this row with its model numbers (navlog "rail" and the log), once per distinct line.</summary>
    internal void DebugNote(string step, string detail)
    {
        var line = $"{DebugName} {step}{(detail.Length > 0 ? " " + detail : string.Empty)} {DebugState()}";
        if (line == _debugLastNote) return;
        _debugLastNote = line;
        DebugNavigationHistory.Shared.Add("rail", line);
        Log.Info("Rail: " + line);
    }
#endif
}

/// <summary>Clips the row to its own box (the stock ScrollViewer's viewport) and stacks the focus headroom around the strip.</summary>
public sealed partial class RailViewport : Panel
{
    private readonly RailView _owner;
    private readonly RailStrip _strip;
    private Size _clipped;

    internal RailViewport(RailView owner, RailStrip strip)
    {
        _owner = owner;
        _strip = strip;
        Children.Add(strip);
    }

    protected override Size MeasureOverride(Size availableSize)
    {
        var headroom = _owner.Headroom;
        _strip.Measure(RailStrip.Unbounded);
        var width = double.IsInfinity(availableSize.Width) ? _owner.Layout.CanvasWidth : availableSize.Width;
        return new Size(width, headroom.Top + _strip.DesiredSize.Height + headroom.Bottom);
    }

    protected override Size ArrangeOverride(Size finalSize)
    {
        var headroom = _owner.Headroom;
        _strip.Arrange(new Rect(0, headroom.Top, Math.Max(_strip.DesiredSize.Width, finalSize.Width), _strip.DesiredSize.Height));
        if (_clipped != finalSize)
        {
            _clipped = finalSize;
            Clip = new RectangleGeometry { Rect = new Rect(0, 0, finalSize.Width, finalSize.Height) };
        }
        return finalSize;
    }
}

/// <summary>The cards at <c>X(i)</c> along the row's exact extent; the view moves it by its RenderTransform only.</summary>
public sealed partial class RailStrip : Panel
{
    internal static readonly Size Unbounded = new(double.PositiveInfinity, double.PositiveInfinity);
    private readonly RailView _owner;

    internal RailStrip(RailView owner) => _owner = owner;

    protected override Size MeasureOverride(Size availableSize)
    {
        double height = 0;
        foreach (var child in Children)
        {
            if (child is RailItem { Index: >= 0 } view) _owner.MeasureCard(view);
            else child.Measure(Unbounded);
            if (child.Visibility == Visibility.Visible) height = Math.Max(height, child.DesiredSize.Height);
        }
        return new Size(_owner.Extent, height);
    }

    protected override Size ArrangeOverride(Size finalSize)
    {
        foreach (var child in Children)
        {
            if (child is RailItem { Index: >= 0 } view)
                view.Arrange(new Rect(_owner.X(view.Index), 0, view.DesiredSize.Width, view.DesiredSize.Height));
            else
                child.Arrange(new Rect(0, 0, 0, 0));
        }
        return finalSize;
    }
}

/// <summary>
/// One pooled card view (the stock list's item container): the card's DataTemplate from the row's selector, focusable,
/// no system focus visual (the card template draws focus, CardFocus). Presses no one else handled raise ItemInvoked on
/// release, like a Button; media cards' presses are the card menu's (CardMenuHost).
/// </summary>
public sealed partial class RailItem : ContentControl
{
    private VirtualKey? _pressed;

    internal RailItem(RailView owner)
    {
        Owner = owner;
        IsTabStop = false;
        Visibility = Visibility.Collapsed;
        UseSystemFocusVisuals = false;
        Padding = new Thickness(0);
        MinWidth = 0;
        MinHeight = 0;
        HorizontalContentAlignment = HorizontalAlignment.Left;
        VerticalContentAlignment = VerticalAlignment.Top;
        Background = null;
        KeyDown += OnKeyDown;
        KeyUp += OnKeyUp;
        LostFocus += (_, _) => _pressed = null;
        Tapped += (_, e) =>
        {
            e.Handled = true;
            Owner.Invoke(this);
        };
    }

    internal RailView Owner { get; }

    /// <summary>The item index this view shows, or −1 while it is free (collapsed).</summary>
    internal int Index { get; set; } = -1;

    /// <summary>Bound to a card whose template has not been prepared yet (RailView.Prepare).</summary>
    internal bool NeedsPrepare { get; set; }

    private void OnKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key is not (VirtualKey.GamepadA or VirtualKey.Enter or VirtualKey.Space)) return;
        e.Handled = true;
        if (!e.KeyStatus.WasKeyDown) _pressed = e.Key;
    }

    private void OnKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (_pressed != e.Key) return;
        e.Handled = true;
        _pressed = null;
        try { Owner.Invoke(this); }
        catch (Exception ex) { Log.Error("Rail view press", ex); }
    }
}
