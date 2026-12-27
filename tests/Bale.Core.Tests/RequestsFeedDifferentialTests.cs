using System.Globalization;
using System.Text.Json.Nodes;
using Bale.Core.Requests;

namespace Bale.Core.Tests;

/// <summary>
/// Requests in Rust (native/bale-core/src/request_calls.rs) against the C# it replaces, with <see cref="RequestsTwin"/>: one
/// server answers both, and requests, results, drawings and failures must be the same.
/// </summary>
public sealed class RequestsFeedDifferentialTests
{
    /// <summary>A server whose titles and requests change from one step of the viewer to the next.</summary>
    private sealed class World
    {
        private readonly Random _random;
        private readonly CatalogAnswerGenerator _answers;
        private JsonObject[] _titles = [];

        public World(Random random)
        {
            _random = random;
            _answers = new(random);
            NewTitles();
            NewRequests();
            NewDetails();
        }

        public RequestsAnswers Server { get; } = new();

        /// <summary>Mostly nothing changes.</summary>
        public void Turn()
        {
            Server.PageSize = _answers.Pick(1, 3, 50);
            switch (_random.Next(12))
            {
                case 0: NewTitles(); break;
                case 1 or 2:
                    NewRequests();
                    Server.Features = (200, RequestsAnswers.Enabled);
                    break;
                case 3: NewDetails(); break;
                case 4: Server.Features = (200, _answers.Pick(RequestsAnswers.Enabled, RequestsAnswers.Enabled, """{"requests_enabled":true}""",
                    RequestsAnswers.Enabled.Replace("\"follow_supported\":true", "\"follow_supported\":false"), "{}", "")); break;
                case 5: Server.Features = _answers.Pick(Refusals); break;
                case 6:
                    Server.MineInstead = _answers.Pick(Refusals[0], Refusals[1], (200, """{"items":[]}"""), (200, """{"page":{"has_more":false}}"""),
                        (200, """{"items":[],"page":{"has_more":true}}"""), (200, """{"items":[null],"page":{"has_more":false}}"""), (200, ""));
                    break;
            }
        }

        /// <summary>What the next change gets to hear.</summary>
        /// <param name="isSentOnce">Else a busy server is asked again, seconds later.</param>
        public void Answer(bool isSentOnce, Func<string> done)
        {
            Server.DropsChanges = isSentOnce && _random.Next(12) == 0;
            Server.Change = _random.Next(2) == 0 ? (_answers.Pick(200, 201), done())
                : _answers.Pick<(int, string)>(isSentOnce ? [.. Refusals, .. Busy, .. Nothing] : [.. Refusals, .. Nothing]);
        }

        public string Done(string id, string type, long tmdbId) => _answers.OwnRequest(id, type, tmdbId).ToJsonString();

        public string Following() => _answers.Standing("r1").ToJsonString();

        private static readonly (int, string)[] Refusals =
        [
            (403, """{"detail":"No"}"""), (500, ""), (404, """{"type":"urn:silo:problem:not_found","status":404}"""),
            (409, """{"type":"urn:silo:problem:conflict","status":409}"""), (409, """{"type":"https://silo/errors/conflict","detail":"Changed"}"""),
            (409, """{"detail":"Busy"}"""), (422, """{"type":"urn:silo:problem:validation_failed","detail":"Bad"}"""),
            (403, """{"type":"urn:silo:problem:capability_disabled"}"""), (400, """{"type":"x","title":"Bad request","detail":" "}"""),
            (502, "{}"), (502, """{"type":"urn:silo:problem:upstream","detail":"Behind it"}"""),
        ];

        private static readonly (int, string)[] Busy =
            [(429, ""), (429, """{"detail":"Slow down"}"""), (503, "{}"), (503, """{"type":"urn:silo:problem:capability_not_configured"}"""), (504, "")];

        /// <summary>Accepted, but not saying what became of it.</summary>
        private static readonly (int, string)[] Nothing = [(200, "{}"), (200, ""), (204, ""), (200, "null"), (201, """{"id":"r1","status":"pending"}""")];

        private void NewTitles() => _titles = Enumerable.Range(0, 10).Select(_answers.RequestResult).ToArray();

        private void NewRequests()
        {
            Server.MineInstead = null;
            string[] ids = ["r1", "r2", "a b/c?d=é&%41", "r4", "r5", "r6"];
            _random.Shuffle(ids);
            Server.Mine = ids[.._random.Next(ids.Length + 1)].Select(id =>
            {
                var request = _answers.OwnRequest(id, _answers.Pick("movie", "movie", "series", "audiobook", "ebook"), _random.Next(1, 5));
                // Mostly one that something can be done about.
                switch (_random.Next(5))
                {
                    case 0 or 1: (request["state"], request["status"], request["outcome"]) = ("pending", "pending", "active"); break;
                    case 2 or 3: (request["state"], request["status"], request["outcome"], request["targets"]) = ("failed", "failed", "failed", null); break;
                }
                return request;
            }).ToArray();
        }

        private void NewDetails()
        {
            Server.Titles.Clear();
            foreach (var type in new[] { "movie", "series" })
                for (var id = 1; id < 8; id++)
                    Server.Titles[$"{type}/{id}"] = _random.Next(15) == 0
                        ? _answers.Pick(Refusals[0], Refusals[1], (200, "{}"), (200, ""), (200, $$"""{"media_type":"{{type}}","tmdb_id":{{id + 1}},"title":"Other","request":{} }"""))
                        : (200, Title(type, id).ToJsonString());
        }

        private JsonObject Title(string type, int id)
        {
            var title = _answers.RequestDetail(type, id, _titles, "r1", "r2");
            // Mostly one that can be requested, or that someone else requested.
            switch (_random.Next(5))
            {
                case 0 or 1: (title["request"], title["availability"]) = (new JsonObject { ["requestable"] = true }, "missing"); break;
                case 2: (title["request"], title["availability"]) = (JsonNode.Parse("""{"state":"pending","reason":"already_requested"}"""), null); break;
            }
            return title;
        }
    }

    /// <summary>Titles of any kind, with requests of the viewer's own for some of them.</summary>
    [Fact]
    public async Task ATitleStandsTheSameHoweverTheServerPutsIt()
    {
        var answers = new CatalogAnswerGenerator(new Random(72_000));
        var titles = Enumerable.Range(0, 10).Select(answers.RequestResult).ToArray();
        var server = new RequestsAnswers();
        using var twin = new RequestsTwin(server);
        await twin.StatusAsync();
        for (var id = 1; id <= 300; id++)
        {
            server.Titles[$"movie/{id}"] = (200, answers.RequestDetail("movie", id, titles, $"r{id}").ToJsonString());
            // Read anew before the last read stops counting, which it doesn't do at the same moment for both.
            var isNewRead = id % 30 == 1;
            if (isNewRead) server.Mine = Enumerable.Range(id, 20).Select(own => answers.OwnRequest($"r{own}", "movie", own)).ToArray();
            Assert.Null(await twin.OpenAsync("movie", id, isNewRead));
        }
    }

    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    [InlineData(3)]
    [InlineData(4)]
    [InlineData(5)]
    [InlineData(6)]
    public async Task VisitsOfAnyKindAreTheSame(int seed)
    {
        var random = new Random(70_000 + seed);
        var world = new World(random);
        var presses = new Dictionary<string, int>();
        for (var visit = 0; visit < 10; visit++)
        {
            using var twin = new RequestsTwin(world.Server, presses);
            if (random.Next(8) > 0) await twin.StatusAsync();
            for (var step = 0; step < 40; step++)
            {
                world.Turn();
                await StepAsync(twin, world, random);
            }
        }
        Assert.True(presses.Count >= 6 && presses.Values.Sum() >= 30, string.Join(", ", presses));
    }

    /// <summary>Something a viewer does: half of it with a button that is there.</summary>
    private static async Task StepAsync(RequestsTwin twin, World world, Random random)
    {
        var buttons = twin.Buttons;
        switch (random.Next(2) == 0 && buttons.Length > 0 ? 5 : random.Next(12))
        {
            case 0:
                await twin.StatusAsync();
                break;
            case 5 when buttons.Length > 0:
                await PressAsync(twin, world, random, buttons[random.Next(buttons.Length)]);
                break;
            case > 5 and < 11:
                await twin.OpenAsync(random.Next(2) == 0 ? "movie" : "series", random.Next(1, 8), force: random.Next(3) > 0);
                break;
            case 11:
                if (random.Next(4) == 0) twin.Reset();
                break;
        }
    }

    private static async Task PressAsync(RequestsTwin twin, World world, Random random, RequestsButton button)
    {
        world.Answer(isSentOnce: button.Kind != "follow", button.Kind == "follow" ? world.Following
            : () => world.Done(random.Next(4) == 0 ? "new" : button.Request ?? "new", button.Type, button.TmdbId));
        Assert.NotNull(await twin.PressAsync(button));
    }
}
