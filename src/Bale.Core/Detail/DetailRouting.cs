namespace Bale.Core.Detail;

/// <summary>
/// What a title's Detail page offers, per type (ui-pages B.1 "Other item types", decisions #42). Every title opens on
/// <c>RustDetailPage</c>, also one opened without a known type (it loads, then takes its type's layout). Series keep
/// their layout, and episodes and seasons resolve their parent series in place (a standalone one stays a leaf); every
/// other type (movie, audiobook, video, music, books, a type Bale doesn't know) lays out as a movie. What each type
/// offers is what the C# Detail page offered: Play on every type but audiobooks (<see cref="Playability"/>), the
/// supporting sections on every type but audiobooks and standalone episodes, the collections row on movies and series
/// only (<see cref="ItemCollections.Asks"/>), and "Go to Series"/"Go to Season" in "…" on a standalone episode or season.
/// Collections open a Collection grid rather than Detail.
/// </summary>
public static class DetailRouting
{
    /// <summary>Whether <paramref name="type"/> keeps the series layout (series, and episodes and seasons, which open their series).</summary>
    public static bool KeepsSeriesLayout(string? type) => Normal(type) is "series" or "season" or "episode";

    /// <summary>Whether a title of <paramref name="type"/> lays out as a movie: every type but series, seasons and episodes, unknown ones included.</summary>
    public static bool LaysOutAsMovie(string? type) => !KeepsSeriesLayout(type);

    /// <summary>
    /// Whether a Detail item shows supporting sections (cast, trailers, collections, related, details).
    /// Audiobooks and standalone episodes omit them.
    /// </summary>
    public static bool ShowsDetailSupportingSections(ItemDetail detail) =>
        detail.ShowsSupportingSections && Normal(detail.Type) is not "episode";

    /// <summary>"Go to Series" in "…": a standalone episode or season that names its series (C# DetailPage.ShowMoreMenu).</summary>
    public static bool ShowsGoToSeries(ItemDetail detail) =>
        Normal(detail.Type) is "episode" or "season" && !string.IsNullOrWhiteSpace(detail.SeriesId);

    /// <summary>"Go to Season N" in "…": a standalone episode with its series and a season number above 0.</summary>
    public static bool ShowsGoToSeason(ItemDetail detail) =>
        ShowsGoToSeries(detail) && Normal(detail.Type) is "episode" && detail.SeasonNumber is > 0;

    private static string? Normal(string? type) => type?.Trim().ToLowerInvariant();
}
