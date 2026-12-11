using Bale.Core.Browse;
using Bale.Core.Text;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Controls;

/// <summary>TvLibraryBrowseControls.kt: scrolling capsule controls, not another navigation tab row.</summary>
public sealed partial class LibraryBrowseToolbar : UserControl
{
    private readonly Rail _rail;

    public LibraryBrowseToolbar()
    {
        InitializeComponent();
        _rail = Rail.Attach(Controls);
        _rail.Pin = false;
    }

    public event Action? SortRequested;
    public event Action? FilterRequested;
    public event Action? ClearRequested;
    internal event Action? JumpRequested;
    private TextBlock? _alignedCount;
    private LayoutV2Pill? _filterPill;
    private LayoutV2Pill? _jumpPill;

    internal void UseAlignedHeader(TextBlock count, bool showJump)
    {
        _alignedCount = count;
        JumpButton.Visibility = showJump ? Visibility.Visible : Visibility.Collapsed;
        AutomationProperties.SetName(JumpButton, JumpLabel.Text);
        Loaded += (_, _) =>
        {
            // StackPanel.Spacing also counts collapsed pills (Clear, Jump), which left gaps; leading margins don't.
            if (Controls.ItemsPanelRoot is StackPanel panel) panel.Spacing = 0;
        };
        foreach (var pill in new[] { FilterButton, ClearButton, JumpButton })
            pill.Margin = new Thickness(LayoutV2.Tokens.GapSmall, 0, 0, 0);
        foreach (var button in new[] { SortButton, FilterButton, ClearButton })
        {
            if (button.Content is not StackPanel row) continue;
            // As above: the collapsed filter badge would leave a gap at the pill's right end.
            row.Spacing = 0;
            foreach (var icon in row.Children.OfType<Viewbox>())
            {
                icon.Width = icon.Height = LayoutV2.Tokens.ButtonIconSize;
                icon.Margin = new Thickness(0, 0, LayoutV2.Tokens.GapSmall, 0);
            }
        }
        var template = V2PillTemplateSource.Template;
        LayoutV2Pill.Attach(SortButton, template, SortLabel, SortDirection);
        _filterPill = LayoutV2Pill.Attach(FilterButton, template, FilterLabel);
        LayoutV2Pill.Attach(ClearButton, template, ClearLabel);
        _jumpPill = LayoutV2Pill.Attach(JumpButton, template, JumpLabel);
        // After Attach, which sets the labels' margins.
        SortDirection.Margin = SortDirection.Margin with { Left = LayoutV2.Tokens.GapSmall };
        FilterBadge.Margin = new Thickness(LayoutV2.Tokens.GapSmall, 0, 0, 0);
    }

    internal Control JumpFocusTarget => JumpButton;

    internal void SetJumpSelected(bool selected) => _jumpPill?.SetActive(selected);

    internal void FocusJump() => FocusPill(JumpButton);
    internal void ShowJump(bool show) => JumpButton.Visibility = show ? Visibility.Visible : Visibility.Collapsed;

    public void Update(LibraryBrowseFilter filter)
    {
        SortLabel.Text = $"Sort · {filter.Sort.Label}";
        SortDirection.Text = filter.Sort.DirectionLabel(filter.Descending);
        FilterCount.Text = filter.Facets.ActiveCount.ToString();
        // TvLibraryBrowseControls.kt counts active dimensions, not individual selected facet values.
        var active = filter.Facets.ActiveCount > 0;
        if (_alignedCount is null)
            VisualStateManager.GoToState(this, active ? "FilterActive" : "FilterInactive", false);
        else
        {
            _filterPill?.SetActive(active);
            FilterBadge.Visibility = active ? Visibility.Visible : Visibility.Collapsed;
        }
        ClearButton.Visibility = filter.Facets.ActiveCount > 0 ? Visibility.Visible : Visibility.Collapsed;
        AutomationProperties.SetName(SortButton, $"{SortLabel.Text}, {SortDirection.Text}");
        AutomationProperties.SetName(FilterButton, filter.Facets.ActiveCount > 0 ? $"Filter, {filter.Facets.ActiveCount} active" : "Filter");
    }

    public void UseCollectionHeader() => VisualStateManager.GoToState(this, "CollectionHeader", false);

    public void UpdateCount(long? total)
    {
        // TvPersonalScreens.PersonalControlHeader hides the count while a query is being replaced.
        // Grouped thousands, as the Browse grid subtitle (Android b2b0fb565).
        var count = _alignedCount ?? ItemCount;
        count.Text = CountFormat.Noun(total ?? 0, "item", "items");
        count.Visibility = total > 0 ? Visibility.Visible : Visibility.Collapsed;
    }

    internal XamlFocusRouter.Binding RouterControls() =>
        XamlFocusRouter.Controls("library-toolbar", [SortButton, FilterButton, ClearButton, JumpButton], focus: pill => FocusPill(pill));

    public Control FilterFocusTarget => FilterButton;
    public Control SortFocusTarget => SortButton;
    public bool FocusSort() => FocusPill(SortButton);
    public void FocusFilter() => FocusPill(FilterButton);

    // Coming from outside the toolbar (the facet panel, a reload), Rail entry redirects to its
    // remembered pill, which after Clear is the collapsed Clear pill and falls back to Sort.
    // TvLibraryBrowseControls.kt claims the Filter pill explicitly, so name it as the entry first.
    /// <summary>Focuses one of this toolbar's pills as its Rail entry; null when the control isn't one.</summary>
    public bool? FocusPill(Control control) => control is Button pill && (pill == SortButton || pill == FilterButton || pill == ClearButton || pill == JumpButton)
        ? (pill.Visibility == Visibility.Visible ? FocusPill(pill) : FocusPill(FilterButton))
        : null;

    private bool FocusPill(Button pill)
    {
        // These buttons are the ItemsControl items. Rail resolves the button itself on entry.
        _rail.Remembered = pill;
        return pill.Focus(FocusState.Programmatic);
    }
    private void OnJumpClick(object sender, RoutedEventArgs e) => JumpRequested?.Invoke();
    private void OnSortClick(object sender, RoutedEventArgs e) => SortRequested?.Invoke();
    private void OnFilterClick(object sender, RoutedEventArgs e) => FilterRequested?.Invoke();
    private void OnClearClick(object sender, RoutedEventArgs e) => ClearRequested?.Invoke();
    private void OnPillFocus(object sender, RoutedEventArgs e) => SetPillFocus(sender, true);
    private void OnPillBlur(object sender, RoutedEventArgs e) => SetPillFocus(sender, false);

    private void SetPillFocus(object sender, bool focused)
    {
        if (_alignedCount is not null) return;
        var prefix = sender is FrameworkElement { Name: "SortButton" } ? "Sort"
            : sender is FrameworkElement { Name: "FilterButton" } ? "Filter" : "Clear";
        VisualStateManager.GoToState(this, prefix + (focused ? "Focused" : "Resting"), false);
    }
}
