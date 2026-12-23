using System.Text.Json.Serialization;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Native;
using Bale.Core.Settings;

namespace Bale.Core.Detail;

/// <summary>
/// A title's detail page, already shaped the way Silo's Android TV app presents it
/// (TvDetailHero, TvDetailMetadata, TvItemDetailScreen). Rust makes it (native/bale-core/src/catalog/title.rs).
/// </summary>
/// <param name="Title">The title, or the series title on an episode.</param>
/// <param name="Subtitle">Second title line: the episode title on an episode.</param>
/// <param name="SourceTokens">"Movie · Documentary", "TV Show · Comedy · Animation".</param>
/// <param name="ContentRating">The outlined rating chip, e.g. "TV-MA".</param>
/// <param name="Facts">"1997 · 29 Seasons", "2026 · 1h 19m", then quality badges.</param>
/// <param name="QualityBadges">"4K", "HD", "HDR", "5.1".</param>
/// <param name="CreditLine">"Starring A, B, C" on a series, "Directed by X" on a movie.</param>
/// <param name="PlayTargetId">What Play starts: the next-up episode for a series, the item itself otherwise.</param>
/// <param name="ResumeSeconds">Where Play resumes, when there's a saved position.</param>
/// <param name="Ratings">External ratings after the facts: "TMDB 8.3", "IMDb 7.9" (ExternalRatings.forTitle).</param>
public sealed record ItemDetail(
    string ContentId,
    string Type,
    string Title,
    string? Subtitle,
    Uri? LogoUrl,
    Uri? BackdropUrl,
    string? Tagline,
    string? Overview,
    IReadOnlyList<string> SourceTokens,
    string? ContentRating,
    IReadOnlyList<string> Facts,
    IReadOnlyList<string> QualityBadges,
    string? CreditLine,
    IReadOnlyList<CastMember> Cast,
    string? SeriesId,
    string PlayTargetId,
    long? PlaySeasonNumber,
    double? ResumeSeconds,
    ItemFlags Flags,
    IReadOnlyList<DisplayRating> Ratings)
{
    private readonly IReadOnlyList<FileVersion>? _versions;
    private readonly IReadOnlyList<PlaybackVariant>? _playbackVariants;

    [JsonInclude]
    internal IReadOnlyList<string>? CompactEpisodeFacts { get; init; }

    [JsonInclude]
    internal IReadOnlyList<string> Genres { get; init; } = [];

    public Uri? SeriesPosterUrl { get; init; }

    public Uri? EpisodeRailBackdropUrl { get; init; }

    public bool IsSeries => Type == "series";

    public bool PlaysEpisodes => Type is "series" or "season";

    public long? SeasonNumber { get; init; }

    /// <summary>An episode's number in its season (the player's "S2:E4" eyebrow).</summary>
    public long? EpisodeNumber { get; init; }

    /// <summary>
    /// The last episode a multi-episode file plays (S12E15–E16). The item detail doesn't carry it; the series page
    /// copies it from the season row it plays.
    /// </summary>
    public long? EpisodeNumberEnd { get; init; }

    /// <summary>Release year (the player's "MOVIE · 2026" eyebrow).</summary>
    public long? Year { get; init; }

    /// <summary>Where a loaded title has the two lists below; null on one made by hand.</summary>
    internal TitleFiles? Files { get; init; }

    /// <summary>Playback inventory and last-played file used by TvDetailVersionSelection.kt.</summary>
    [JsonIgnore]
    public IReadOnlyList<FileVersion> Versions
    {
        get => _versions ?? Files?.Versions ?? [];
        init => _versions = value;
    }

    /// <summary>Server edition/part groups from CatalogDetailReadV2Models.kt; absent on older servers.</summary>
    [JsonIgnore]
    public IReadOnlyList<PlaybackVariant> PlaybackVariants
    {
        get => _playbackVariants ?? Files?.PlaybackVariants ?? [];
        init => _playbackVariants = value;
    }

    public string? LastFileId { get; init; }

    /// <summary>user_data.last_edition_key: the edition last played; "" names the unnamed edition.</summary>
    public string? LastEditionKey { get; init; }

    /// <summary>
    /// TvVideoPlaybackStarter.kt uses userData.positionSeconds, not the hero label's 30-second /
    /// end-of-title threshold. Keep that raw position separate from ResumeSeconds (PlayLabel).
    /// </summary>
    public double? PlaybackPositionSeconds { get; init; }
    public double? DurationSeconds { get; init; }

    /// <summary>Server-resolved subtitle preferences take precedence over profile defaults (TvItemDetailViewModel.kt).</summary>
    public string? EffectiveSubtitleLanguage { get; init; }

    public string? EffectiveSubtitleMode { get; init; }

    public bool? EffectiveShowForcedSubtitles { get; init; }

    public WatchSubtitleSignature? EffectiveSubtitleTrackSignature { get; init; }

    /// <summary>Supporting sections from TvDetailTrailersSection and TvDetailFactsTable; neither needs another hero request.</summary>
    public IReadOnlyList<TrailerCard> Trailers { get; init; } = [];

    public IReadOnlyList<DetailFact> Details { get; init; } = [];

    public bool ShowsSupportingSections => Type is not ("audiobook" or "audiobooks");

    public string SimilarTitle => IsSeries ? "Recommended Series" : "Related Movies";

    /// <summary>
    /// TvItemDetailScreen.tvSeriesDetailRedirect keeps incomplete hierarchies standalone instead
    /// of redirecting to a missing parent or back to themselves.
    /// </summary>
    public SeriesDetailEntry? SeriesEntry =>
        Type is "episode" or "season" && SeriesId?.Trim() is { Length: > 0 } seriesId
            && seriesId != ContentId && SeasonNumber is { } season
            ? new SeriesDetailEntry(seriesId, season, Type == "episode" ? ContentId : null)
            : null;

    /// <summary>
    /// The server's series_title: an episode's series, or the series that owns an extra (silo-server sets it only for a
    /// series' extras, never a movie's). The player's eyebrow names it (TvPlayerScreen.kt tvPlayerEyebrow).
    /// </summary>
    public string? SeriesTitle { get; init; }

    /// <summary>
    /// This title with the watched state of a later read: Resume, time left and Start Over follow it. Text, files and tracks
    /// stay, and so do the other flags and playback choices, which may be newer than that read.
    /// </summary>
    /// <param name="keepPlayed">A write is on its way: its flag stays.</param>
    public ItemDetail WithWatchedState(ItemDetail read, bool keepPlayed = false) => this with
    {
        Flags = keepPlayed ? Flags : Flags with { Played = read.Flags.Played },
        ResumeSeconds = read.ResumeSeconds,
        PlaybackPositionSeconds = read.PlaybackPositionSeconds,
        LastFileId = read.LastFileId,
        LastEditionKey = read.LastEditionKey,
    };

    /// <summary>This title with the files and tracks of a later read, after the viewer chose other ones.</summary>
    internal ItemDetail WithTracks(ItemDetail read) => this with
    {
        Files = read.Files,
        LastFileId = read.LastFileId,
        LastEditionKey = read.LastEditionKey,
        EffectiveSubtitleLanguage = read.EffectiveSubtitleLanguage,
        EffectiveSubtitleMode = read.EffectiveSubtitleMode,
        EffectiveShowForcedSubtitles = read.EffectiveShowForcedSubtitles,
        EffectiveSubtitleTrackSignature = read.EffectiveSubtitleTrackSignature,
    };
}

/// <summary>
/// The lists of files of a loaded title, which stay in Rust as the server wrote them until something plays or lists them:
/// Home loads many titles it only shows.
/// </summary>
internal sealed class TitleFiles(BaleCorePage title)
{
    private readonly Lazy<CatalogItemDetail?> _lists = new(title.Playback);

    /// <summary>The title itself.</summary>
    public BaleCorePage Title { get; } = title;

    public IReadOnlyList<FileVersion>? Versions => _lists.Value?.Versions;

    public IReadOnlyList<PlaybackVariant>? PlaybackVariants => _lists.Value?.PlaybackVariants;
}

/// <summary>One external rating: the source's mark ("TMDB", "IMDb") and its score as the source writes it ("8.3").</summary>
public sealed record DisplayRating(string Source, string Name, string Display);

/// <summary>The viewer's own flags on a title.</summary>
public sealed record ItemFlags(bool InWatchlist, bool IsFavorite, bool Played);

/// <param name="Role">The first character played, or the crew job.</param>
public sealed record CastMember(string Name, string? Role, Uri? PhotoUrl)
{
    public string? PersonId { get; init; }
}

public sealed record DetailFact(string Label, string Value);

/// <summary>
/// A local extra or YouTube video, in TrailerRail.kt's local-first, deduplicated order. <paramref name="Source"/> is
/// where its video lives; <see cref="TrailerLaunch"/> decides what selecting the card does.
/// </summary>
public sealed record TrailerCard(string Key, string Title, string? Secondary, Uri? ThumbnailUrl, TrailerSource Source);

/// <summary>A combined Series-page entry, including the one-shot rail selection (TvItemDetailScreen).</summary>
public sealed record SeriesDetailEntry(string SeriesId, long SeasonNumber, string? EpisodeId);

public sealed record SeasonChoice(long Number, string Title, long EpisodeCount)
{
    public string ContentId { get; init; } = string.Empty;

    public bool Played { get; init; }

    /// <summary>Season.isSpecialsForDisplay: the server's is_specials flag or season zero.</summary>
    public bool IsSpecials { get; init; }

    public RustSeasonTab Tab { get; init; } = new(string.Empty, string.Empty, 0, string.Empty);
}

/// <summary>An episode card on the series page (TvDetailEpisodeRail), and the hero it shows when focused.</summary>
public sealed record EpisodeCard(
    string ContentId,
    long SeasonNumber,
    long EpisodeNumber,
    string Title,
    string? Overview,
    Uri? StillUrl,
    DateOnly? AirDate,
    long? RuntimeMinutes,
    double? Progress,
    bool Played)
{
    private static readonly System.Globalization.CultureInfo English = System.Globalization.CultureInfo.GetCultureInfo("en-US");

    public double? ResumeSeconds { get; init; }
    public double? DurationSeconds { get; init; }

    public bool IsInProgress { get; init; }

    [JsonInclude]
    internal double? PositionSeconds { get; init; }

    /// <summary>The last episode this row's file plays (episode_number_end); null for a single episode.</summary>
    public long? EpisodeNumberEnd { get; init; }

    /// <summary>The later episodes folded into this row (spanned_episodes); they have no rows of their own.</summary>
    public IReadOnlyList<SpannedEpisodeInfo> SpannedEpisodes { get; init; } = [];

    /// <summary>The last episode number this row plays: its range end, else its own number.</summary>
    public long LastEpisodeNumber => EpisodeNumberEnd is { } end && end > EpisodeNumber ? end : EpisodeNumber;

    /// <summary>"S12E15" or "S12E15–E16".</summary>
    public string Code => EpisodeCode.Format(SeasonNumber, EpisodeNumber, EpisodeNumberEnd);

    /// <summary>True when this row plays <paramref name="contentId"/>: its own id or a folded episode's.</summary>
    public bool Plays(string? contentId) =>
        !string.IsNullOrEmpty(contentId) && (ContentId == contentId
            || SpannedEpisodes.Any(spanned => spanned.ContentId == contentId));

    public CardArt? RailArtwork(ItemDetail? series, bool showTitleArt, EpisodeImagePreference preference)
    {
        // Android EpisodeSpoilers.isUnwatched treats positive position or an explicit in-progress flag as started.
        bool started = Played || IsInProgress || (PositionSeconds ?? Progress) > 0;
        if (StillUrl is { } still && (preference != EpisodeImagePreference.HideUnwatched || started))
            return new(still, ArtKind.Still);

        if (showTitleArt)
        {
            return series?.LogoUrl is { } logo
                ? new(logo, ArtKind.Logo, series.SeriesPosterUrl, series.EpisodeRailBackdropUrl)
                : null;
        }
        // Title art off (owner 12-12): step 2 without the logo, the wide art blurred and dimmed; none, the empty card.
        return series?.EpisodeRailBackdropUrl is { } wide
            ? new(wide, ArtKind.BlurredWide, null, wide)
            : null;
    }

    /// <summary>CatalogModels.withWatched clears resume state for either watched direction.</summary>
    public EpisodeCard WithPlayed(bool played) => this with
    {
        Played = played,
        Progress = null,
        ResumeSeconds = null,
        IsInProgress = false,
        PositionSeconds = null,
    };

    /// <summary>"S01E02 · Pilot", or the code alone (EpisodeCardCaption.title).</summary>
    public string Caption
    {
        get
        {
            var code = Code;
            return string.IsNullOrWhiteSpace(Title) ? code : $"{code} · {Title.Trim()}";
        }
    }

    /// <summary>"Aug 13, 1997  ·  22m" under the caption (EpisodeCardCaption.metadata).</summary>
    public string CaptionMeta => string.Join("  ·  ", new[] { Date, ShortRuntime }.OfType<string>());

    /// <summary>The hero's facts while the episode has focus (TvDetailMetadata.seriesEpisodeFactsLine).</summary>
    public IReadOnlyList<string> HeroFacts => new[] { Date, Browse.BrowseFeed.Runtime(RuntimeMinutes) }.OfType<string>().ToList();

    /// <summary>"Pilot · While the boys…": the hero synopsis names the episode first.</summary>
    public string HeroSynopsis => HeroMetadata.EpisodeSynopsis(Title, Overview);

    private string? Date => AirDate?.ToString("MMM d, yyyy", English);

    private string? ShortRuntime => RuntimeMinutes switch
    {
        null or <= 0 => null,
        >= 60 => $"{RuntimeMinutes / 60}h {RuntimeMinutes % 60}m",
        _ => $"{RuntimeMinutes}m",
    };
}

/// <summary>The season's suggested target, as TvItemDetailViewModel.resolveNextUpEpisode chooses it.</summary>
public static class DetailEpisodes
{
    public static EpisodeCard? NextUp(IReadOnlyList<EpisodeCard> episodes) =>
        episodes.FirstOrDefault(episode => episode.IsInProgress)
        ?? episodes.FirstOrDefault(episode => !episode.Played)
        ?? episodes.FirstOrDefault();

    /// <summary>
    /// The row that plays <paramref name="contentId"/>: the row itself, or the multi-episode row a folded episode
    /// lives in (the server gives folded episodes no rows; Apple 45978a13 selects the row that plays it).
    /// </summary>
    public static EpisodeCard? Playing(IEnumerable<EpisodeCard> episodes, string? contentId)
    {
        if (string.IsNullOrEmpty(contentId)) return null;
        EpisodeCard? folded = null;
        foreach (var episode in episodes)
        {
            if (episode.ContentId == contentId) return episode;
            if (folded is null && episode.Plays(contentId)) folded = episode;
        }
        return folded;
    }

    /// <summary>
    /// An episode's detail with the range its season's list gives it ("E15–E16"): the detail itself lacks
    /// episode_number_end, and the player names the episode by it.
    /// </summary>
    public static ItemDetail WithRange(ItemDetail detail, IEnumerable<EpisodeCard> episodes) =>
        detail.Type == "episode" && episodes.FirstOrDefault(row => row.ContentId == detail.ContentId)?.EpisodeNumberEnd is { } end
            ? detail with { EpisodeNumberEnd = end } : detail;
}

/// <summary>A later episode a multi-episode file plays (spanned_episodes).</summary>
public sealed record SpannedEpisodeInfo(string ContentId, long EpisodeNumber, string Title, string? Overview);

/// <summary>The More menu's type-specific watched verbs (TvItemDetailScreen.watchedMarkLabel / watchedUnmarkLabel).</summary>
public static class DetailActions
{
    public static string WatchedLabel(string type, bool played)
    {
        var kind = type switch
        {
            "series" => "Series",
            "season" => "Season",
            "episode" => "Episode",
            "movie" => "Movie",
            _ => "as",
        };
        return $"Mark {kind} {(played ? "Unwatched" : "Watched")}";
    }
}

/// <summary>The no-logo title treatment from TvDetailHero.splitDisplayTitle.</summary>
public static class DetailTitle
{
    public static (string Title, string? Subtitle) Split(string title)
    {
        foreach (var separator in new[] { ": ", " — ", " – ", " - " })
        {
            var index = title.IndexOf(separator, StringComparison.Ordinal);
            if (index <= 0)
            {
                continue;
            }

            var head = title[..index].Trim();
            var tail = title[(index + separator.Length)..].Trim();
            if (head.Length > 0 && tail.Length > 0)
            {
                return (head, tail);
            }
        }

        return (title, null);
    }
}

/// <summary>Play button wording, as TvItemDetailScreen.playButtonLabel words it.</summary>
public static class PlayLabel
{
    /// <summary>"Play S01E02" / "Resume S01E02" for a series' active episode, else "Play" or "Resume 12:34".</summary>
    public static string For(ItemDetail detail, EpisodeCard? episode, ItemDetail? episodeDetail = null,
        PlaybackSelection? selection = null) => ForResume(detail, episode, ResumeFor(detail, episode, episodeDetail, selection));

    internal static string ForResume(ItemDetail detail, EpisodeCard? episode, double? resume)
    {
        if (detail.PlaysEpisodes && episode is not null)
        {
            var code = EpisodeCode.Format(detail.IsSeries ? episode.SeasonNumber : null, episode.EpisodeNumber, episode.EpisodeNumberEnd);
            return $"{(resume is > 0 ? "Resume" : "Play")} {code}";
        }

        return resume is > 0 ? $"Resume {Clock(resume.Value)}" : "Play";
    }

    /// <summary>Container progress must never leak into an episode's Play or Start Over (TvItemDetailScreen.HeroActionRow).</summary>
    public static double? ResumeFor(ItemDetail detail, EpisodeCard? episode, ItemDetail? episodeDetail = null,
        PlaybackSelection? selection = null)
    {
        var playable = detail.PlaysEpisodes ? episodeDetail : detail;
        // The episode card's own time: marking it watched clears the card, not the detail read earlier.
        var resume = detail.PlaysEpisodes ? episode?.ResumeSeconds : detail.ResumeSeconds;
        return resume is not null && playable is not null && StartOverrideFor(playable, selection) == 0 ? null : resume;
    }

    /// <summary>DetailResume.kt: another edition or presentation has a different playback clock.</summary>
    public static double? StartOverrideFor(ItemDetail playable, PlaybackSelection? selection)
    {
        if (playable.LastFileId is null && playable.LastEditionKey is null) return null;
        var shown = PlaybackFormatting.SelectDisplayVersion(playable, selection ?? PlaybackSelection.Auto);
        if (shown is null) return null;
        var last = playable.LastFileId is { } id ? playable.Versions.FirstOrDefault(file => file.FileId == id) : null;
        if (last is not null && last.FileId != shown.FileId)
        {
            if ((last.PresentationPartIndex ?? 1) != (shown.PresentationPartIndex ?? 1)) return 0;
            if ((IsMultipart(last) || IsMultipart(shown)) && last.PresentationGroupKey != shown.PresentationGroupKey) return 0;
        }

        if (last is null && playable.LastEditionKey is null) return null;
        var savedKey = last is null ? playable.LastEditionKey : last.EditionKey;
        // Same normalization as formatting::edition_key.
        return (savedKey?.Trim() ?? "") == (shown.EditionKey?.Trim() ?? "") ? null : 0;

        static bool IsMultipart(FileVersion file) => file.PresentationPartTotal > 1 || file.PresentationPartIndex > 1;
    }

    /// <summary>"1:02:05" over an hour, "12:34" under.</summary>
    internal static string Clock(double seconds)
    {
        var total = (long)Math.Round(seconds);
        var hours = total / 3600;
        var minutes = total % 3600 / 60;
        var secs = total % 60;
        return hours > 0 ? $"{hours}:{minutes:00}:{secs:00}" : $"{minutes}:{secs:00}";
    }
}
