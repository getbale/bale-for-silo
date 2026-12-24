// The C# originals of a title's card, before the Rust port (docs/rust-port.md, "Page data"), for differential tests only:
// BrowseFeed.ToCard and what it asked. Left out: what only the XAML cards drew, which Rust doesn't make.
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Detail;

namespace Bale.Core.Tests.Reference;

internal static class BrowseFeedReference
{
    /// <summary>A title as a poster card.</summary>
    public static MediaCard ToCard(this BrowseFeed browse, CatalogItem item)
    {
        var isEpisode = item.Type == "episode";
        return new MediaCard(
            item.ContentId ?? string.Empty,
            item.Type ?? string.Empty,
            isEpisode && !string.IsNullOrEmpty(item.SeriesTitle) ? item.SeriesTitle! : item.Title ?? string.Empty,
            isEpisode ? item.Title : null,
            item.Overview,
            browse.Resolve(isEpisode ? item.SeriesPosterUrl ?? item.PosterUrl : item.PosterUrl),
            browse.Resolve(isEpisode ? item.SeriesBackdropUrl ?? item.BackdropUrl : item.BackdropUrl),
            browse.Resolve(item.LogoUrl),
            Progress(item),
            item.PlayContentId,
            item.SeriesId)
        {
            Flags = new ItemFlags(item.UserState?.InWatchlist == true, item.UserState?.IsFavorite == true, item.UserState?.Played == true),
            PositionSeconds = item.PositionSeconds,
            EpisodesLeft = EpisodesLeft(item.UserState),
            ProgressUpdatedAt = item.ProgressUpdatedAt,
            CompactMetadata = HeroMetadataReference.FromCard(item),
            OverlayResolution = item.OverlaySummary?.Resolution,
            OverlayAudioChannels = item.OverlaySummary?.AudioChannels,
            OverlayValues = CardOverlayValuesReference.FromCatalog(item),
        };
    }

    /// <summary>CardWatchStatus.of: a count only for a started, unfinished series or season; never on a watched one.</summary>
    private static int? EpisodesLeft(CatalogItemUserState? state) =>
        state is { Played: not true, WatchedCount: > 0, UnplayedCount: > 0 and var left } ? (int)Math.Min(left, 9999) : null;

    private static double? Progress(CatalogItem item) =>
        item.PositionSeconds is > 0 && item.DurationSeconds is > 0
            ? Math.Min(1, item.PositionSeconds.Value / item.DurationSeconds.Value)
            : null;

    /// <summary>The runtime, else the file's duration (lengthText).</summary>
    public static long LengthMinutes(long? runtimeMinutes, double? durationSeconds) =>
        runtimeMinutes is > 0 ? runtimeMinutes.Value
            : durationSeconds is > 0 && double.IsFinite(durationSeconds.Value) ? (long)Math.Round(durationSeconds.Value / 60) : 0;

    /// <summary>"52 min" under an hour, "1h 58m" over.</summary>
    public static string? Runtime(long? minutes) => minutes switch
    {
        null or <= 0 => null,
        < 60 => $"{minutes} min",
        _ => $"{minutes / 60}h {minutes % 60}m",
    };

    /// <summary>"4K" for 2160p, "8K" for 4320p, "1080P" otherwise (OverlayRegistry.prettyResolution, uppercased by the preset).</summary>
    public static string? PrettyResolution(string? value) => value?.Trim().ToLowerInvariant() switch
    {
        null or "" => null,
        "2160p" or "4k" or "uhd" => "4K",
        "4320p" or "8k" => "8K",
        var other => other.ToUpperInvariant(),
    };
}
