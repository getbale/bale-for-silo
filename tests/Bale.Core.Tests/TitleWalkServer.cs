using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Native;
using Microsoft.Kiota.Serialization.Json;

namespace Bale.Core.Tests;

/// <summary>
/// The server of a walk: a film, or a series with two seasons, "e1" and "e2" in the first and "e3" in the second. Its titles
/// change while the page is open.
/// </summary>
internal sealed class TitleWalkServer : IDisposable
{
    public static readonly string[] EpisodeIds = ["e1", "e2", "e3"];

    private const string Series = "show";

    private const string SeasonsJson = """
        {"items":[{"content_id":"s-1","season_number":1,"episode_count":2},{"content_id":"s-2","season_number":2,"episode_count":1}]}
        """;

    private readonly LoopbackApiServer _server;
    private readonly SiloClient _client;
    private readonly BaleCorePage[] _episodes;
    // The titles as the server has them now, and how C# reads them.
    private readonly Dictionary<string, (JsonObject Json, ItemDetail? Read)> _titles = [];
    // What the requests of a state are answered with.
    private Dictionary<string, string> _answers = [];

    public TitleWalkServer()
    {
        _server = new(Answer);
        _client = GridFeedTests.SignedIn(_server);
        var feed = _client.Detail;
        Seasons = Now(feed.SeasonsPageAsync(Series, CancellationToken.None));
        _episodes = [Now(feed.EpisodesPageAsync(Series, 1, CancellationToken.None)), Now(feed.EpisodesPageAsync(Series, 2, CancellationToken.None))];
    }

    public BaleCorePage Seasons { get; }

    public BaleCorePage Episodes(long season) => _episodes[season - 1];

    /// <summary>Other titles for another walk.</summary>
    /// <param name="type">The film's.</param>
    public void Begin(TitleFilesGenerator answers, string type)
    {
        _titles.Clear();
        Put(answers.Title("film", type));
        Put(answers.Title(Series, "series", files: answers.Pick(new[] { 0, 1 })));
        var season = answers.Title("s-2", "season", Series, files: 0);
        season["season_number"] = 2;
        Put(season);
        foreach (var id in EpisodeIds) Put(Episode(answers, id));
    }

    /// <summary>Now and then one that can't name its series, whose choices are its own then.</summary>
    private static JsonObject Episode(TitleFilesGenerator answers, string id)
    {
        var episode = answers.Title(id, "episode", answers.Chance(90) ? Series : null);
        (episode["season_number"], episode["episode_number"]) = id switch { "e1" => (1, 1), "e2" => (1, 2), _ => (2, 1) };
        return episode;
    }

    private void Put(JsonObject title) => _titles[title["content_id"]!.GetValue<string>()] = (title, null);

    /// <summary>One title is another now: its files, the tracks the server would play, or where it resumes.</summary>
    public void Change(TitleFilesGenerator answers, TitlePageWalk.Counts seen)
    {
        var id = answers.Pick(new[] { "film", "film", "e1", "e1", "e2", "e3" });
        var title = (JsonObject)_titles[id].Json.DeepClone();
        var files = title["versions"] as JsonArray;
        var file = files is { Count: > 0 } ? answers.Pick(files.ToArray()) as JsonObject : null;
        switch (answers.Pick(Enumerable.Range(0, 7).ToArray()))
        {
            case 0:
                title = id == "film" ? answers.Title(id, title["type"]!.GetValue<string>()) : Episode(answers, id);
                seen.Add("other files");
                break;
            case 1 when file is not null:
                files!.Remove(file);
                seen.Add("other files");
                break;
            case 2 or 3 when file is not null:
                file["effective_audio_track_index"] = answers.Pick(new[] { 0, 1, 2 });
                seen.Add("other effective audio");
                break;
            case 4 when file is not null:
                file["file_id"] = "f" + answers.Pick(Enumerable.Range(0, 7).ToArray());
                seen.Add("other files");
                break;
            case 5:
                title["effective_subtitle_language"] = answers.Pick(TitleFilesGenerator.Languages);
                title["effective_subtitle_track_signature"] = files is null ? null : answers.Signature(files);
                break;
            default:
                title["user_data"] = new JsonObject
                {
                    ["position_seconds"] = answers.Pick(new[] { 0, 700, 900 }), ["last_file_id"] = "f" + answers.Pick(new[] { 0, 1, 2, 3 }),
                };
                seen.Add("other position");
                break;
        }
        Put(title);
    }

    /// <summary>A title as it is now.</summary>
    public ItemDetail Read(string id)
    {
        var (json, read) = _titles[id];
        if (read is not null) return read;
        var text = json.ToJsonString();
        using var document = JsonDocument.Parse(text);
        var item = new JsonParseNode(document.RootElement).GetObjectValue(CatalogItemDetail.CreateFromDiscriminatorValue)!;
        read = ItemDetail.Read(Encoding.UTF8.GetBytes(text), _server.Uri.AbsoluteUri) with
        {
            Versions = item.Versions ?? [], PlaybackVariants = item.PlaybackVariants ?? [],
        };
        _titles[id] = (json, read);
        return read;
    }

    public BaleCorePage State(TitlePageStep.Read asked)
    {
        _answers = _titles.ToDictionary(title => title.Key, title => title.Value.Json.ToJsonString());
        return Now(_client.Detail.StateAsync(asked.Id!, asked.Series, asked.Playing, asked.Seasons ?? [], CancellationToken.None));
    }

    private (int Status, string Json)? Answer(LoopbackApiRequest request) => (200, request.Path.Split('/')[3..] switch
    {
        ["catalog", "items", var id] => _answers[id],
        ["catalog", "series", _, "seasons"] => SeasonsJson,
        ["catalog", "series", _, "seasons", "1", "episodes"] => """
            {"items":[{"content_id":"e1","episode_number":1,"title":"One","user_data":{"position_seconds":600,"duration_seconds":1200}},
                      {"content_id":"e2","episode_number":2,"title":"Two"}]}
            """,
        ["catalog", "series", _, "seasons", "2", "episodes"] => """
            {"items":[{"content_id":"e3","episode_number":1,"title":"Three","user_data":{"position_seconds":90,"duration_seconds":1200}}]}
            """,
        _ => throw new InvalidOperationException("The page reads something else."),
    });

    /// <summary>A walk doesn't leave its thread.</summary>
    private static T Now<T>(Task<T> read) => read.GetAwaiter().GetResult();

    public void Dispose()
    {
        Seasons.Dispose();
        foreach (var page in _episodes) page.Dispose();
        _client.Dispose();
        _server.Dispose();
    }
}
