#if DEBUG_SERVER
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.Foundation;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Controls;

/// <summary>
/// Under rust-grid (<see cref="UseRust"/>, set by RustGridPage) Sort and Filter are plain §B.3 menus (decision 31): the
/// shared <see cref="OverlayMenuPanel"/> drawn in Rust, hanging one S under the header's pill line with its right edge on
/// the content edge, capped at the safe bottom (the Calendar filter's placement). Header "Sort by" / "Filters" /
/// "‹ Facet"; a value is the row's details line; › for drill-ins, ✓ for the chosen sort and selected options. The rows
/// are the ones the XAML panel builds (<see cref="_rows"/>), translated here; toggles update in place.
/// </summary>
public sealed partial class LibraryBrowseOverlay
{
    private OverlayMenuPanel? _menu;
    /// <summary>The <see cref="_rows"/> index of each menu row (the facet's "All filters" row is the "‹" header instead).</summary>
    private int[] _menuMap = [];

    /// <summary>When true, Sort and Filter open as Rust-drawn §B.3 menus instead of the XAML Modal.</summary>
    internal bool UseRust { get; set; }

    /// <summary>
    /// Puts focus back on the page's Rust host (RustGridPage: Host.Focus and SetFocused(true)), so that closing the menu
    /// leaves focus on the pill that opened it rather than XAML's fallback (the shell's top bar).
    /// </summary>
    internal Action? FocusHost { get; set; }

    private bool RustOpen => _menu?.IsOpen == true;

    /// <summary>The overlay whose menu is open, for <see cref="RustStats"/>.</summary>
    private static LibraryBrowseOverlay? s_rustShown;

    /// <summary>The open Sort/Filter menu for the rust-grid stats (the drawn state is DebugRustPanel.Stats); null when none.</summary>
    internal static string? RustStats()
    {
        if (s_rustShown is not { RustOpen: true } overlay || overlay._menu is not { } menu) return null;
        var focused = menu.RustFocusedRow;
        var row = focused >= 0 && focused < overlay._menuMap.Length ? overlay._rows[overlay._menuMap[focused]].Title : string.Empty;
        return $"{(overlay._filterPanel ? "filter" : "sort")} facet={overlay._facet?.Title() ?? "-"} focus={focused} \"{row}\" "
            + $"draft={(overlay._draft.CanReset ? "set" : "empty")} rows={overlay._menuMap.Length}";
    }

    private OverlayMenuPanel EnsureMenu()
    {
        if (_menu is not null) return _menu;
        var menu = new OverlayMenuPanel { UseRust = true, Visibility = Visibility.Collapsed };
        // The menu's own Back (key up) and outside tap: the panel's Back (facet → facet list, Filter → commit, Sort → close).
        menu.Dismissed += () =>
        {
            DebugNavigationHistory.Shared.Add("back", $"grid menu dismissed open={IsOpen} filter={_filterPanel}");
            OnBack();
        };
        // As the XAML panel's Left edge in a facet (RouterPanel's FacetBack): back to the facet list.
        menu.RustKeyDown = (key, repeat) =>
        {
            if (key is not (VirtualKey.Left or VirtualKey.GamepadDPadLeft or VirtualKey.GamepadLeftThumbstickLeft)
                || !_filterPanel || _facet is null) return false;
            if (!repeat) ReturnToFacets();
            return true;
        };
        if (Content is Grid root) root.Children.Add(menu);
        _menu = menu;
        return menu;
    }

    /// <summary>Opens the menu for the rows built (Show); false keeps the XAML Modal.</summary>
    private bool ShowRust(int index)
    {
        if (!UseRust || Content is not Grid) return false;
        OpenChanged?.Invoke(true);
        FocusRust(index);
        return true;
    }

    /// <summary>New rows (a panel opened, a facet entered or left): the menu again, focus on row <paramref name="index"/>.</summary>
    private void FocusRust(int index)
    {
        if (_rows.Count == 0) return;
        _panelIndex = Math.Clamp(index, 0, _rows.Count - 1);
        var rows = MenuRows();
        var title = !_filterPanel ? "Sort by" : _facet?.Title() ?? "Filters";
        var initial = Math.Max(0, Array.IndexOf(_menuMap, _panelIndex));
        var menu = EnsureMenu();
        s_rustShown = this;
        // The header's pill line (the grid's title line, InfoBox.Logo.Bottom), in the page's coordinates as the menu's.
        menu.Show(title, rows, () => new Rect(0, LayoutV2.Tokens.InfoBox.Logo.Bottom, 0, 0),
            initialRow: initial, drillIn: _filterPanel && _facet is not null, belowAnchor: true);
    }

    /// <summary>The rows' new state (a toggle chosen): in place, focus and scroll kept.</summary>
    private void SendRust(bool update)
    {
        if (_menu is not { IsOpen: true } menu) return;
        var rows = MenuRows();
        if (!update || !menu.UpdateRust(rows)) FocusRust(_panelIndex);
    }

    private void CloseRust(bool restore)
    {
        // As RustCardMenuHost.Close: hide the menu (its focus trap goes with it), then the page's Rust host takes focus
        // at once, so Rust keeps it on the pill that opened the menu instead of XAML's fallback (the shell's top bar).
        // Not gated on RustOpen: on Back the menu hides itself before raising Dismissed, so it is already closed here.
        _menu?.Hide();
        if (restore && UseRust) FocusHost?.Invoke();
        if (ReferenceEquals(s_rustShown, this)) s_rustShown = null;
    }

    /// <summary>
    /// The XAML panel's rows as §B.3 menu rows: its right-hand detail becomes the details line, its marks become ✓ (the
    /// chosen sort, "All/Any selected filters", selected options) or › (facets); Preserve shows On/Off; "All filters" is
    /// the "‹" header; "Clear facet" goes last (render b-genre); Reset and Clear stay muted when there is nothing to do.
    /// </summary>
    private IReadOnlyList<OverlayMenuRow> MenuRows()
    {
        var map = new List<int>(_rows.Count);
        var rows = new List<OverlayMenuRow>(_rows.Count);
        OverlayMenuRow? clear = null;
        var clearIndex = -1;
        for (var index = 0; index < _rows.Count; index++)
        {
            var row = _rows[index];
            var muted = row.RowOpacity < 1;
            OverlayMenuRow menuRow;
            if (!_filterPanel)
            {
                menuRow = new(row.Title, row.Choose, Value: NullIfBlank(row.Detail), Selected: row.Mark == "✓");
            }
            else if (_facet is not null && row.Key == "back")
            {
                continue;
            }
            else if (_facet is not null && row.Key == "clear")
            {
                clear = new(row.Title, row.Choose, Muted: muted);
                clearIndex = index;
                continue;
            }
            else if (row.Key == "preserve")
            {
                menuRow = new(row.Title, row.Choose, Value: row.Mark == "☑" ? "On" : "Off");
            }
            else if (row.Key is "reset" or "done")
            {
                menuRow = new(row.Title, row.Choose, Muted: muted);
            }
            else if (_facet is null && row.Key is not ("all" or "any"))
            {
                // A facet: its summary ("Any", one label, "N selected") without the XAML's trailing ›.
                menuRow = new(row.Title, row.Choose, Value: NullIfBlank(row.Detail.TrimEnd('›', ' ')), DrillIn: true);
            }
            else
            {
                menuRow = new(row.Title, row.Choose, Selected: row.Mark == "●", Muted: muted);
            }
            rows.Add(menuRow);
            map.Add(index);
        }
        if (clear is not null)
        {
            rows.Add(clear);
            map.Add(clearIndex);
        }
        _menuMap = map.ToArray();
        return rows;
    }

    private static string? NullIfBlank(string text) => string.IsNullOrWhiteSpace(text) ? null : text;
}
#endif
