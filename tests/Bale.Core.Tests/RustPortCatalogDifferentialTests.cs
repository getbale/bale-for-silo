using System.Text;
using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Settings;
using Microsoft.Kiota.Serialization.Json;

namespace Bale.Core.Tests;

/// <summary>
/// A landing's data built in Rust (native/bale-core/src/catalog.rs) against today's C# from the same JSON text: the
/// generated client's reader, <see cref="BrowseFeed"/> and <see cref="RustLandingItems"/>.
/// </summary>
public sealed partial class RustPortCatalogDifferentialTests
{
    private const string Server = "https://silo.example:8443/base/";

    /// <summary>One answer with the same inputs for both sides.</summary>
    private sealed record SectionsCase(string Json, string? LibraryId = null, bool ShowTitleArt = true,
        EpisodeImagePreference EpisodeImages = EpisodeImagePreference.Unknown, IReadOnlyDictionary<string, string>? Logos = null,
        IReadOnlySet<string>? ShownLibraries = null)
    {
        public BaleCorePage Open() => BaleCorePage.OpenSections(Encoding.UTF8.GetBytes(Json), new(Server, LibraryId, ShowTitleArt,
            PageSectionsOptions.EpisodeImagesName(EpisodeImages), Logos ?? new Dictionary<string, string>(), ShownLibraries));

        /// <summary>What <see cref="BrowseFeed"/>'s ToRowsAsync makes of the answer once its settings and lists have loaded.</summary>
        public IReadOnlyList<MediaRow> Expected()
        {
            var feed = Feed(Logos);
            var sections = Read(Json, SectionCollection.CreateFromDiscriminatorValue).Sections ?? [];
            var owners = new CollectionOwners("me", new Dictionary<string, string> { ["other"] = "Sam" });
            return sections.Select(section =>
            {
                if (!CollectionRows.IsCollectionRow(section))
                    return section.Items is { Count: > 0 } ? feed.ToRow(section, LibraryId, ShowTitleArt, EpisodeImages) : null;
                var cards = CollectionRows.OpenableCards(section);
                if (LibraryId is null) cards = CollectionRows.ShownOnHome(cards, ShownLibraries);
                return cards.Count == 0 ? null : CollectionRows.ToRow(section, cards, feed.Resolve, showCounts: true, owners);
            }).OfType<MediaRow>().ToList();
        }
    }

    private static T Read<T>(string json, Microsoft.Kiota.Abstractions.Serialization.ParsableFactory<T> factory)
        where T : Microsoft.Kiota.Abstractions.Serialization.IParsable
    {
        using var document = JsonDocument.Parse(json);
        return new JsonParseNode(document.RootElement).GetObjectValue(factory)!;
    }

    private static BrowseFeed Feed(IReadOnlyDictionary<string, string>? logos = null)
    {
        var artwork = logos is null ? null : ArtworkWith(logos);
        var connection = new SiloConnection(new Uri(Server), new ClientIdentity("d", "x", "xbox", "Bale"), transport: new StubHandler());
        return new BrowseFeed(connection.Api, new Uri(Server)) { CalendarArtworkCache = () => artwork };
    }

    /// <summary>Calendar's artwork cache with these logos already loaded.</summary>
    private static CalendarArtwork ArtworkWith(IReadOnlyDictionary<string, string> logos)
    {
        var artwork = new CalendarArtwork(lookup => Task.FromResult(new CalendarArtwork.Result(null, Logo: new Uri(logos[lookup.Id]))), TimeProvider.System);
        var items = logos.Keys.Select(id => new CalendarItem(id, "movie", id, null, null, null, null, null, null, false, [], null)).ToList();
        artwork.LoadDayAsync(items, 100, Task.FromResult(EpisodeImagePreference.Show), () => true, (_, _) => { }).GetAwaiter().GetResult();
        Assert.All(logos.Keys, id => Assert.NotNull(artwork.CachedLogo(id)));
        return artwork;
    }

    private static SectionsCase RandomCase(Random rng, CatalogAnswerGenerator answers) => new(answers.Sections(),
        LibraryId: answers.Pick(null, "3"),
        ShowTitleArt: rng.Next(3) != 0,
        EpisodeImages: answers.Pick(EpisodeImagePreference.Unknown, EpisodeImagePreference.Show, EpisodeImagePreference.HideUnwatched,
            EpisodeImagePreference.HideUnwatched),
        Logos: rng.Next(2) == 0 ? null : new Dictionary<string, string> { ["s1"] = "https://logos.example/s1.png?a=1", ["c1"] = "https://logos.example/c1.png" },
        ShownLibraries: rng.Next(3) == 0 ? null : new HashSet<string> { "1", "7" });

    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    [InlineData(3)]
    [InlineData(4)]
    public void RandomSectionsGiveTheSameRowsAndCards(int seed)
    {
        var rng = new Random(29000 + seed);
        var answers = new CatalogAnswerGenerator(rng);
        for (var i = 0; i < 300; i++)
        {
            var sections = RandomCase(rng, answers);
            using var page = sections.Open();
            AssertSameRows(sections.Expected(), page);
        }
    }

    [Fact]
    public void RandomDiscoverAnswersGiveTheSameRowsAndCards()
    {
        var answers = new CatalogAnswerGenerator(new Random(29100));
        for (var i = 0; i < 300; i++)
        {
            var json = answers.Discover();
            using var page = BaleCorePage.OpenDiscover(Encoding.UTF8.GetBytes(json), new(Server));
            AssertSameRows(ExpectedDiscover(json), page);
        }
    }

    private static IReadOnlyList<MediaRow> ExpectedDiscover(string json)
    {
        var connection = new SiloConnection(new Uri(Server), new ClientIdentity("d", "x", "xbox", "Bale"), transport: new StubHandler().Enqueue(json));
        return new BrowseFeed(connection.Api, new Uri(Server)).LoadForYouAsync(ArtworkWidths.Tv1080).GetAwaiter().GetResult();
    }

    internal static void AssertSameRows(IReadOnlyList<MediaRow> expected, BaleCorePage page)
    {
        Assert.Equal(expected.Select(row => new PageRow(row.Id, row.Title, row.SectionType, row.Featured, row.Shape == CardShape.Landscape,
            row.Cards.Count, row.OffersExploreAll, row.IsCollectionRow) { LibraryId = row.ExploreSource?.LibraryId, MediaScope = row.ExploreSource?.MediaScope }), page.Rows());
        for (var row = 0; row < expected.Count; row++)
        {
            for (var column = 0; column < expected[row].Cards.Count; column++)
                AssertSameCard(expected[row].Cards[column], page.Card(row, column));
            Assert.Null(page.Card(row, expected[row].Cards.Count));
        }
        Assert.Null(page.Card(expected.Count, 0));
    }

    private static void AssertSameCard(MediaCard expected, PageCard? actual)
    {
        Assert.NotNull(actual);
        Assert.Equal(expected.ContentId, actual.ContentId);
        Assert.Equal(expected.Type, actual.Type);
        Assert.Equal(expected.Title, actual.Title);
        Assert.Equal(expected.EpisodeTitle, actual.EpisodeTitle);
        Assert.Equal(expected.Overview, actual.Overview);
        Assert.Equal(expected.ImageUrl, actual.ImageUrl);
        Assert.Equal(expected.BackdropUrl, actual.BackdropUrl);
        Assert.Equal(expected.LogoUrl, actual.LogoUrl);
        Assert.Equal(expected.LandscapeArt is { } art ? new PageArt(art.Kind.ToString().ToLowerInvariant(), art.Url, art.PosterUrl) : null, actual.Art);
        Assert.Equal(expected.Progress, actual.Progress);
        Assert.Equal(expected.PositionSeconds, actual.PositionSeconds);
        Assert.Equal(expected.EpisodesLeft, actual.EpisodesLeft);
        Assert.Equal(expected.ProgressUpdatedAt, actual.ProgressUpdatedAt is { } stamp ? Stamp(stamp) : null);
        Assert.Equal(expected.PlayContentId, actual.PlayContentId);
        Assert.Equal(expected.SeriesId, actual.SeriesId);
        Assert.Equal(expected.Flags, new ItemFlags(actual.InWatchlist, actual.Favorite, actual.Played));
        Assert.Equal(expected.OverlayResolution, actual.Resolution);
        Assert.Equal(expected.OverlayAudioChannels, actual.AudioChannels);
        // MediaCard keeps the codec only among the badge values, where a blank one is left out.
        Assert.Equal(expected.OverlayValues.TryGetValue("video_codec", out var codec) ? codec.Key : null,
            string.IsNullOrWhiteSpace(actual.VideoCodec) ? null : actual.VideoCodec);
        Assert.Equal(expected.Collection, actual.Collection);
        Assert.Equal(expected.CompactMetadata is null, actual.Metadata is null);
        if (expected.CompactMetadata is not { } metadata) return;
        Assert.Equal(metadata.ContentRating, actual.Metadata!.ContentRating);
        Assert.Equal(metadata.Leading, actual.Metadata.Leading);
        Assert.Equal(metadata.Ratings, actual.Metadata.Ratings);
        // The first entry is the type, which no page shows: Rust doesn't title-case it. Without a type it is a genre.
        Assert.Equal(metadata.Trailing.Count, actual.Metadata.Trailing.Length);
        Assert.Equal(metadata.Trailing.Skip(1), actual.Metadata.Trailing.Skip(1));
        if (string.IsNullOrWhiteSpace(expected.Type) || expected.Type is "movie" or "series" or "episode")
            Assert.Equal(metadata.Trailing.Take(1), actual.Metadata.Trailing.Take(1));
    }

    /// <summary>The server's stamp as the generated client reads it: DateTimeOffset.Parse would round a ninth digit up.</summary>
    private static DateTimeOffset Stamp(string text) => JsonSerializer.Deserialize<DateTimeOffset>($"\"{text}\"");

    private static string Section(string type, string items, string extra = "") =>
        $$"""{"sections": [{"id": "r", "title": "Row", "section_type": "{{type}}"{{extra}}, "items": [{{items}}]}]}""";

    private static PageCard OnlyCard(SectionsCase sections)
    {
        using var page = sections.Open();
        AssertSameRows(sections.Expected(), page);
        return page.Card(0, 0)!;
    }

    [Fact]
    public void AProtectedEpisodeHidesItsStillUntilItIsStarted()
    {
        const string Episode = """
            {"content_id": "e", "type": "episode", "title": "Pilot", "series_title": "Show", "series_id": "s", "backdrop_url": "/still.jpg",
             "series_poster_url": "/poster.jpg"
            """;
        var hidden = new SectionsCase(Section("next_up", Episode + "}"), EpisodeImages: EpisodeImagePreference.HideUnwatched);
        Assert.Equal("poster", OnlyCard(hidden).Art!.Kind);
        Assert.Null(OnlyCard(hidden).ImageUrl);
        Assert.Null(OnlyCard(hidden).BackdropUrl);
        Assert.Equal("still", OnlyCard(hidden with { EpisodeImages = EpisodeImagePreference.Show }).Art!.Kind);
        foreach (var started in new[] { """, "position_seconds": 5}""", """, "item_source": "in_progress"}""", """, "user_state": {"played": true}}""" })
            Assert.Equal("still", OnlyCard(hidden with { Json = Section("next_up", Episode + started) }).Art!.Kind);
        // The series' wide art stands in for the still, on the card and in the hero.
        var wide = OnlyCard(hidden with { Json = Section("next_up", Episode + """, "series_backdrop_url": "/wide.jpg"}""") });
        Assert.Equal("wide", wide.Art!.Kind);
        Assert.EndsWith("/wide.jpg", wide.BackdropUrl!.AbsolutePath);
    }

    [Fact]
    public void AProgressCardWithoutWideArtUsesItsLogoThenAnAlreadyLoadedOneThenItsPoster()
    {
        const string Movie = """{"content_id": "m", "type": "movie", "poster_url": "/poster.jpg" """;
        var plain = new SectionsCase(Section("continue_watching", Movie + "}"));
        Assert.Equal("poster", OnlyCard(plain).Art!.Kind);
        var loaded = plain with { Logos = new Dictionary<string, string> { ["m"] = "https://logos.example/m.png" } };
        Assert.Equal(new Uri("https://logos.example/m.png"), OnlyCard(loaded).Art!.Url);
        Assert.EndsWith("/poster.jpg", OnlyCard(loaded).Art!.PosterUrl!.AbsolutePath);
        Assert.Equal("poster", OnlyCard(loaded with { ShowTitleArt = false }).Art!.Kind);
        var own = loaded with { Json = Section("continue_watching", Movie + """, "logo_url": "/own.png"}""") };
        Assert.EndsWith("/own.png", OnlyCard(own).Art!.Url.AbsolutePath);
    }

    [Fact]
    public void CollectionRowsShowWhatThisClientCanOpen()
    {
        const string Json = """
            {"sections": [{"id": "r", "title": "Sets", "section_type": "collection_posters", "featured": true, "collections": [
             {"id": "1", "source": "library", "library_id": "07", "title": "A", "poster_url": "/a.jpg"}, {"id": "1", "source": "library", "library_id": "7"},
             {"id": "1", "source": "user", "creator_profile_id": "other", "title": "B", "backdrop_url": "/b.jpg"}, {"id": "2", "source": "library"},
             {"id": "3", "source": "library", "library_id": "8", "title": "C"}, {"id": "4", "source": "smart"}]}]}
            """;
        void Shows(SectionsCase sections, params string[] ids)
        {
            using var page = sections.Open();
            AssertSameRows(sections.Expected(), page);
            Assert.Equal(ids, Enumerable.Range(0, page.Rows()[0].Cards).Select(column => page.Card(0, column)!.ContentId));
        }
        // Home holds server collections back until the shown libraries are known, and then to those.
        Shows(new(Json), "collection:user:1");
        Shows(new(Json, ShownLibraries: new HashSet<string> { "7" }), "collection:library:1", "collection:user:1");
        Shows(new(Json, LibraryId: "9"), "collection:library:1", "collection:user:1", "collection:library:3");
    }

    [Fact]
    public void ExploreAllEndsARowUnlessItHoldsItsWholeList()
    {
        void Offers(bool explore, string type, string extra)
        {
            var sections = new SectionsCase(Section(type, """{"content_id": "a"}, {"content_id": "b"}""", extra));
            using var page = sections.Open();
            AssertSameRows(sections.Expected(), page);
            Assert.Equal(explore, page.Rows()[0].ExploreAll);
        }
        Offers(true, "genre", """, "total_count": 2""");
        Offers(false, "genre", """, "featured": true""");
        Offers(true, "continue_watching", "");
        Offers(false, "continue_watching", """, "total_count": 2""");
        Offers(false, " In_Progress ", """, "total_count": 1, "item_limit": 40""");
        Offers(true, "continue_watching", """, "total_count": 2, "item_limit": 2""");
        Offers(true, "continue_watching", """, "total_count": 3""");
        Offers(true, "next_up", """, "total_count": 2""");
    }

    [Fact]
    public void AnAnswerThatIsNotJsonIsAnErrorWithoutItsText()
    {
        var error = Assert.Throws<BaleCoreException>(() => new SectionsCase("{\"sections\": [\"secret").Open());
        Assert.DoesNotContain("secret", error.Message);
    }
}
