using System.Collections;
using System.Globalization;
using Bale.Core.Browse;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Controls;

/// <summary>
/// A stationary section header and a horizontal card list. The caller chooses the Skyline list preset and card template.
/// Use the shared browse tile selector when the items include an Explore-All end card.
/// Home's and the library landings' slot rows show their cards in a <see cref="RailView"/> on the Rust rail model instead
/// of the ListView (<see cref="UseModelView"/>); the ListView then stays collapsed and empty, and only carries the rail's
/// configured padding and margins (RailLayout, layout v2) that the view copies.
/// </summary>
public sealed partial class MediaRail : UserControl
{
    private Rail? _navigation;

    private RailSlotLayout? _v2Slots;
    private Style? _v2ItemStyle;
    private IDisposable? _v2Fade;

    private RailView? _view;
    private bool _viewDecided;
    private bool _viewAttached;
    private object? _itemsSource;
    private Visibility _cardsVisibility = Visibility.Visible;
    private RoutedEventHandler? _cardFocused;
    private RoutedEventHandler? _cardBlurred;

    public MediaRail()
    {
        InitializeComponent();
        Cards.GotFocus += (sender, e) => _cardFocused?.Invoke(sender, e);
        Cards.LostFocus += (sender, e) => _cardBlurred?.Invoke(sender, e);
    }

    /// <summary>
    /// Decides once, before the rail's first layout, whether its cards go to a <see cref="RailView"/> on
    /// <paramref name="slots"/> (null: keep the ListView). Later calls return the decision.
    /// </summary>
    internal RailView? UseModelView(RailSlotLayout? slots)
    {
        if (_viewDecided) return _view;
        _viewDecided = true;
        if (slots is null) return null;
        var view = new RailView(slots, () => Cards.Padding)
        {
            ItemTemplateSelector = Cards.ItemTemplateSelector,
            ItemTemplate = Cards.ItemTemplate,
            PlaceholderTemplate = ModelPlaceholderTemplate,
            Margin = Cards.Margin,
        };
        view.GotFocus += (sender, e) => _cardFocused?.Invoke(sender, e);
        view.LostFocus += (sender, e) => _cardBlurred?.Invoke(sender, e);
        // RailLayout (v1) and layout v2 set the list's padding and margins; the view keeps the same row geometry.
        Cards.RegisterPropertyChangedCallback(MarginProperty, (_, _) => view.Margin = Cards.Margin);
        Cards.RegisterPropertyChangedCallback(Control.PaddingProperty, (_, _) => view.InvalidateHeadroom());
        _view = view;
        Cards.ItemsSource = null;
        Cards.Visibility = Visibility.Collapsed;
        ModelHost.Child = view;
        if (_v2Slots is { } configured)
        {
            _v2Fade?.Dispose();
            _v2Fade = EdgeFade.Attach(view, vertical: false);
            view.ConfigureCardPreparation(root => LayoutV2.PrepareCard(root, configured));
        }
        ModelHost.Visibility = _cardsVisibility;
        view.Items = _itemsSource as IList;
        return view;
    }

    /// <summary>V1 geometry from the applied rail and item styles, before the first layout (FR-8).</summary>
    internal RailSlotLayout FixedCardSlots(double canvasWidth)
    {
        var container = new ListViewItem { Style = Cards.ItemContainerStyle };
        return RailSlotLayout.FromFixedCards(canvasWidth, Cards.Padding.Left, Cards.Padding.Right,
            container.Margin.Left + container.Margin.Right, CardWidth, CardHeight);
    }

    /// <summary>The rail view when this rail uses one (<see cref="UseModelView"/>), else null.</summary>
    internal RailView? ModelView => _view;

    /// <summary>The page has wired this rail (its ListView's <see cref="Rail"/>, or its rail view).</summary>
    internal bool IsAttached => _navigation is not null || _viewAttached;

    internal RailView? AttachModel()
    {
        if (_view is not null) _viewAttached = true;
        return _view;
    }

    /// <summary>The card containers shown now (debug layout checks): the rail view's bound views, or the list panel's children.</summary>
    internal IEnumerable<UIElement> CardContainers =>
        _view is { } view ? view.Containers : (IEnumerable<UIElement>?)Cards.ItemsPanelRoot?.Children ?? [];

    internal void UseLayoutV2(RailSlotLayout slots, bool hasHeading = true, LayoutV2Setup? setup = null)
    {
        var firstConfiguration = _v2Slots is null;
        var slotsChanged = _v2Slots != slots;
        var tokens = LayoutV2.Tokens;
        setup?.Remember(this, UseLayoutRoundingProperty);
        setup?.Remember(Cards, UseLayoutRoundingProperty, RailLayout.IsEnabledProperty, RailLayout.CardWidthProperty,
            RailLayout.CardHeightProperty, Control.PaddingProperty, MarginProperty, ItemsControl.ItemContainerStyleProperty);
        if (hasHeading)
        {
            setup?.Remember(Header, MarginProperty, StackPanel.PaddingProperty);
            setup?.Remember(Leading, VisibilityProperty);
        }

        setup?.OnRollback(() => _v2Slots = null);
        _v2Slots = slots;
        UseLayoutRounding = Cards.UseLayoutRounding = false;
        RailLayout.SetIsEnabled(Cards, false);
        CardWidth = slots.CardWidth;
        CardHeight = slots.CardHeight;
        Cards.Padding = new Thickness(slots.SideInset, tokens.FocusReach, slots.TrailingInset, 0);
        Cards.Margin = new Thickness(0);
        if (hasHeading)
        {
            Header.Margin = new Thickness(tokens.ContentLeft, 0, tokens.Platform.Width - tokens.ContentRight, 0);
            HeaderGap = tokens.RowHeaderToViewport;
            Leading.Visibility = Visibility.Collapsed;
            LayoutV2.TextLine(HeaderTitle, tokens.Heading, setup);
        }

        _v2ItemStyle ??= new Style(typeof(ListViewItem))
        {
            BasedOn = Cards.ItemContainerStyle,
        };
        if (firstConfiguration)
        {
            _v2ItemStyle.Setters.Add(new Setter(MarginProperty, new Thickness(0, 0, slots.Gap, 0)));
            // ui-spec §2.3 rule 4: one fixed mask over the row, opaque between the safe lines and linear to 0 at both screen edges.
            _v2Fade = EdgeFade.Attach(_view is null ? Cards : _view, vertical: false);
            setup?.OnRollback(() =>
            {
                Cards.ContainerContentChanging -= PrepareV2Container;
                _v2Fade?.Dispose();
                _v2Fade = null;
                _v2ItemStyle = null;
            });
            Cards.ContainerContentChanging += PrepareV2Container;
        }
        Cards.ItemContainerStyle = _v2ItemStyle;
        if (slotsChanged && _view is { } view)
            view.ConfigureCardPreparation(root => LayoutV2.PrepareCard(root, slots));

        // A deferred Home row can attach after the first containers were prepared by XAML.
        for (var i = 0; i < Cards.Items.Count; i++)
        {
            if (Cards.ContainerFromIndex(i) is ContentControl { ContentTemplateRoot: FrameworkElement root })
                LayoutV2.PrepareCard(root, slots);
        }
    }

    private void PrepareV2Container(ListViewBase sender, ContainerContentChangingEventArgs args)
    {
        if (args.InRecycleQueue || _v2Slots is not { } slots) return;
        if (args.ItemContainer.ContentTemplateRoot is FrameworkElement root)
            LayoutV2.PrepareCard(root, slots);
        else if (args.Phase == 0)
            args.RegisterUpdateCallback(PrepareV2Container);
    }

    internal ListView List => Cards;

    internal void SetLayoutV2ItemCount(int itemCount)
    {
        if (_v2Slots is not { } slots) return;
        var showCount = itemCount > slots.VisibleSlots;
        HeaderCount.Visibility = showCount ? Visibility.Visible : Visibility.Collapsed;
        HeaderLine.HorizontalAlignment = showCount ? HorizontalAlignment.Left : HorizontalAlignment.Stretch;
        if (!showCount) return;

        var tokens = LayoutV2.Tokens;
        LayoutV2.TextLine(HeaderCount, tokens.Body);
        HeaderCount.Margin = new Thickness(tokens.GapSmall, 0, 0, 0);
        HeaderCount.Text = itemCount.ToString(CultureInfo.CurrentCulture);
    }

    // Home attaches only when a row has cards. Loaded and deferred realization can both reach this control.
    internal Rail Attach()
    {
        if (_navigation is { } navigation) return navigation;
        _navigation = Rail.Attach(Cards);
        Cards.Tag = _navigation;
        return _navigation;
    }

    public string? Title
    {
        get => HeaderTitle.Text;
        set
        {
            HeaderTitle.Text = value ?? string.Empty;
            Header.Visibility = string.IsNullOrEmpty(value) ? Visibility.Collapsed : Visibility.Visible;
        }
    }

    public string? Eyebrow
    {
        get => HeaderEyebrow.Text;
        set
        {
            HeaderEyebrow.Text = value?.ToUpper() ?? string.Empty;
            HeaderEyebrow.Visibility = string.IsNullOrEmpty(value) ? Visibility.Collapsed : Visibility.Visible;
        }
    }

    public Style TitleStyle { get => HeaderTitle.Style; set => HeaderTitle.Style = value; }
    public Style HeaderLayoutStyle { get => Header.Style; set => Header.Style = value; }
    public double HeaderOpacity { get => Header.Opacity; set => Header.Opacity = value; }
    public double HeaderGap
    {
        get => Header.Padding.Bottom;
        set => Header.Padding = new Thickness(0, 0, 0, value);
    }

    public UIElement? LeadingContent { get => Leading.Child; set => Leading.Child = value; }
    public UIElement? EmptyContent { get => Empty.Child; set => Empty.Child = value; }
    public Style ListStyle { get => Cards.Style; set => Cards.Style = value; }
    public DataTemplate? ModelPlaceholderTemplate { get; set; }
    public DataTemplate ItemTemplate { get => Cards.ItemTemplate; set => Cards.ItemTemplate = value; }

    public DataTemplateSelector ItemTemplateSelector
    {
        get => Cards.ItemTemplateSelector;
        set
        {
            Cards.ItemTemplateSelector = value;
            _view?.ItemTemplateSelector = value;
        }
    }

    public object? ItemsSource
    {
        get => _view is null ? Cards.ItemsSource : _itemsSource;
        set
        {
            _itemsSource = value;
            if (_view is null) Cards.ItemsSource = value;
            else _view.Items = value as IList;
        }
    }

    public Visibility CardsVisibility
    {
        get => _cardsVisibility;
        set
        {
            _cardsVisibility = value;
            if (_view is null) Cards.Visibility = value;
            else ModelHost.Visibility = value;
        }
    }
    public double CardWidth { get => RailLayout.GetCardWidth(Cards); set => RailLayout.SetCardWidth(Cards, value); }
    public double CardHeight { get => RailLayout.GetCardHeight(Cards); set => RailLayout.SetCardHeight(Cards, value); }

    public event ItemClickEventHandler CardClick { add => Cards.ItemClick += value; remove => Cards.ItemClick -= value; }
    /// <summary>A card took focus; the sender is the ListView, or the rail view on the rail model.</summary>
    public event RoutedEventHandler CardFocused { add => _cardFocused += value; remove => _cardFocused -= value; }
    public event RoutedEventHandler CardBlurred { add => _cardBlurred += value; remove => _cardBlurred -= value; }
}
