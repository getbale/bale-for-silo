using Bale.Xbox.Services;

namespace Bale.Xbox;

/// <summary>
/// Settings' categories and their lines (ui-pages.md B.2 item 8) as the page keeps them: Rust draws them
/// (SettingsPage.RustV2.cs). A row is known by itself or by its source control (the value holders the handlers use).
/// </summary>
public sealed partial class SettingsPage
{
    private enum CategoryV2 { Account, Playback, Audio, Subtitles, Appearance, About }
    private enum RowKindV2 { Panel, Toggle, Info, Action, Destructive }

    /// <summary>One row: its words, whether it shows, why it is locked (null: not locked) and what choosing it does.</summary>
    private sealed class RowV2(string label, Func<string> description, RowKindV2 kind, Func<string> value, Func<bool> visible,
        Func<string?>? lockReason, Action select)
    {
        internal string Label => label;
        internal string Description => description();
        internal RowKindV2 Kind => kind;
        internal string Value => value();
        internal bool Visible => visible();
        internal string? LockReason => lockReason?.Invoke();
        internal void Select() => select();
    }

    /// <summary>A line of a category: a row, a group header, a result line or the subtitle sample.</summary>
    private sealed record LineV2(RowV2? Row = null, string? Header = null, Func<bool>? HeaderShown = null,
        Func<(string Text, bool Shown)>? Result = null, bool Sample = false);

    private readonly Dictionary<CategoryV2, List<LineV2>> _linesV2 =
        Enum.GetValues<CategoryV2>().ToDictionary(category => category, _ => new List<LineV2>());
    private CategoryV2 _categoryV2;

    private static string CategoryLabelV2(CategoryV2 category) => category switch
    {
        CategoryV2.Account => SettingsTextV2.Account,
        CategoryV2.Playback => SettingsTextV2.Playback,
        CategoryV2.Audio => SettingsTextV2.Audio,
        CategoryV2.Subtitles => SettingsTextV2.Subtitles,
        CategoryV2.Appearance => SettingsTextV2.Appearance,
        _ => SettingsTextV2.About,
    };

    /// <summary>The category becomes the shown one and the return target.</summary>
    private void SelectCategoryV2(CategoryV2 category,
        [System.Runtime.CompilerServices.CallerMemberName] string caller = "",
        [System.Runtime.CompilerServices.CallerLineNumber] int line = 0)
    {
#if DEBUG_SERVER
        // navlog "focus": every change of the category and return target, with its caller.
        if (category != _categoryV2 || _returnTarget is not CategoryV2 target || target != category)
            TraceFocus($"select category {category} from {caller}:{line}");
#endif
        _categoryV2 = category;
        _returnTarget = category;
    }

    private RowV2[] VisibleRowsIn(CategoryV2 category) =>
        _linesV2[category].Where(line => line.Row is { Visible: true }).Select(line => line.Row!).ToArray();

    /// <summary>The row <paramref name="target"/> names (a row or its source control), or null (a category).</summary>
    private RowV2? RowOf(object? target) => target switch
    {
        RowV2 row => row,
        Windows.UI.Xaml.Controls.Control source when _sourceRows.TryGetValue(source, out var row) => row,
        _ => null,
    };

    private CategoryV2? CategoryOf(RowV2 row)
    {
        foreach (var (category, lines) in _linesV2)
            if (lines.Any(line => ReferenceEquals(line.Row, row))) return category;
        return null;
    }

    private bool BackV2()
    {
        if (BackRust()) return true;
        if (Frame.CanGoBack) Frame.GoBack();
        return true;
    }
}
