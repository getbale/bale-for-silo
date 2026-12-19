using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Xbox.Views;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Controls;

/// <summary>TvLibraryBrowseControls.kt: the library's Sort and Filter facets, drawn by the shared Rust menu panel.</summary>
public sealed partial class LibraryBrowseOverlay : UserControl
{
    private readonly List<LibraryPanelRow> _rows = [];
    private readonly Dictionary<string, Action<LibraryPanelRow>> _updates = [];
    private LibraryCatalogSource? _source;
    private CatalogFilters? _options;
    private LibraryFacetSelection _draft = new();
    private LibraryFacet? _facet;
    private bool _filterPanel;
    private bool _preserve;
    private int _panelIndex;

    public LibraryBrowseOverlay()
    {
        InitializeComponent();
    }

    public event Action<LibraryBrowseFilter>? FilterChanged;
    public event Action<bool>? PreserveChanged;
    public event Action<bool>? PanelClosed;
    public event Action<bool>? OpenChanged;
    public bool IsOpen => RustOpen;
    public void Configure(LibraryCatalogSource source, bool preserve)
    {
        _source = source;
        _preserve = preserve;
    }

    internal void ReturnToFacets()
    {
        // Focus lands on the facet left, not the first row.
        var left = _facet?.ToString();
        _facet = null;
        BuildFilters();
        FocusPanel(Math.Max(0, _rows.FindIndex(row => row.Key == left)));
    }

    public void OpenSort()
    {
        if (_source is null) return;
        _filterPanel = false;
        _facet = null;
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
        Show(Math.Max(0, _rows.FindIndex(row => row.Key == current.Field)));
    }

    public void OpenFilter(CatalogFilters? options)
    {
        if (_source is null) return;
        _options = options;
        _filterPanel = true;
        _draft = _source.Query.Filter.Facets;
        _facet = null;
        BuildFilters();
        Show(0);
    }

    private void BuildFilters()
    {
        if (_source is null) return;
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
    }

    private void RefreshRows()
    {
        foreach (var row in _rows) _updates[row.Key](row);
        if (RustOpen) SendRust(update: true);
    }

    private void Show(int index)
    {
        OpenChanged?.Invoke(true);
        FocusRust(index);
    }

    private void FocusPanel(int index) => FocusRust(index);

    public bool OnBack()
    {
        if (!IsOpen) return false;
        if (_filterPanel && _facet is not null) ReturnToFacets();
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
        if (!IsOpen) return;
        CloseRust(restore);
        OpenChanged?.Invoke(false);
        if (restore) PanelClosed?.Invoke(_filterPanel);
    }
}
