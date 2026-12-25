using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Layout;
using Bale.Core.Native;
using Bale.Core.Settings;
using Bale.Core.Tests.Reference;
using Bale.Xbox.Services;
using static Bale.Core.Tests.RustPortCatalogDifferentialTests;
using Original = Bale.Core.Tests.Reference.DetailLabels;

namespace Bale.Core.Tests;

/// <summary>
/// What a title's page draws and answers in Rust (native/bale-core/src/title_page.rs) against what the C# page made of the same
/// answers of the server (<see cref="TitleDrawingReference"/>).
/// </summary>
public sealed class TitlePageDrawingTests
{
    private const string Series = "show";

    /// <summary>
    /// Random titles by their ids: "show" is a series, "s-2" its second season and "2-5" an episode of that, "m" anything. The
    /// answers depend on the path alone, whatever comes first.
    /// </summary>
    private sealed class Library(int seed)
    {
        public (int Status, string Json)? Answer(LoopbackApiRequest request)
        {
            var random = request.Path.Aggregate(seed, (sum, c) => unchecked((sum * 31) + c));
            var answers = new CatalogAnswerGenerator(new Random(random));
            return (200, request.Path.Split('/')[3..] switch
            {
                ["catalog", "search", "capabilities"] => TitleFeedTests.Capable,
                ["user", "libraries"] => answers.Libraries(),
                ["recommendations", "similar", _] => answers.Similar(),
                ["catalog", "items", _, "unavailable-episodes"] => """{"items": []}""",
                ["catalog", "items", _, "collections"] => Collections(answers.ItemCollections()),
                ["catalog", "items", var id] => Title(answers.Title(), id),
                ["catalog", "series", _, "seasons"] => EachWith(answers.Seasons(), "season_number", Numbers(answers.Pick(0, 1))),
                ["catalog", "series", _, "seasons", var number, "episodes"] => EachWith(answers.Episodes(), "content_id", index => $"{number}-{index}"),
                _ => throw new InvalidOperationException("The page reads something else."),
            });
        }

        private static Func<int, JsonNode> Numbers(int first) => index => first + index;

        private static string Title(string json, string id)
        {
            var title = JsonNode.Parse(json)!;
            title["content_id"] = id;
            if (id == Series) title["type"] = "series";
            if (id.Split('-') is not [var season, var episode]) return title.ToJsonString();
            title["type"] = season == "s" ? "season" : "episode";
            title["series_id"] = Series;
            title["season_number"] = long.Parse(season == "s" ? episode : season);
            return title.ToJsonString();
        }

        /// <summary>With both lists: without one the read fails.</summary>
        private static string Collections(string json)
        {
            var answer = JsonNode.Parse(json)!;
            foreach (var list in new[] { "items", "preview_items" }) answer[list] ??= new JsonArray();
            return answer.ToJsonString();
        }

        /// <summary>The generator's entries, each with a value of its own: the generator's repeat, as no server's do.</summary>
        private static string EachWith(string json, string member, Func<int, JsonNode> value)
        {
            var answer = JsonNode.Parse(json)!;
            if (answer["items"] is JsonArray entries)
                for (var index = 0; index < entries.Count; index++) entries[index]![member] = value(index);
            return answer.ToJsonString();
        }
    }

    /// <summary>The page and today's, which get the same answers and are told the same.</summary>
    /// <param name="name">Leads the message of what differs, with all that happened before.</param>
    private sealed class Pages(SiloClient client, Random rng, string name) : IDisposable
    {
        private readonly BaleCoreTitlePage _page = BaleCoreTitlePage.Open();
        private readonly List<string> _happened = [];
        private readonly List<TitlePageStep.Read> _asked = [];
        private readonly CatalogAnswerGenerator _random = new(rng);
        // What the viewer picked. How the picks go on from there is compared in TitleChoiceDifferentialTests.
        private readonly Original.ReferencePageChoice _choice = new();
        // An episode or a season, until its series is here.
        private (ItemDetail Title, SeriesArtReference Art)? _leaf;
        private TitleDrawingReference? _today;

        /// <summary>The kinds of pages drawn so far.</summary>
        public HashSet<string> Seen { get; } = [];

        private TitleDrawingReference Today => _today ?? throw new InvalidOperationException("The page has no title yet.");

        private string Path => $"{name} ({string.Join(", ", _happened)})";

        public void Dispose() => _page.Dispose();

        private void Tell(TitlePageEvent happened, BaleCorePage? answer = null)
        {
            _happened.Add(happened switch
            {
                TitlePageEvent.Answer { Ask: var ask } => $"answer {ask}",
                TitlePageEvent.Focus { Item: var item } => $"focus {item}",
                TitlePageEvent.Chosen { Tab: var season } => $"season {season}",
                TitlePageEvent.Open { Id: var id } => $"open {id}",
                _ => happened.GetType().Name,
            });
            var steps = _page.Step(happened, answer);
            foreach (var part in steps.OfType<TitlePageStep.Read>()) _happened.Add($"read {part.Ask}: {part.What} {part.Id} {part.Season}".TrimEnd());
            _asked.AddRange(steps.OfType<TitlePageStep.Read>());
            if (steps is [.., TitlePageStep.Draw { What: "all" }]) _today?.DropDistantSeasons();
        }

        public async Task OpenAsync(string id)
        {
            Tell(new TitlePageEvent.Open(id, null, null, null));
            if (rng.Next(4) != 0)
            {
                var auto = new AutoTracks(_random.Pick("en", "ja", null), new(_random.Pick("en", "fr", null), _random.Pick("auto", "always", "off")),
                    new(["eac3"]));
                _choice.Auto = new(auto.AudioLanguage, auto.Subtitles, auto.Audio);
                Tell(new TitlePageEvent.Viewer(Match: null, auto));
            }
            await AnswerAsync();
        }

        /// <summary>Answers everything but the seasons beside the shown one, of which it answers some.</summary>
        private async Task AnswerAsync()
        {
            for (var beside = rng.Next(5); ;)
            {
                var next = _asked.Find(part => part.What != "episodes" || !Today.ShowsEpisodes) ?? (beside-- > 0 ? _asked.FirstOrDefault() : null);
                if (next is null) return;
                _asked.Remove(next);
                await AnswerAsync(next);
            }
        }

        private async Task AnswerAsync(TitlePageStep.Read part)
        {
            var (feed, id, none) = (client.Detail, part.Id!, CancellationToken.None);
            var answer = new TitlePageEvent.Answer(part.Ask);
            switch (part.What)
            {
                case "title" or "episode":
                    // Today's page finds the files that the generated client read.
                    var (read, art) = await TitleLoaderReference.Of(client).PageAsync(id);
                    var title = TitleFilesReference.Of(read).On(await feed.LoadAsync(id));
                    if (part.What == "episode") Today.PlayDetailCame(id, title);
                    else if (!TakeTitle(title, art))
                    {
                        Tell(new TitlePageEvent.Failed(part.Ask, false, string.Empty));
                        break;
                    }
                    Tell(answer, title.Files!.Title);
                    break;
                // Today a season has no episodes on its page.
                case "seasons" when !Today.Detail.IsSeries:
                    Tell(new TitlePageEvent.Failed(part.Ask, false, string.Empty));
                    break;
                case "seasons":
                    Today.Open(await TitleLoaderReference.Of(client).SeasonsAsync(id));
                    using (var seasons = await feed.SeasonsPageAsync(id, null, none)) Tell(answer, seasons);
                    break;
                case "episodes":
                    Today.EpisodesCame(part.Season!.Value, await TitleLoaderReference.Of(client).EpisodesAsync(id, part.Season.Value));
                    using (var episodes = await feed.EpisodesPageAsync(id, part.Season.Value, part.SeasonId, null, none)) Tell(answer, episodes);
                    break;
                case "similar":
                    Today.Similar = await TitleLoaderReference.Of(client).SimilarAsync(id);
                    using (var similar = await feed.SimilarPageAsync(id, none)) Tell(answer, similar);
                    break;
                case "collections":
                    Today.Collections = await TitleLoaderReference.Of(client).CollectionsAsync(id, Today.Detail.Type);
                    var (row, cards) = await feed.CollectionsPageAsync(id, part.Type!, none);
                    using (cards) Tell(answer with { Facts = row }, cards);
                    break;
                case "art":
                    Today.TitleArt = rng.Next(3) != 0;
                    Today.EpisodeImages = _random.Pick(Enum.GetValues<EpisodeImagePreference>());
                    var choices = new TitlePageArt(Today.TitleArt, PageSectionsOptions.EpisodeImagesName(Today.EpisodeImages));
                    Tell(answer with { Facts = JsonSerializer.SerializeToElement(choices, TitlePageJson.Default.TitlePageArt) });
                    break;
                default:
                    Assert.Fail($"{Path}: reads {part.What}");
                    break;
            }
        }

        /// <summary>LoadAsync, with the series of an episode or a season. False when there is none to read.</summary>
        private bool TakeTitle(ItemDetail title, SeriesArtReference art)
        {
            if (_leaf is not ({ SeriesEntry: { } entry } leaf, var leafArt))
            {
                if (title.SeriesEntry is null) _today = new(title, art);
                else _leaf = (title, art);
                return true;
            }
            if (!title.IsSeries)
            {
                _today = new(leaf, leafArt);
                return false;
            }
            // New in Rust: the hero of a page that a season opened shows its episode too.
            _today = new(title, art) { EpisodeId = entry.EpisodeId, EpisodeSeason = entry.SeasonNumber, SeriesOverview = false };
            if (leaf.Type == "episode") _today.PlayDetailIsHere(leaf);
            return true;
        }

        /// <summary>The viewer does something.</summary>
        public async Task GoOnAsync()
        {
            switch (rng.Next(8))
            {
                case 0 when Today.Seasons.Count > 1:
                    var picked = (Today.Shown + rng.Next(1, Today.Seasons.Count)) % Today.Seasons.Count;
                    Today.Select(picked, firstEpisode: true);
                    Tell(new TitlePageEvent.Chosen(Today.Seasons[picked].Choice.Number));
                    break;
                case 1:
                    Today.Alert = _random.Pick(string.Empty, "Couldn't start playback.", " ");
                    Tell(new TitlePageEvent.Alert(Today.Alert));
                    break;
                case 2 when Today.Seasons.Count > 0:
                    // New in Rust: the page goes back to what it opens with, not only its hero.
                    (Today.EpisodeSeason, Today.SeriesOverview) = (null, true);
                    Today.Open(Today.Seasons, anew: true);
                    Tell(new TitlePageEvent.Info());
                    break;
                case 3 or 4 when Today.PlaybackDetail is { } playable:
                    // A file's name in the generated titles, or none of them.
                    var file = _random.Pick(null, "1", "2", "gone");
                    _choice.Pick(playable, PlaybackSelectorKind.Version, new("", "", false, FileId: file));
                    Today.Alert = string.Empty;
                    Tell(new TitlePageEvent.Pick(PlaybackSelectorKind.Version, File: file));
                    break;
                case > 4 when Today.ShowsEpisodes:
                    var run = Today.EpisodeRun();
                    var column = rng.Next(run.Count);
                    var (season, episode) = run[column];
                    Today.Focus(episode.Card.ContentId, season);
                    Tell(new TitlePageEvent.Focus("episodes", episode.Card.ContentId, column, rng.Next(3)));
                    break;
            }
            await AnswerAsync();
        }

        public void AssertSame()
        {
            if (Today.HasOnlyItsEpisode) return;
            var overlays = rng.Next(8) == 0 ? null : RandomOverlays(_random);
            var raster = _random.Pick(1, 1.5, 2);
            Today.Playback = _choice.Values(Today.Detail, Today.PlayEpisode?.ContentId, Today.PlaybackDetail, transitioning: false);
            Today.Selection = _choice.Picks(Today.PlaybackDetail);
            var pictures = new HashSet<string>();
            string PictureKey(string address)
            {
                var key = Uri.TryCreate(address, UriKind.Absolute, out var uri) ? ArtworkIdentity.Of(uri) : address;
                pictures.Add(key);
                return key;
            }

            AssertSameDrawing(Today.ShowTop(PictureKey), Drawing(null, raster, all: false));
            // New in Rust: a season without episodes says so, where today's rail shows the cards of its neighbours.
            if (Today.Seasons.Count == 0 || Today.ShowsEpisodes)
            {
                var width = LayoutTokens.Xbox.Poster.Width;
                var preferences = overlays?.Preferences;
                CardOverlayMetrics? metrics = preferences is null ? null
                    : CardOverlayMetrics.Measure(preferences.Preset, preferences.Style, width, false, width, raster);
                var expected = Today.Show(metrics, preferences?.Preset ?? CardOverlayPreset.Classic, card => Badges(card, preferences, metrics), PictureKey);
                AssertSameDrawing(expected, Drawing(overlays?.Dto, raster, all: true));
                AssertSamePictures(pictures);
                AssertSameCards(JsonNode.Parse(expected)!["sections"]!.AsArray());
                See(JsonNode.Parse(expected)!);
            }
            AssertSameAnswers();
        }

        private string Drawing(CardOverlayPreferencesDto? overlays, double raster, bool all)
        {
            var options = new TitlePageDrawOptions(overlays, LayoutTokens.Xbox.Poster.Width, raster, new DateOnly(2026, 12, 25));
            using var drawing = all ? _page.Draw(options) : _page.DrawTop(options);
            return System.Text.Encoding.UTF8.GetString(drawing.Span);
        }

        private void AssertSameDrawing(string expected, string actual)
        {
            var drawing = JsonNode.Parse(actual)!.AsObject();
            // Today's page moves focus itself, and names a tab by its place.
            Assert.True(drawing.Remove("focus"), $"{Path}: no focus");
            if (drawing["sections"]!.AsArray() is [JsonObject first, ..] && first["tabs"] is JsonArray tabs)
            {
                Assert.Equal(Today.Seasons.Select(season => season.Choice.Number), tabs.Select(tab => tab!["number"]!.GetValue<long>()));
                foreach (var tab in tabs) tab!.AsObject().Remove("number");
            }
            using var today = JsonDocument.Parse(expected);
            var now = JsonSerializer.SerializeToElement(drawing);
            // Only to say where they differ: it takes ten times as long.
            if (!JsonElement.DeepEquals(today.RootElement, now)) AssertSameJson(today.RootElement, now, Path);
        }

        private void AssertSamePictures(IEnumerable<string> drawn)
        {
            var keys = drawn.ToArray();
            var addresses = _page.Pictures([.. keys, "nowhere/x.png"]);
            Assert.Null(addresses[^1]);
            Assert.Equal(keys, addresses[..^1].Select(address => ArtworkIdentity.Of(address!)));
        }

        /// <summary>One card of each row, with what opening it and its menu need.</summary>
        private void AssertSameCards(JsonArray sections)
        {
            foreach (var section in sections)
            {
                var cards = section!["cards"]!.AsArray();
                if (cards.Count == 0) continue;
                var (row, id) = (section["kind"]!.GetValue<string>(), cards[rng.Next(cards.Count)]!["id"]!.GetValue<string>());
                var card = _page.Card(row, id);
                Assert.NotNull(card);
                switch (row)
                {
                    case "episodes":
                        AssertSameRecord(Today.EpisodeRun().First(entry => entry.Episode.Card.ContentId == id).Episode.Card, card.Episode);
                        break;
                    case "cast":
                        var member = Today.Detail.Cast.Where((member, index) => (member.PersonId ?? $"cast:{index}") == id).First();
                        AssertSameRecord(member, card.Person);
                        break;
                    case "trailers":
                        AssertSameRecord(Today.Detail.Trailers.First(trailer => trailer.Key == id), card.Trailer);
                        break;
                    case "related":
                        AssertSameCard(new LandingCard(Today.Similar.First(similar => similar.ContentId == id)), card.Card);
                        break;
                    case "collections":
                        var collections = Today.Collections!;
                        var target = id == ItemCollectionsRow.ExploreAllKey ? collections.Collection! : collections.Cards.First(other => other.ContentId == id);
                        AssertSameCard(new LandingCard(target), card.Card);
                        Assert.Equal(target.Collection?.LibraryId is { } library ? collections.LibraryTypes.GetValueOrDefault(library) : null, card.LibraryType);
                        break;
                    default:
                        Assert.Fail($"{Path}: a card in {row}");
                        break;
                }
                Assert.Null(_page.Card(row, "gone"));
            }

            static void AssertSameRecord<T>(T expected, T? actual) => Assert.Equal(JsonSerializer.Serialize(expected, GridFeedTests.ByAddress),
                JsonSerializer.Serialize(actual, GridFeedTests.ByAddress));
        }

        /// <summary>What the page is asked between two drawings.</summary>
        private void AssertSameAnswers()
        {
            var ids = _page.Ids();
            Assert.Equal((Today.Detail.ContentId, Today.Detail.PlaysEpisodes ? Today.PlayEpisode?.ContentId : null), (ids!.Title, ids.Play));
            Assert.Equal(Today.PlayTarget, _page.Play() is { } play ? (play.Id, play.EpisodeNumberEnd) : null);
            Assert.Equal(Today.HeroTrailer, _page.Trailer());
            // Without a synopsis today's page opens no reader.
            var reader = Today.Reader();
            Assert.Equal(reader.Synopsis is null ? null : reader, _page.Reader());
            var more = _page.More();
            Assert.Equal(Today.More(), more.Rows[more.DividerBefore..].Select(row => row.Label));
            Assert.Equal("loaded", _page.Progress().State);
        }

        private void See(JsonNode drawing)
        {
            if (drawing["hero"]!["alert"]?.GetValue<string>() is { Length: > 0 }) Seen.Add("alert");
            if (Today.Playback.EditorialSubtitles is not null) Seen.Add("tracks in the hero");
            if (Today.PlaybackDetail is { ResumeSeconds: not null } playable
                && Original.PlaybackLaunchTracks.StartOverrideFor(playable, Today.Selection) is not null)
                Seen.Add("another file than the saved position's");
            Seen.Add(Today.HeroEpisode is null ? $"{(Today.Detail.IsSeries ? "series" : "movie")} in the hero" : "episode in the hero");
            if (drawing["sections"]!.AsArray() is not [JsonObject first, ..] || first["tabs"] is null) return;
            var (before, after) = (first["skeletons_before"] is not null, first["skeletons_after"] is not null);
            var seasons = first["cards"]!.AsArray().Select(card => card!["season"]!.GetValue<int>()).Distinct().Count();
            Seen.Add($"{(seasons > 1 ? "several seasons" : "one season")}, more to come {(before, after) switch
            {
                (true, true) => "on both sides",
                (true, false) => "before",
                (false, true) => "after",
                _ => "nowhere",
            }}");
        }
    }

    [Fact]
    public async Task RandomPagesAreDrawnAsToday()
    {
        var seen = await Task.WhenAll(Enumerable.Range(1, 4).Select(seed => Task.Run(() => DrawPagesAsync(seed, count: 50))));
        var windows = from seasons in new[] { "one season", "several seasons" }
                      from side in new[] { "nowhere", "before", "after", "on both sides" }
                      select $"{seasons}, more to come {side}";
        var all = windows.Concat(["alert", "episode in the hero", "movie in the hero", "series in the hero", "tracks in the hero",
            "another file than the saved position's"]);
        Assert.Equal(all.Order(StringComparer.Ordinal), seen.SelectMany(kinds => kinds).Distinct().Order(StringComparer.Ordinal));
    }

    /// <summary>Gives the kinds of pages that were drawn.</summary>
    private static async Task<IEnumerable<string>> DrawPagesAsync(int seed, int count)
    {
        var library = new Library(0);
        using var server = new LoopbackApiServer(request => library.Answer(request));
        using var client = GridFeedTests.SignedIn(server);
        var seen = new HashSet<string>();
        for (var i = 0; i < count; i++)
        {
            var rng = new Random((seed * 1000) + i);
            library = new Library(rng.Next());
            using var pages = new Pages(client, rng, $"seed {seed}, page {i}");
            await pages.OpenAsync(new[] { "m", "m", Series, Series, Series, "2-1", "s-2" }[rng.Next(7)]);
            pages.AssertSame();
            for (var steps = rng.Next(6); steps > 0; steps--)
            {
                await pages.GoOnAsync();
                pages.AssertSame();
            }
            seen.UnionWith(pages.Seen);
        }
        return seen;
    }
}
