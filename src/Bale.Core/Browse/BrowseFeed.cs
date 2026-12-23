using System.Globalization;
using Bale.Core.Api;
using Bale.Core.Api.Models;
using Bale.Core.Native;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Browse;

/// <summary>
/// What browsing needs beside its rows and grids (<see cref="LandingFeed"/>, <see cref="GridFeed"/>): the profile's libraries,
/// a Home dismissal, the makers of collections, and a title as the card of a title page.
/// </summary>
public sealed class BrowseFeed
{
    private readonly BaleCoreApi _native;
    private readonly SiloApiClient _api;
    private readonly Uri _server;

    /// <param name="api">For what a title page still reads in C#: <see cref="ShownLibrariesAsync"/> and <see cref="CollectionOwnersAsync"/>.</param>
    internal BrowseFeed(BaleCoreApi native, SiloApiClient api, Uri server)
    {
        _native = native;
        _api = api;
        _server = server;
    }

    /// <summary>The viewer's profile: its own personal collections get no "by Name" line.</summary>
    public Func<string?> ActiveProfileId { get; init; } = () => null;

    /// <summary>
    /// The libraries TV shows the profile, by id with their type (TvMediaTypeFilters.kt UserLibrary.visibleOnTv: never an
    /// ebook library); null when the list can't be read.
    /// </summary>
    internal async Task<IReadOnlyDictionary<string, string>?> ShownLibrariesAsync(CancellationToken cancellationToken)
    {
        try
        {
            var response = await _api.Api.V2.User.Libraries.GetAsync(cancellationToken: cancellationToken).ConfigureAwait(false);
            var shown = new Dictionary<string, string>(StringComparer.Ordinal);
            foreach (var library in response?.Items ?? [])
            {
                if (!string.IsNullOrWhiteSpace(library.Id) && IsVisibleTvType(library.Type, showAudiobooks: true))
                {
                    shown.TryAdd(library.Id, library.Type ?? string.Empty);
                }
            }

            return shown;
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            throw;
        }
        catch (ApiException ex) when (ex.ResponseStatusCode == 401)
        {
            throw;
        }
        catch
        {
            // Unknown: Home holds server collections back (TvHomeSections.withTvShownCollections), and a title page
            // keeps the collections row it shows (TvItemDetailViewModel.loadCollections).
            return null;
        }
    }

    private async Task<CollectionOwners> OwnersAsync(string? activeProfile, CancellationToken cancellationToken)
    {
        try
        {
            var response = await _api.Api.V2.Profiles.GetAsync(cancellationToken: cancellationToken).ConfigureAwait(false);
            var names = new Dictionary<string, string>(StringComparer.Ordinal);
            foreach (var profile in response?.Items ?? [])
            {
                if (!string.IsNullOrWhiteSpace(profile.Id) && !string.IsNullOrWhiteSpace(profile.Name)) names[profile.Id] = profile.Name;
            }

            return new CollectionOwners(activeProfile, names);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            throw;
        }
        catch (ApiException ex) when (ex.ResponseStatusCode == 401)
        {
            throw;
        }
        catch
        {
            // A maker this device has no name for simply gets no byline.
            return new CollectionOwners(activeProfile, new Dictionary<string, string>());
        }
    }

    /// <summary>The makers <paramref name="cards"/> can name; the profile list is read only for another profile's collection.</summary>
    internal Task<CollectionOwners> CollectionOwnersAsync(IEnumerable<SectionCollectionCard> cards, CancellationToken cancellationToken)
    {
        var activeProfile = ActiveProfileId();
        return CollectionRows.NeedsOwners(cards, activeProfile)
            ? OwnersAsync(activeProfile, cancellationToken)
            : Task.FromResult(new CollectionOwners(activeProfile, new Dictionary<string, string>()));
    }

    /// <summary>HomeSectionsV2Api.kt sends only the observed progress stamp or the Next Up series ID.</summary>
    public Task DismissFromHomeAsync(MediaCard card, CancellationToken cancellationToken = default)
    {
        var dismissal = HomeCardDismissal.For(card)
            ?? throw new ArgumentException("A Home dismissal needs its observed progress stamp or series ID.", nameof(card));
        if (string.IsNullOrWhiteSpace(card.ContentId))
        {
            throw new ArgumentException("A Home dismissal needs a content ID.", nameof(card));
        }

        return _native.RunAsync("landing.dismiss", cancellationToken, json =>
        {
            json.WriteString("surface", dismissal.Surface);
            json.WriteString("id", card.ContentId);
            json.WriteStartObject("body");
            if (card.ProgressUpdatedAt is { } stamp) json.WriteString("progress_updated_at", stamp);
            else json.WriteString("series_id", card.SeriesId);
            json.WriteEndObject();
        });
    }

    internal static bool IsVisibleTvType(string? type, bool showAudiobooks) => type?.Trim().ToLowerInvariant() switch
    {
        // TvMediaTypeFilters.kt / MediaMode.kt: TV has no ebook, comic or manga reader.
        "ebook" or "ebooks" or "book" or "books" or "comic" or "comics" or "manga" or "reading" => false,
        "audiobook" or "audiobooks" => showAudiobooks,
        _ => true,
    };

    /// <summary>The libraries this profile can see, grouped into the top bar's content-type tabs.</summary>
    public async Task<IReadOnlyList<LibraryTab>> LoadLibraryTabsAsync(CancellationToken cancellationToken = default)
    {
        var libraries = await _native.CallAsync("account.libraries", BaleCoreApiJson.Default.UserLibraryArray, cancellationToken).ConfigureAwait(false);
        return LibraryTabs.From(libraries ?? []);
    }

    /// <summary>CardWatchStatus.of: a count only for a started, unfinished series or season; never on a watched one.</summary>
    internal static int? EpisodesLeft(CatalogItemUserState? state) =>
        state is { Played: not true, WatchedCount: > 0, UnplayedCount: > 0 and var left } ? (int)Math.Min(left, 9999) : null;

    /// <summary>A title as a poster card.</summary>
    internal MediaCard ToCard(CatalogItem item)
    {
        var isEpisode = item.Type == "episode";
        var title = isEpisode && !string.IsNullOrEmpty(item.SeriesTitle) ? item.SeriesTitle! : item.Title ?? string.Empty;
        return new MediaCard(
            item.ContentId ?? string.Empty,
            item.Type ?? string.Empty,
            title,
            Subtitle(item, isEpisode),
            Resolve(isEpisode ? item.SeriesPosterUrl ?? item.PosterUrl : item.PosterUrl),
            Resolve(isEpisode ? item.SeriesBackdropUrl ?? item.BackdropUrl : item.BackdropUrl),
            Resolve(item.LogoUrl),
            item.Overview,
            Meta(item),
            Progress(item),
            RemainingMinutes(item),
            item.PlayContentId,
            item.SeriesId,
            Badges(item.OverlaySummary, item.ContentRating),
            item.Type == "episode" && item.SeasonNumber is { } season && item.EpisodeNumber is { } episode ? Detail.EpisodeCode.Format(season, episode) : null,
            item.Type == "episode" ? item.Title : null,
            Runtime(item.Runtime))
        {
            Flags = new Detail.ItemFlags(item.UserState?.InWatchlist == true, item.UserState?.IsFavorite == true, item.UserState?.Played == true),
            PositionSeconds = item.PositionSeconds,
            EpisodesLeft = EpisodesLeft(item.UserState),
            ProgressUpdatedAt = item.ProgressUpdatedAt,
            ContentRating = string.IsNullOrWhiteSpace(item.ContentRating) ? null : item.ContentRating!.Trim().ToUpperInvariant(),
            MarqueeFacts = MarqueeFacts(item, isEpisode),
            CompactMetadata = Detail.HeroMetadata.FromCard(item),
            Rating = isEpisode ? null : Detail.DetailFeed.OutOfTen("imdb", "IMDb", item.RatingImdb) ?? Detail.DetailFeed.OutOfTen("tmdb", "TMDB", item.RatingTmdb),
            Genre = isEpisode ? null : (item.Genres ?? []).FirstOrDefault(genre => !string.IsNullOrWhiteSpace(genre)),
            SpecBadges = SpecBadges(item.OverlaySummary),
            OverlayResolution = item.OverlaySummary?.Resolution,
            OverlayAudioChannels = item.OverlaySummary?.AudioChannels,
            OverlayValues = CardOverlayValues.FromCatalog(item),
        };
    }

    private static IReadOnlyList<string> MarqueeFacts(CatalogItem item, bool isEpisode)
    {
        var facts = new List<string>();
        if (isEpisode)
        {
            if (EpisodeTag(item.SeasonNumber, item.EpisodeNumber) is { } tag)
            {
                facts.Add(tag);
            }

            if (!string.IsNullOrWhiteSpace(item.Title))
            {
                facts.Add(item.Title!);
            }
        }
        else
        {
            if (item.Year is > 0)
            {
                facts.Add(item.Year.Value.ToString(CultureInfo.InvariantCulture));
            }

            if (Length(item.Runtime, item.DurationSeconds) is { } length)
            {
                facts.Add(length);
            }
        }

        return facts;
    }

    /// <summary>"S01E02" (tvEpisodeTag).</summary>
    internal static string? EpisodeTag(long? season, long? episode) =>
        season is null && episode is null ? null : $"{(season is { } s ? $"S{s:00}" : "")}{(episode is { } e ? $"E{e:00}" : "")}";

    /// <summary>"1h 36m", "2h", "52 min": the runtime, else the file's duration (lengthText).</summary>
    internal static long LengthMinutes(long? runtimeMinutes, double? durationSeconds) =>
        runtimeMinutes is > 0 ? runtimeMinutes.Value
            : durationSeconds is > 0 && double.IsFinite(durationSeconds.Value) ? (long)Math.Round(durationSeconds.Value / 60) : 0;

    internal static string? Length(long? runtimeMinutes, double? durationSeconds) =>
        LengthMinutes(runtimeMinutes, durationSeconds) switch
        {
            <= 0 => null,
            < 60 and var minutes => $"{minutes} min",
            var minutes when minutes % 60 == 0 => $"{minutes / 60}h",
            var minutes => $"{minutes / 60}h {minutes % 60}m",
        };

    /// <summary>"4K · DOLBY VISION · EAC3 5.1" as separate, uppercased badges (TvMarqueeContent.specLine).</summary>
    internal static IReadOnlyList<string> SpecBadges(CatalogItemOverlay? overlay)
    {
        var badges = new List<string>();
        if (overlay is null)
        {
            return badges;
        }

        if (PrettyResolution(overlay.Resolution) is { } resolution)
        {
            badges.Add(resolution);
        }

        if (overlay.Hdr?.Trim() is { Length: > 0 } hdr)
        {
            badges.Add(hdr.Contains("dv", StringComparison.OrdinalIgnoreCase) || hdr.Contains("dolby", StringComparison.OrdinalIgnoreCase) ? "DOLBY VISION" : hdr.ToUpperInvariant());
        }

        if (overlay.Audio?.Trim() is { Length: > 0 } audio)
        {
            var codec = audio.Contains("atmos", StringComparison.OrdinalIgnoreCase) ? "ATMOS" : audio.ToUpperInvariant();
            badges.Add(overlay.AudioChannels?.Trim() is { Length: > 0 } channels ? $"{codec} {channels.ToUpperInvariant()}" : codec);
        }

        return badges;
    }

    /// <summary>"4K" for 2160p, "8K" for 4320p, "1080P" otherwise (OverlayRegistry.prettyResolution, uppercased by the preset).</summary>
    internal static string? PrettyResolution(string? value) => value?.Trim().ToLowerInvariant() switch
    {
        null or "" => null,
        "2160p" or "4k" or "uhd" => "4K",
        "4320p" or "8k" => "8K",
        var other => other.ToUpperInvariant(),
    };

    private static string? Upper(string? value) => string.IsNullOrWhiteSpace(value) ? null : value!.Trim().ToUpperInvariant();

    /// <summary>
    /// Second caption line, as Silo's Android TV cards show it: the episode's own title, else the year, or the years
    /// a series ran as Apple TV shows them (CardYears).
    /// </summary>
    private static string? Subtitle(CatalogItem item, bool isEpisode)
    {
        if (isEpisode)
        {
            // "S01E01 • Pilot", as the official cards caption an episode.
            var tag = EpisodeTag(item.SeasonNumber, item.EpisodeNumber);
            var title = string.IsNullOrWhiteSpace(item.Title) ? null : item.Title;
            return tag is null ? title : title is null ? tag : $"{tag} • {title}";
        }

        return CardYears.Caption(item.Type, item.Year, item.ShowStatus, item.LastAirDate);
    }

    /// <summary>Marquee facts for a movie or series: "2025 · 1h 58m · Drama · Thriller". Rating is a badge instead.</summary>
    internal static string? Meta(CatalogItem item)
    {
        var parts = new List<string>();
        if (item.Year is > 0)
        {
            parts.Add(item.Year.Value.ToString(CultureInfo.InvariantCulture));
        }

        if (Runtime(item.Runtime) is { } runtime)
        {
            parts.Add(runtime);
        }

        parts.AddRange((item.Genres ?? []).Take(2));
        return parts.Count == 0 ? null : string.Join(" · ", parts);
    }

    /// <summary>"52 min" under an hour, "1h 58m" over.</summary>
    internal static string? Runtime(long? minutes) => minutes switch
    {
        null or <= 0 => null,
        < 60 => $"{minutes} min",
        _ => $"{minutes / 60}h {minutes % 60}m",
    };

    /// <summary>
    /// The marquee's outlined badges, as Silo's Android TV app shows them: resolution, dynamic range,
    /// audio codec, then the content rating, e.g. "4K · HDR · EAC3 · TV-MA".
    /// </summary>
    internal static IReadOnlyList<string> Badges(CatalogItemOverlay? overlay, string? contentRating = null)
    {
        var badges = new List<string>();
        if (overlay?.Resolution == "2160p")
        {
            badges.Add("4K");
        }

        var hdr = overlay?.Hdr ?? string.Empty;
        if (hdr.Contains("DV", StringComparison.OrdinalIgnoreCase) || hdr.Contains("Dolby Vision", StringComparison.OrdinalIgnoreCase))
        {
            badges.Add("DOLBY VISION");
        }
        else if (hdr.Length > 0)
        {
            badges.Add("HDR");
        }

        var audio = overlay?.Audio ?? string.Empty;
        if (audio.Contains("atmos", StringComparison.OrdinalIgnoreCase))
        {
            badges.Add("ATMOS");
        }
        else if (audio.Length > 0)
        {
            badges.Add(audio.ToUpperInvariant());
        }

        if (!string.IsNullOrEmpty(contentRating))
        {
            badges.Add(contentRating!.ToUpperInvariant());
        }

        return badges;
    }

    private static int? RemainingMinutes(CatalogItem item) =>
        item.PositionSeconds is double position and > 0 && item.DurationSeconds is double duration && duration > position
            ? (int)Math.Ceiling((duration - position) / 60)
            : null;

    private static double? Progress(CatalogItem item) =>
        item.PositionSeconds is > 0 && item.DurationSeconds is > 0
            ? Math.Min(1, item.PositionSeconds.Value / item.DurationSeconds.Value)
            : null;

    /// <summary>Turns an artwork URL from the API (presigned, possibly relative) into one an image control can load.</summary>
    public Uri? Resolve(string? url)
    {
        if (string.IsNullOrEmpty(url))
        {
            return null;
        }

        if (Uri.TryCreate(url, UriKind.Absolute, out var absolute) && absolute.Scheme.StartsWith("http", StringComparison.Ordinal))
        {
            return absolute;
        }

        var root = new Uri(_server.ToString().TrimEnd('/') + "/");
        return new Uri(root, url!.TrimStart('/'));
    }
}
