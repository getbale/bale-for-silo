using System.Collections.ObjectModel;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Controls;

/// <summary>TvLibraryBrowseControls.kt and TvAlphabetRail.kt: modal facets and persistent letter targets.</summary>
public sealed partial class LibraryBrowseOverlay : UserControl
{
    private readonly ObservableCollection<LibraryPanelRow> _rows = [];
    private readonly Dictionary<string, Action<LibraryPanelRow>> _updates = [];
    private LibraryCatalogSource? _source;
    private CatalogFilters? _options;
    private LibraryFacetSelection _draft = new();
    private LibraryFacet? _facet;
    private bool _filterPanel;
    private bool _available;
    private bool _preserve;
    private int _panelIndex;

    public LibraryBrowseOverlay()
    {
        InitializeComponent();
        PanelRows.ItemsSource = _rows;
        // ui-tokens §2.3 rule 4 (vertical lists): Sort and Filter scroll inside a fixed frame, so they take the shared
        // list fade on a side with more rows beyond it. Focus scrolling keeps the focused row clear of the fade band.
        // Use the named frame: PanelScroller.Parent is still null here inside the panel's content (crashed 0.2.1006).
        var frame = PanelFrame;
        frame.Children.Remove(PanelScroller);
        var fade = VerticalListFadeHost.Wrap(PanelScroller, PanelRowPitch, new Thickness(0));
        Grid.SetRow(fade, 1);
        frame.Children.Add(fade);
        SettingsScroll.OwnBringIntoView(PanelRows);
    }

    // SkylineLibraryBrowseRowStyle: 9 + 9 padding around a 12.04 line (~16), plus the rows' 2 spacing. The measured row
    // replaces it once a row is laid out.
    private const double PanelRowPitch = 36;
    private const double PanelRowSpacing = 2;

    public event Action<LibraryBrowseFilter>? FilterChanged;
    public event Action<bool>? PreserveChanged;
    public event Action<bool>? PanelClosed;
    public event Action<bool>? OpenChanged;
#if DEBUG_SERVER
    public bool IsOpen => IsAlphabetOpen || Modal.Visibility == Visibility.Visible || RustOpen;
#else
    public bool IsOpen => IsAlphabetOpen || Modal.Visibility == Visibility.Visible;
#endif
    public void Configure(LibraryCatalogSource source, bool preserve)
    {
        _source = source;
        _preserve = preserve;
        Update();
    }

    public void Update(bool available = true) => _available = available;

    internal const string FacetBack = "all-filters";
    internal const string AlphabetBack = "close-alphabet";
    internal bool CanChooseLetter => _available && _source is { IsPersonal: false, IsCollection: false };

    internal XamlFocusRouter.Binding? RouterPanel() => IsAlphabetOpen ? RouterAzColumn()
        : !IsOpen ? null
#if DEBUG_SERVER
        // The Rust panel's host takes its own keys (DebugRustPanel.OwnsKeys); no XAML row to route to.
        : RustOpen ? null
#endif
        : new(new FocusZone("library-panel", _rows.Count, FocusEntryRule.Named, FocusZoneLayout.Vertical)
            {
                NamedItem = _panelIndex,
                Left = _filterPanel && _facet is not null ? FocusEdge.Named(FacetBack) : default,
            },
            source => RowData<LibraryPanelRow>(source) is { } row ? XamlFocusRouter.Index(_rows.IndexOf(row)) : null,
            (index, _, input) => FocusPanel(index, () => input.StillCurrent));

    internal void ReturnToFacets()
    {
        // Focus lands on the facet left, not the first row.
        var left = _facet?.ToString();
        _facet = null;
        BuildFilters();
        FocusPanel(Math.Max(0, _rows.ToList().FindIndex(row => row.Key == left)));
    }

    public void OpenSort()
    {
        if (_source is null) return;
        _filterPanel = false;
        _facet = null;
        Panel.Width = 260;
        Panel.Height = double.NaN;
        // TvBrowseSortPanel (a60dac2d0): a series library lists up to 17 sorts, more than the screen
        // holds, so the panel stops 48dp short of the top and bottom and its rows scroll with focus.
        Panel.Margin = new Thickness(0, 48, 0, 48);
        Panel.Padding = new Thickness(10);
        PanelEyebrow.Text = "SORT BY";
        PanelTitle.Visibility = PanelDivider.Visibility = Visibility.Collapsed;
        ResetRows();
        // The shared CatalogSort list for this source; the active sort is always listed, so focus
        // lands on it (TvBrowseSortPanel's currentFocusRequester, tvOS defaultFocus on current).
        var current = _source.Query.Filter.Sort;
        foreach (var sort in _source.SortOptions)
        {
            Add(sort.Field, sort.Label, () =>
            {
                var filter = _source.Query.Filter.SelectSort(sort);
                Close();
                FilterChanged?.Invoke(filter);
            }, row => row.Update(_source.Query.Filter.Sort.Field == sort.Field ? sort.DirectionLabel(_source.Query.Filter.Descending) : "",
                _source.Query.Filter.Sort.Field == sort.Field ? "✓" : ""));
        }
        Show(Math.Max(0, _rows.ToList().FindIndex(row => row.Key == current.Field)));
    }

    public void OpenFilter(CatalogFilters? options)
    {
        if (_source is null) return;
        _options = options;
        _filterPanel = true;
        _draft = _source.Query.Filter.Facets;
        _facet = null;
        Panel.Width = 360;
        Panel.Height = 400;
        Panel.Margin = new Thickness(0);
        Panel.Padding = new Thickness(16);
        BuildFilters();
        Show(0);
    }

    private void BuildFilters()
    {
        if (_source is null) return;
        PanelEyebrow.Text = _facet is null ? "FILTER BY" : "FILTER";
        PanelTitle.Text = _facet?.Title() ?? "Filters";
        PanelTitle.Visibility = PanelDivider.Visibility = Visibility.Visible;
        ResetRows();
        if (_facet is { } facet)
        {
            Add("back", "All filters", ReturnToFacets, row => row.Update(mark: "‹"));
            Add("clear", $"Clear {facet.Title()}", () => { _draft = _draft.Clear(facet); RefreshRows(); }, row => row.Update(mark: "×", muted: _draft.Selected(facet).Count == 0));
            foreach (var option in facet.Options(_options))
            {
                Add(option.Value, option.Label, () => { _draft = _draft.Toggle(facet, option.Value); RefreshRows(); },
                    row => row.Update(mark: _draft.Selected(facet).Contains(option.Value) ? "●" : "○"));
            }
        }
        else
        {
            foreach (var item in LibraryFacets.For(_source.ControlsMediaType).Where(item => item.Options(_options).Count > 0))
            {
                Add(item.ToString(), item.Title(), () => { _facet = item; BuildFilters(); FocusPanel(0); }, row =>
                {
                    var selected = _draft.Selected(item);
                    var summary = selected.Count switch { 0 => "Any", 1 => item.Options(_options).FirstOrDefault(option => option.Value == selected[0])?.Label ?? selected[0], _ => $"{selected.Count} selected" };
                    row.Update(summary + "  ›");
                });
            }
            Add("all", "All selected filters", () => { _draft = _draft with { MatchAll = true }; RefreshRows(); }, row => row.Update(mark: _draft.MatchAll ? "●" : "○"));
            Add("any", "Any selected filter", () => { _draft = _draft with { MatchAll = false }; RefreshRows(); }, row => row.Update(mark: !_draft.MatchAll ? "●" : "○"));
            if (!_source.IsPersonal && _source.Query.CollectionId is null)
            {
                Add("preserve", "Preserve sort & filters", () => { _preserve = !_preserve; PreserveChanged?.Invoke(_preserve); RefreshRows(); }, row => row.Update(mark: _preserve ? "☑" : "☐"));
            }
            Add("reset", "Reset filters", () => { _draft = new(); RefreshRows(); }, row => row.Update(mark: "↻", muted: !_draft.CanReset));
            Add("done", "Done", CommitAndClose, row => row.Update(mark: "✓"));
        }
    }

    private void Add(string key, string title, Action action, Action<LibraryPanelRow> update)
    {
        var row = new LibraryPanelRow(key, title, action);
        _updates[key] = update;
        update(row);
        _rows.Add(row);
    }

    private void ResetRows()
    {
        _rows.Clear();
        _updates.Clear();
        PanelScroller.ChangeView(null, 0, null, true);
    }

    private void RefreshRows()
    {
        foreach (var row in _rows) _updates[row.Key](row);
#if DEBUG_SERVER
        if (RustOpen) SendRust(update: true);
#endif
    }

    private void Show(int index)
    {
#if DEBUG_SERVER
        if (ShowRust(index)) return;
#endif
        Modal.Visibility = Visibility.Visible;
        OpenChanged?.Invoke(true);
        FocusPanel(index);
    }

    private void FocusPanel(int index, Func<bool>? wanted = null)
    {
#if DEBUG_SERVER
        if (RustOpen)
        {
            FocusRust(index);
            return;
        }
#endif
        if (_rows.Count == 0) return;
        _panelIndex = Math.Clamp(index, 0, _rows.Count - 1);
        var row = _rows[_panelIndex];
        FocusRow(PanelRows, row, () => IsOpen && _rows.Contains(row) && wanted?.Invoke() != false);
    }

    private void FocusRow(ItemsControl list, object item, Func<bool> wanted)
    {
        FocusRetry.Until(list, () =>
        {
            if (!wanted()) return true;
            if (list.ItemsPanelRoot is not { } panel) return false;
            // ContentPresenter projects only as FrameworkElement under Native AOT.
            var root = panel.Children.OfType<FrameworkElement>().FirstOrDefault(child => ReferenceEquals(child.DataContext, item));
            var button = root is Control control ? control : root is not null ? Rail.FindChild<Control>(root) : null;
            if (button?.Focus(FocusState.Programmatic) != true) return false;
            if (button.ActualHeight > 0) VerticalListFadeHost.SetRowPitch(PanelScroller, button.ActualHeight + PanelRowSpacing);
            // SC-1..3: the list slides to the row and is the only scroll owner (XAML's reveal is stopped at PanelRows).
            SettingsScroll.Reveal(PanelScroller, PanelRows, button, animate: true);
            return true;
        });
    }

    private void OnPanelRowClick(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { DataContext: LibraryPanelRow row }) row.Choose();
    }

    private void OnPanelKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Tab) e.Handled = true;
    }

    public bool OnBack()
    {
        if (!IsOpen) return false;
        if (IsAlphabetOpen) CloseAlphabet();
        else if (_filterPanel && _facet is not null) ReturnToFacets();
        else if (_filterPanel) CommitAndClose();
        else Close();
        return true;
    }

    private void CommitAndClose()
    {
        if (_source is null) return;
        var filter = _source.Query.Filter.ApplyFacets(_draft);
        Close();
        FilterChanged?.Invoke(filter);
    }

    public void Close(bool restore = true)
    {
        if (IsAlphabetOpen)
        {
            CloseAlphabet(restore, animate: restore);
            return;
        }
        if (!restore) ResetAzMotion();
        if (!IsOpen) return;
        Modal.Visibility = Visibility.Collapsed;
#if DEBUG_SERVER
        CloseRust(restore);
#endif
        OpenChanged?.Invoke(false);
        if (restore) PanelClosed?.Invoke(_filterPanel);
    }

    private static T? RowData<T>(DependencyObject? element) where T : class
    {
        for (var node = element; node is not null; node = VisualTreeHelper.GetParent(node))
            if (node is FrameworkElement { DataContext: T row }) return row;
        return null;
    }


}
