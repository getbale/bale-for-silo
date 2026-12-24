// The C# originals of what a title's page reads, before the Rust port (docs/rust-port.md, "Page data"), for differential
// tests only: DetailFeed's reads with all they made of the answers. Left out: the marquee line, which nothing showed.
using System.Globalization;
using Bale.Core.Api;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests.Reference;

/// <summary>A season with its tab, which only the page's drawing shows.</summary>
internal sealed record SeasonReference(SeasonChoice Choice, RustSeasonTab Tab);

/// <summary>An episode with what the choice of an episode and its card's art go by.</summary>
internal sealed record EpisodeReference(EpisodeCard Card, bool IsInProgress, double? PositionSeconds);

/// <summary>A series' art, for the cards of its episodes.</summary>
internal sealed record SeriesArtReference(Uri? Logo, Uri? Poster, Uri? Backdrop);

internal sealed partial class TitleLoaderReference(SiloApiClient api, BrowseFeed browse, int backdropWidth = 1920)
{
    private const int LogoWidth = 650;
    private const int PhotoWidth = 200;
    private const int StillWidth = 360;

    public static TitleLoaderReference Of(SiloClient client) => new(GeneratedClient.Of(client), client.Browse);

    public async Task<ItemDetail> LoadAsync(string contentId, CancellationToken cancellationToken = default) =>
        (await PageAsync(contentId, cancellationToken).ConfigureAwait(false)).Title;

    /// <summary>The title, and its series' art, which only the drawing of its page needs.</summary>
    public async Task<(ItemDetail Title, SeriesArtReference Art)> PageAsync(string contentId, CancellationToken cancellationToken = default)
    {
        var item = await api.Api.V2.Catalog.Items[contentId].GetAsync(config =>
        {
            config.QueryParameters.BackdropWidth = backdropWidth;
            config.QueryParameters.LogoWidth = LogoWidth;
            config.QueryParameters.PhotoWidth = PhotoWidth;
            config.QueryParameters.StillWidth = StillWidth;
        }, cancellationToken).ConfigureAwait(false)
            ?? throw new InvalidOperationException($"The server returned no detail for {contentId}.");
        var isSeries = item.Type == "series";
        return (ToDetail(item), new(browse.Resolve(item.LogoUrl),
            browse.Resolve(isSeries ? item.PosterUrl : item.SeriesPosterUrl),
            browse.Resolve(isSeries ? item.BackdropUrl : item.SeriesBackdropUrl)));
    }

    /// <summary>
    /// A series' seasons in display order (CatalogModels.kt sortedForDisplay): Specials first as season
    /// zero, then numbered seasons ascending, matching the server, web and the other Silo clients.
    /// </summary>
    public async Task<IReadOnlyList<SeasonReference>> SeasonsAsync(string seriesId, CancellationToken cancellationToken = default)
    {
        var seasons = await api.Api.V2.Catalog.Series[seriesId].Seasons.GetAsync(cancellationToken: cancellationToken).ConfigureAwait(false);
        return (seasons?.Items ?? [])
            .Where(season => season.SeasonNumber is not null)
            .Select(season => new SeasonReference(new SeasonChoice(
                season.SeasonNumber!.Value,
                season.SeasonNumber == 0 ? "Specials" : $"Season {season.SeasonNumber}",
                season.EpisodeCount ?? 0)
            {
                ContentId = season.ContentId ?? string.Empty,
                Played = season.UserData?.Played == true,
                IsSpecials = season.IsSpecials == true || season.SeasonNumber == 0,
            }, SeasonTabPresentation.For(season.SeasonNumber == 0 ? "Specials" : $"Season {season.SeasonNumber}", season)))
            .OrderByDescending(season => season.Choice.IsSpecials)
            .ThenBy(season => season.Choice.Number)
            .ThenBy(season => season.Choice.Title, StringComparer.Ordinal)
            .ThenBy(season => season.Choice.ContentId, StringComparer.Ordinal)
            .ToList();
    }

    public async Task<IReadOnlyList<EpisodeReference>> EpisodesAsync(string seriesId, long seasonNumber, CancellationToken cancellationToken = default)
    {
        var episodes = await api.Api.V2.Catalog.Series[seriesId].Seasons[seasonNumber].Episodes.GetAsync(config =>
        {
            config.QueryParameters.StillWidth = StillWidth;
        }, cancellationToken).ConfigureAwait(false);
        return (episodes?.Items ?? []).Select(episode => new EpisodeReference(ToEpisode(episode, seasonNumber),
            episode.UserData?.IsInProgress == true, episode.UserData?.PositionSeconds)).ToList();
    }

    private EpisodeCard ToEpisode(Episode episode, long seasonNumber)
    {
        var number = episode.EpisodeNumber ?? 0;
        var data = episode.UserData;
        var progress = data?.PositionSeconds is > 0 && data.DurationSeconds is > 0
            ? Math.Min(1, data.PositionSeconds.Value / data.DurationSeconds.Value)
            : (double?)null;

        return new EpisodeCard(
            episode.ContentId ?? string.Empty,
            seasonNumber,
            number,
            episode.Title ?? string.Empty,
            episode.Overview,
            browse.Resolve(episode.StillUrl),
            episode.AirDate is { } aired ? new DateOnly(aired.Year, aired.Month, aired.Day) : null,
            episode.Runtime is > 0 ? episode.Runtime : null,
            progress,
            data?.Played == true)
        {
            DurationSeconds = data?.DurationSeconds,
            ResumeSeconds = ResumePosition(data?.PositionSeconds, data?.DurationSeconds),
            EpisodeNumberEnd = episode.EpisodeNumberEnd is { } end && end > number ? end : null,
            SpannedEpisodes = (episode.SpannedEpisodes ?? [])
                .Where(spanned => !string.IsNullOrWhiteSpace(spanned.ContentId))
                .Select(spanned => new SpannedEpisodeInfo(spanned.ContentId!, spanned.EpisodeNumber ?? 0,
                    spanned.Title ?? string.Empty, spanned.Overview))
                .ToArray(),
        };
    }

    /// <summary>Ignore the opening 30 seconds and final five, as TvItemDetailScreen.resumePositionSeconds does.</summary>
    private static double? ResumePosition(double? position, double? duration) =>
        position is > 30 && duration is > 0 && double.IsFinite(position.Value) && double.IsFinite(duration.Value)
            && position < duration - 5 ? position : null;

    internal ItemDetail ToDetail(CatalogItemDetail item)
    {
        var type = item.Type ?? string.Empty;
        var isEpisode = type == "episode";
        var isSeries = type == "series";

        return TitleFilesReference.Of(item).On(new ItemDetail(
            item.ContentId ?? string.Empty,
            type,
            isEpisode && !string.IsNullOrEmpty(item.SeriesTitle) ? item.SeriesTitle! : item.Title ?? string.Empty,
            isEpisode ? item.Title : null,
            browse.Resolve(item.LogoUrl),
            browse.Resolve(isEpisode ? item.SeriesBackdropUrl ?? item.BackdropUrl : item.BackdropUrl),
            string.IsNullOrWhiteSpace(item.Tagline) ? null : item.Tagline,
            item.Overview,
            SourceTokens(item),
            string.IsNullOrWhiteSpace(item.ContentRating) ? null : item.ContentRating!.Trim(),
            Facts(item),
            QualityBadges(item.OverlaySummary),
            isSeries ? StarringCredit(item) : DirectorCredit(item),
            (item.Cast ?? [])
                .Where(credit => !string.IsNullOrWhiteSpace(credit.Name))
                .Select(credit => new CastMember(credit.Name!.Trim(), FirstRole(credit.Character), browse.Resolve(credit.PhotoUrl)) { PersonId = credit.PersonId?.Trim() })
                .ToList(),
            isSeries ? item.ContentId : item.SeriesId,
            item.PlayContentId ?? item.ContentId ?? string.Empty,
            item.PlaySeasonNumber,
            // TvItemDetailScreen.HeroActionRow takes a container's resume only for leaf items.
            isSeries || type == "season" ? null : ResumePosition(item.UserData?.PositionSeconds, item.UserData?.DurationSeconds),
            new ItemFlags(
                item.UserState?.InWatchlist == true,
                item.UserState?.IsFavorite == true,
                item.UserState?.Played == true),
            Ratings(item))
        {
            DurationSeconds = item.DurationSeconds ?? item.UserData?.DurationSeconds,
            Genres = (item.Genres ?? []).Where(genre => !string.IsNullOrWhiteSpace(genre)).ToList(),
            CompactEpisodeFacts = isEpisode
                ? HeroMetadataReference.Facts(type, item.Year, item.Runtime, airDate: item.AirDate ?? item.ReleaseDate) : null,
            SeriesTitle = string.IsNullOrWhiteSpace(item.SeriesTitle) ? null : item.SeriesTitle.Trim(),
            SeasonNumber = item.SeasonNumber,
            EpisodeNumber = item.EpisodeNumber,
            Year = item.Year,
            PlaybackPositionSeconds = isSeries || type == "season" ? null : item.UserData?.PositionSeconds,
            Trailers = Trailers(item),
            Details = DetailFacts(item),
        });
    }

    /// <summary>
    /// The server's chosen, formatted ratings when it sends them; from an older server, IMDb then
    /// TMDB from the raw scores, never Rotten Tomatoes (ExternalRatings.forTitle).
    /// </summary>
    internal static IReadOnlyList<DisplayRating> Ratings(CatalogItemDetail item)
    {
        if (item.Ratings is { } ratings)
        {
            return ratings
                .Where(rating => !string.IsNullOrWhiteSpace(rating.Name) && !string.IsNullOrWhiteSpace(rating.Display))
                .Select(rating => new DisplayRating(rating.Source ?? string.Empty, rating.Name!, rating.Display!))
                .ToList();
        }

        return HeroMetadataReference.RawRatings(item.RatingImdb, item.RatingTmdb);
    }

    internal static IReadOnlyList<string> SourceTokens(CatalogItemDetail item) =>
        item.Type == "episode"
            ? EpisodeTokens(item.SeasonNumber, item.EpisodeNumber,
                item.Genres?.FirstOrDefault(genre => !string.IsNullOrWhiteSpace(genre)))
            : HeroMetadata.SourceTokens(item.Type, item.Genres);

    private static IReadOnlyList<string> EpisodeTokens(long? season, long? episode, string? genre) => new[]
    {
        season is null ? null : season == 0 ? "Specials" : $"Season {season}",
        episode is > 0 ? $"Episode {episode}" : null,
        genre,
    }.OfType<string>().ToList();

    internal static IReadOnlyList<string> Facts(CatalogItemDetail item) =>
        HeroMetadataReference.Facts(item.Type, item.Year, item.Runtime, item.SeasonCount);

    /// <summary>The quality chips after the facts: "4K"/"HD", "HDR"/"DOLBY VISION", "5.1"/"7.1".</summary>
    internal static IReadOnlyList<string> QualityBadges(CatalogItemOverlay? overlay)
    {
        var badges = new List<string>();
        switch (overlay?.Resolution)
        {
            case "2160p":
                badges.Add("4K");
                break;
            case "1080p" or "720p":
                badges.Add("HD");
                break;
        }

        var hdr = overlay?.Hdr ?? string.Empty;
        if (hdr.Contains("DV", StringComparison.OrdinalIgnoreCase))
        {
            badges.Add("DOLBY VISION");
        }
        else if (hdr.Length > 0)
        {
            badges.Add("HDR");
        }

        if (overlay?.AudioChannels is "5.1" or "7.1")
        {
            badges.Add(overlay.AudioChannels);
        }

        return badges;
    }

    /// <summary>Up to three distinct cast names (TvItemDetailScreen.seriesStarringCredit).</summary>
    internal static string? StarringCredit(CatalogItemDetail item)
    {
        var names = CastNames(item).Take(3).ToList();
        return names.Count == 0 ? null : "Starring " + string.Join(", ", names);
    }

    internal static string? DirectorCredit(CatalogItemDetail item)
    {
        var directors = (item.Crew ?? [])
            .Where(credit => string.Equals(credit.Job, "Director", StringComparison.OrdinalIgnoreCase) && !string.IsNullOrWhiteSpace(credit.Name))
            .Select(credit => credit.Name!.Trim())
            .Distinct()
            .Take(2)
            .ToList();
        return directors.Count == 0 ? null : "Directed by " + string.Join(", ", directors);
    }

    /// <summary>Servers list every voice a person plays as "Stan Marsh|Eric Cartman"; show the first.</summary>
    internal static string? FirstRole(string? character) =>
        character?.Split('|').Select(role => role.Trim()).FirstOrDefault(role => role.Length > 0);

    /// <summary>TrailerRail.kt: local files first, then supported remote videos, preserving server rank.</summary>
    internal IReadOnlyList<TrailerCard> Trailers(CatalogItemDetail item)
    {
        var local = (item.Extras ?? []).Select(extra => new TrailerCard(
            "local:" + extra.ContentId,
            ExtraTitle(extra.Title, extra.Kind),
            extra.DurationSeconds is > 0 ? PlayLabel.Clock(extra.DurationSeconds.Value) : null,
            browse.Resolve(extra.StillUrl),
            new LocalExtraSource(extra.ContentId ?? string.Empty,
                extra.FileId is long file && file > 0 ? file.ToString(CultureInfo.InvariantCulture) : null)));
        var remote = (item.Videos ?? [])
            .Where(video => string.Equals(video.Site, "youtube", StringComparison.OrdinalIgnoreCase) && !string.IsNullOrWhiteSpace(video.SiteKey))
            .Select(video => new TrailerCard(
                $"remote:{video.Site}:{video.SiteKey}",
                ExtraTitle(video.Name, video.Kind),
                "YouTube",
                new Uri($"https://i.ytimg.com/vi/{Uri.EscapeDataString(video.SiteKey!)}/hqdefault.jpg"),
                new RemoteVideoSource(video.Site!, video.SiteKey!)));
        return local.Concat(remote).DistinctBy(card => card.Key).ToList();
    }

    private static string ExtraTitle(string? title, string? kind)
    {
        if (!string.IsNullOrWhiteSpace(title))
        {
            return title.Trim();
        }

        return kind?.ToLowerInvariant() switch
        {
            "behind_the_scenes" or "behind-the-scenes" => "Behind the Scenes",
            "deleted_scene" or "deleted-scene" => "Deleted Scene",
            null or "" => "Extra",
            var other => CultureInfo.InvariantCulture.TextInfo.ToTitleCase(other.Replace('_', ' ').Replace('-', ' ').Trim()),
        };
    }

    /// <summary>DetailFacts.kt: labels, whole jobs, sorted credits, three-name limits, full genres and written-out dates.</summary>
    internal static IReadOnlyList<DetailFact> DetailFacts(CatalogItemDetail item)
    {
        var facts = new List<DetailFact>();
        var crew = item.Crew ?? [];
        static bool HasJob(CrewCredit member, string job) => string.Equals(member.Job?.Trim(), job, StringComparison.OrdinalIgnoreCase);
        void Credits(string label, params string[] jobs)
        {
            var names = crew.Where(member => jobs.Any(job => HasJob(member, job)))
                .Select(member => member.Name?.Trim()).OfType<string>().Where(name => name.Length > 0)
                .Distinct().Order(StringComparer.Ordinal).ToList();
            if (names.Count > 0)
            {
                facts.Add(new DetailFact(label, string.Join(", ", names)));
            }
        }

        void Names(string label, IEnumerable<string>? values, int limit = 3)
        {
            var names = values?.Where(value => !string.IsNullOrWhiteSpace(value)).Take(limit).ToList() ?? [];
            if (names.Count > 0)
            {
                facts.Add(new DetailFact(label, string.Join(", ", names)));
            }
        }

        void Date(string label, Date? date)
        {
            if (date is { } value)
            {
                facts.Add(new DetailFact(label, new DateOnly(value.Year, value.Month, value.Day).ToString("MMMM d, yyyy", CultureInfo.GetCultureInfo("en-US"))));
            }
        }

        Credits("Director", "director");
        Credits(crew.Any(member => HasJob(member, "screenplay")) ? "Writer" : "Written by", "writer", "screenplay", "story", "teleplay");
        // Owner decision 28 (ui-pages.md B.1 Details section): the whole cast, top-billed first, so the names the
        // details line cuts short are readable in full.
        Names("Starring", CastNames(item), int.MaxValue);
        Names("Studio", item.Studios);
        Names("Network", item.Networks);
        Names("Country", item.Countries);
        Names("Genres", item.Genres, int.MaxValue);
        if (string.Equals(item.Type, "episode", StringComparison.OrdinalIgnoreCase))
        {
            Date("Aired", item.AirDate ?? item.ReleaseDate);
        }
        else
        {
            Date("Released", item.ReleaseDate);
            Date("First Aired", item.FirstAirDate);
            Date("Last Aired", item.LastAirDate);
        }

        return facts;
    }

    /// <summary>The cast's distinct names in billing order.</summary>
    internal static IEnumerable<string> CastNames(CatalogItemDetail item) => (item.Cast ?? [])
        .OrderBy(credit => credit.Order ?? long.MaxValue)
        .Select(credit => credit.Name?.Trim())
        .OfType<string>()
        .Where(name => name.Length > 0)
        .Distinct();
}
