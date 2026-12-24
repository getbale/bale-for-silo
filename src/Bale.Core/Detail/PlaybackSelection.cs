namespace Bale.Core.Detail;

/// <summary>
/// What a start plays (native/bale-core/src/title_choice.rs decides it). Null = Auto; audio is an ordinal, subtitles are
/// combined external-first indexes. EditionId is the viewer's Edition pick (an edition key); Version Auto picks inside it.
/// </summary>
public sealed record PlaybackSelection(string? FileId = null, int? AudioIndex = null, int? SubtitleIndex = null,
    string? EditionId = null)
{
    public static PlaybackSelection Auto { get; } = new();
}

/// <summary>Explicit, boundary-stopping menu traversal from TvAnchoredSelectorMenu.kt.</summary>
public static class PlaybackSelectorNavigation
{
    /// <summary>The selected enabled option, else the first enabled one; -1 when none can take focus.</summary>
    public static int InitialIndex(IReadOnlyList<PlaybackSelectorOption> options)
    {
        for (var i = 0; i < options.Count; i++)
        {
            if (options[i].IsSelected && options[i].IsEnabled) return i;
        }

        for (var i = 0; i < options.Count; i++)
        {
            if (options[i].IsEnabled) return i;
        }

        return -1;
    }

    public static int? NextIndex(int count, int from, bool forward) =>
        from + (forward ? 1 : -1) is var next && next >= 0 && next < count ? next : null;

    /// <summary>The next enabled option past <paramref name="from"/>: a disabled row is out of the D-pad's path.</summary>
    public static int? NextIndex(IReadOnlyList<PlaybackSelectorOption> options, int from, bool forward)
    {
        for (var next = NextIndex(options.Count, from, forward); next is { } i; next = NextIndex(options.Count, i, forward))
        {
            if (options[i].IsEnabled) return i;
        }

        return null;
    }

    public static double ScrollTarget(double scroll, double rowTop, double rowHeight, double viewport, double maxValue)
    {
        if (viewport <= 0 || rowHeight <= 0) return scroll;
        var target = rowTop < scroll ? rowTop : rowTop + rowHeight > scroll + viewport ? rowTop + rowHeight - viewport : scroll;
        return Math.Clamp(target, 0, Math.Max(0, maxValue));
    }
}
