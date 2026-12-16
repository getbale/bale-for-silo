using System.Globalization;

namespace Bale.Core.Playback;

/// <summary>A D-pad direction inside the Options shelf.</summary>
public enum ShelfKey
{
    Left,
    Right,
    Up,
    Down,
}

/// <summary>
/// The player's Options shelf (ui-components.md §B.3 item 5, decision 33): a bottom shelf whose content is one row
/// (pills, chapter thumbnails) or a paged Stats grid. Tabs walk as in <see cref="PlaybackOptionsTabs"/>; these are the
/// moves inside a tab's content.
/// </summary>
public static class PlaybackOptionsShelf
{
    /// <summary>
    /// A key on item <paramref name="item"/> of a one-row tab: Left/Right walk the row past disabled items and stop at its
    /// ends (null), Up returns to the tab (-1), Down stays (null).
    /// </summary>
    public static int? MoveInRow(int item, int count, ShelfKey key, IReadOnlyList<bool>? enabled = null)
    {
        if (item < 0 || item >= count) return null;
        switch (key)
        {
            case ShelfKey.Up:
                return -1;
            case ShelfKey.Left or ShelfKey.Right:
                var step = key == ShelfKey.Right ? 1 : -1;
                for (var next = item + step; next >= 0 && next < count; next += step)
                {
                    if (enabled is null || next >= enabled.Count || enabled[next]) return next;
                }

                return null;
            default:
                return null;
        }
    }

    /// <summary>Left/Right on the Stats grid: the page before or after, stopping at the ends (null).</summary>
    public static int? FlipPage(int page, int pages, bool forward)
    {
        var next = page + (forward ? 1 : -1);
        return page >= 0 && page < pages && next >= 0 && next < pages ? next : null;
    }

    /// <summary>The Stats page indicator at the right end of the tab line: "‹ 2 / 3 ›".</summary>
    public static string PageLabel(int page, int pages) =>
        string.Create(CultureInfo.InvariantCulture, $"‹ {page + 1} / {pages} ›");

    /// <summary>A chapter tile's caption: its number, two digits, and its start ("03 · 02:31").</summary>
    public static string ChapterCaption(int index, double startSeconds, bool hours) =>
        string.Create(CultureInfo.InvariantCulture, $"{index + 1:00} · {PlaybackTransportFeedback.Clock(startSeconds, forceHours: hours)}");

    /// <summary>A chapter thumbnail's address: absolute http(s) as given, else under the server (as BrowseFeed.Resolve).</summary>
    public static Uri? ChapterArt(string? url, Uri server)
    {
        if (string.IsNullOrWhiteSpace(url)) return null;
        // A leading slash is server-relative (on Unix TryCreate would read it as a file path).
        if (!url.StartsWith('/') && Uri.TryCreate(url, UriKind.Absolute, out var absolute))
            return absolute.Scheme is "http" or "https" ? absolute : null;
        return new Uri(new Uri(server.ToString().TrimEnd('/') + "/"), url.TrimStart('/'));
    }
}
