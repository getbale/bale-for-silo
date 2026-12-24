using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using Microsoft.Kiota.Serialization.Json;
using AudioPassthroughCapabilities = Bale.Core.Detail.AudioPassthroughCapabilities;
using AudioPassthroughEntry = Bale.Core.Detail.AudioPassthroughEntry;
using Original = Bale.Core.Tests.Reference.DetailLabels;

namespace Bale.Core.Tests;

/// <summary>
/// The choice of file and tracks in Rust (native/bale-core/src/title_choice.rs) against the C# rules it was ported from, on
/// random walks: after every pick, read, return and change of the viewer's settings the page says the same, offers the same
/// rows, saves the same and starts the same.
/// </summary>
public sealed class TitleChoiceDifferentialTests
{
    private const int Walks = 600;
    private const int Steps = 30;

    [Fact]
    public void EveryStepOfAWalkIsTheSame()
    {
        var seen = new Dictionary<string, int>();
        Parallel.For(0, Walks, new ParallelOptions { MaxDegreeOfParallelism = 4 }, () => new TitleChoiceWalk.Seen(), (seed, _, counts) =>
        {
            var walk = new TitleChoiceWalk(seed, counts);
            var expected = walk.Go(Steps);
            var states = BaleCoreNative.Call("title_choice.walk", walk.Write, BaleCoreJson.Default.JsonElement);
            var actual = JsonObject.Create(states)!["ok"]!.AsArray();
            Assert.Equal(expected.Count, actual.Count);
            for (var step = 0; step < expected.Count; step++)
            {
                if (JsonNode.DeepEquals(expected[step], actual[step])) continue;
                Assert.Fail($"walk {seed}, step {step} {walk.Step(step)}\nbefore: {Text(expected[step])}\nnow:    {Text(actual[step])}");
            }
            return counts;
        }, counts =>
        {
            lock (seen) foreach (var (what, count) in counts) seen[what] = seen.GetValueOrDefault(what) + count;
        });

        // Each kind of step, and what makes a rule matter, came often enough.
        var rare = TitleChoiceWalk.Seen.Kinds.Where(kind => seen.GetValueOrDefault(kind) < 100).Select(kind => $"{kind} {seen.GetValueOrDefault(kind)}");
        Assert.Empty(rare);

        static string Text(JsonNode? state) => state!.ToJsonString(new JsonSerializerOptions { Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping });
    }
}

/// <summary>A viewer on a title's page: what happens there, and what the page made of it with the C# rules.</summary>
internal sealed class TitleChoiceWalk
{
    private static readonly PlaybackSelectorKind[] Menus =
        [PlaybackSelectorKind.Version, PlaybackSelectorKind.Audio, PlaybackSelectorKind.Subtitles, PlaybackSelectorKind.Edition];

    private static readonly JsonSerializerOptions Snake = new() { PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower };

    private readonly Random _random;
    private readonly TitleFilesGenerator _answers;
    private readonly Seen _seen;
    private readonly Original.ReferencePageChoice _page = new();

    // Every answer of the server so far, as it came and as C# read it.
    private readonly List<JsonObject> _titles = [];
    private readonly List<ItemDetail> _read = [];
    private readonly List<JsonObject> _steps = [];
    private readonly Dictionary<PlaybackSelectorKind, List<PlaybackSelectorOption>> _olderRows = Menus.ToDictionary(kind => kind, _ => new List<PlaybackSelectorOption>());

    // What the page shows, by its place in the answers.
    private int _title;
    private int? _playable;
    private bool _isTransitioning;

    public TitleChoiceWalk(int seed, Seen seen)
    {
        _random = new Random(seed);
        _answers = new TitleFilesGenerator(_random);
        _seen = seen;
    }

    private bool PlaysEpisodes => _read[_title].PlaysEpisodes;

    public string Step(int step) => _steps[step].ToJsonString();

    /// <summary>What the probe in Rust reads: the answers and the steps.</summary>
    public void Write(Utf8JsonWriter writer)
    {
        writer.WritePropertyName("titles");
        new JsonArray([.. _titles.Select(title => title.DeepClone())]).WriteTo(writer);
        writer.WritePropertyName("steps");
        new JsonArray([.. _steps]).WriteTo(writer);
    }

    /// <summary>What the page said after each step.</summary>
    public IReadOnlyList<JsonObject> Go(int steps)
    {
        var states = new List<JsonObject>();
        Original.ReferenceDisplay.Match = null;
        try
        {
            Open();
            states.Add(State(Original.ReferencePicked.Kept));
            while (states.Count <= steps) states.Add(State(Next()));
        }
        finally
        {
            Original.ReferenceDisplay.Match = null;
        }
        return states;
    }

    private void Open()
    {
        var type = _answers.Pick(new[] { "movie", "movie", "video", "series", "series", "season" });
        _title = Add(type is "series" or "season" ? _answers.Title("show", type, files: _random.Next(2)) : _answers.Title("film", type));
        _playable = PlaysEpisodes ? null : _title;
        AddShow();
    }

    private Original.ReferencePicked Next()
    {
        switch (_random.Next(100))
        {
            case < 12:
                Viewer();
                break;
            case < 40:
                Show();
                break;
            case < 90 when _playable is { } playable:
                return Pick(_read[playable]);
            default:
                Saved();
                break;
        }
        return Original.ReferencePicked.Kept;
    }

    /// <summary>Another display, or the viewer's settings are read, maybe with other values than before.</summary>
    private void Viewer()
    {
        if (_answers.Chance(50))
            Original.ReferenceDisplay.Match = _answers.Chance(25) ? null : new DisplayVersionMatch(_answers.Pick(new[] { 480, 720, 1080, 1440, 2160, 4320 }), Claims());
        if (_page.Auto is null || _answers.Chance(60)) _page.Auto = new(_answers.Pick(TitleFilesGenerator.Languages), Subtitles(), Audio());
        var step = JsonSerializer.SerializeToNode(new { Step = "viewer", Original.ReferenceDisplay.Match, _page.Auto }, Snake)!.AsObject();
        _steps.Add(step);
        _seen.Add(Original.ReferenceDisplay.Match is null ? "no match" : "match");
    }

    private VideoDecodeCapability[] Claims() => [.. Enumerable.Range(0, _random.Next(5)).Select(_ => new VideoDecodeCapability(
        _answers.Pick(new[] { "h264", "hevc", "hevc", "vp9", "av1" }), "test", [], [], _answers.Pick(new int[][] { [], [8], [8, 10] }),
        _answers.Pick(new int?[] { null, 1280, 1920, 3840 }), _answers.Pick(new int?[] { null, 720, 1080, 2160 }),
        _answers.Pick(new double?[] { null, 30, 60 }), _answers.Pick(new int?[] { null, 20_000, 90_000 }), _answers.Chance(50)))];

    private SubtitleAutoContext? Subtitles() => _answers.Chance(25) ? null
        : new(_answers.Pick(TitleFilesGenerator.Languages), _answers.Pick(new[] { null, "auto", "always", "off" }), _answers.Chance(50));

    private ClientAudioCapabilities Audio()
    {
        string[] codecs = ["aac", "ac3", "eac3", "eac3_joc", "truehd", "dts", "dts_hd", "flac"];
        string[] Some() => [.. codecs.Where(_ => _answers.Chance(40))];
        if (_answers.Chance(50)) return new(Some());
        var entries = _answers.Chance(40) ? null : Some().Select(codec => new AudioPassthroughEntry(codec,
            [.. new[] { 2, 6, 8 }.Where(_ => _answers.Chance(60))])).ToArray();
        return new(Some(), new AudioPassthroughCapabilities(Some(), _answers.Pick(new[] { 2, 6, 8 }), entries));
    }

    /// <summary>A title is read again, or a series' page goes on to another episode, whose own title comes later.</summary>
    private void Show()
    {
        if (!PlaysEpisodes)
        {
            _playable = _title = Again(_title);
        }
        else
        {
            switch (_random.Next(10))
            {
                case < 3:
                    (_playable, _isTransitioning) = (null, _answers.Chance(80));
                    break;
                case 3:
                    _title = _answers.Chance(70) ? Again(_title) : Add(_answers.Title(_answers.Pick(new[] { "show", "another" }), "series", files: 0));
                    break;
                default:
                    var id = _playable is { } playable && _answers.Chance(50) ? _read[playable].ContentId : "e" + _random.Next(1, 4);
                    var latest = _read.FindLastIndex(title => title.ContentId == id);
                    _playable = latest < 0 ? Add(_answers.Title(id, "episode", _answers.Chance(90) ? "show" : null)) : Again(latest);
                    _isTransitioning = _answers.Chance(10);
                    break;
            }
            if (_isTransitioning) _seen.Add("next episode to come");
        }
        AddShow();
    }

    /// <summary>The same title, often as it was, sometimes with other files, tracks or a new position.</summary>
    private int Again(int place)
    {
        var title = (JsonObject)_titles[place].DeepClone();
        var (id, type, series) = (_read[place].ContentId, _read[place].Type, _read[place].SeriesId);
        var files = title["versions"] as JsonArray;
        var file = files is { Count: > 0 } ? files[_random.Next(files.Count)] as JsonObject : null;
        switch (_random.Next(8))
        {
            case 0:
                title = _answers.Title(id, type, series);
                break;
            case 1 when file is not null:
                files!.Remove(file);
                break;
            case 2 or 3 when file is not null:
                file["effective_audio_track_index"] = _random.Next(3);
                _seen.Add("other effective audio");
                break;
            case 4 when file is not null:
                file["file_id"] = "f" + _random.Next(7);
                break;
            case 5:
                title["effective_subtitle_language"] = _answers.Pick(TitleFilesGenerator.Languages);
                title["effective_subtitle_track_signature"] = files is null ? null : _answers.Signature(files);
                break;
            case 6:
                title["user_data"] = new JsonObject { ["position_seconds"] = 900, ["last_file_id"] = "f" + _random.Next(4) };
                break;
        }
        return Add(title);
    }

    private int Add(JsonObject answer)
    {
        var json = answer.ToJsonString();
        using var document = JsonDocument.Parse(json);
        var item = new JsonParseNode(document.RootElement).GetObjectValue(CatalogItemDetail.CreateFromDiscriminatorValue)!;
        _titles.Add(answer);
        _read.Add(ItemDetail.Read(Encoding.UTF8.GetBytes(json), "https://silo.example") with
        {
            Versions = item.Versions ?? [], PlaybackVariants = item.PlaybackVariants ?? [],
        });
        return _titles.Count - 1;
    }

    private void AddShow() => _steps.Add(new() { ["step"] = "show", ["page"] = _title, ["playable"] = _playable, ["transitioning"] = _isTransitioning });

    /// <summary>A row of a menu that can open; now and then one of an older menu, or one no menu has.</summary>
    private Original.ReferencePicked Pick(ItemDetail playable)
    {
        var kind = _answers.Pick(Menus);
        var rows = _page.Menu(kind, playable)?.Where(row => row.IsEnabled).ToArray() ?? [];
        var older = _olderRows[kind];
        var row = _random.Next(100) switch
        {
            < 5 => new PlaybackSelectorOption("", "", false, FileId: "gone", TrackIndex: 9, EditionId: "gone"),
            < 15 when older.Count > 0 => _answers.Pick(older),
            _ when rows.Length > 0 => _answers.Pick(rows),
            _ => new PlaybackSelectorOption("Auto", "", false),
        };
        older.AddRange(rows);
        var step = new JsonObject { ["step"] = "pick" };
        switch (kind)
        {
            case PlaybackSelectorKind.Edition:
                (step["kind"], step["edition"]) = ("edition", row.EditionId);
                break;
            case PlaybackSelectorKind.Version:
                (step["kind"], step["file"]) = ("version", row.FileId);
                break;
            default:
                (step["kind"], step["track"]) = (kind == PlaybackSelectorKind.Audio ? "audio" : "subtitles", row.TrackIndex);
                break;
        }
        _steps.Add(step);
        var picked = _page.Pick(playable, kind, row);
        _seen.Add($"{kind}");
        if (picked.Write is not null) _seen.Add($"{kind} saved");
        if (picked.IsRefused) _seen.Add("refused");
        return picked;
    }

    private void Saved()
    {
        var saved = new PlayerTrackChoiceReturn(_answers.Pick(new[] { "film", "show", "show", "another" }), _answers.Chance(50), _answers.Chance(50));
        _steps.Add(new() { ["step"] = "saved", ["owner_id"] = saved.OwnerId, ["audio"] = saved.Audio, ["subtitle"] = saved.Subtitle });
        _page.Saved(saved);
        _seen.Add("saved in the player");
    }

    private JsonObject State(Original.ReferencePicked picked)
    {
        var playable = _playable is { } place ? _read[place] : null;
        var values = _page.Values(_read[_title], playable?.ContentId, playable, _isTransitioning);
        var menus = Menus.Select(kind => playable is null ? null : _page.Menu(kind, playable)).ToArray();
        var state = new JsonObject
        {
            ["line"] = Original.ReferencePageChoice.Line(values),
            ["values"] = values.Version is null ? null : new JsonObject
            {
                ["version"] = values.Version, ["audio"] = values.Audio, ["subtitles"] = values.Subtitles,
                ["editorial_audio"] = values.EditorialAudio, ["editorial_subtitles"] = values.EditorialSubtitles,
                ["editorial_quality"] = values.EditorialQuality,
            },
            ["selectors"] = new JsonObject
            {
                ["version"] = menus[0] is not null, ["audio"] = menus[1] is not null, ["subtitles"] = menus[2] is not null, ["edition"] = menus[3] is not null,
                ["edition_label"] = playable is null ? null : _page.EditionLabel(playable),
            },
            ["menus"] = new JsonArray([.. menus.Select(rows => JsonSerializer.SerializeToNode(rows, Snake))]),
            ["launch"] = playable is null ? null : Launch(playable),
            ["write"] = picked.Write,
            ["is_read_again"] = picked.IsReadAgain,
            ["is_refused"] = picked.IsRefused,
        };
        if (_isTransitioning && playable is null && values.Version is not null) _seen.Add("last values stay");
        return state;
    }

    private JsonObject Launch(ItemDetail playable)
    {
        var launch = _page.Launch(playable);
        var startsOver = _page.StartsOver(playable);
        if (startsOver) _seen.Add("starts over");
        if (launch.FileId is not null) _seen.Add("starts a picked file");
        if (launch.EditionId is not null) _seen.Add("starts a picked edition");
        if (launch.AudioIndex is not null) _seen.Add("starts picked audio");
        if (launch.SubtitleIndex is >= 0) _seen.Add("starts subtitles");
        return new()
        {
            ["file_id"] = launch.FileId, ["edition_id"] = launch.EditionId, ["audio_index"] = launch.AudioIndex,
            ["subtitle_index"] = launch.SubtitleIndex, ["starts_over"] = startsOver,
        };
    }

    /// <summary>How often a thing happened.</summary>
    internal sealed class Seen : Dictionary<string, int>
    {
        public static readonly string[] Kinds =
        [
            "match", "no match", "next episode to come", "last values stay", "other effective audio", "Edition", "Version", "Audio", "Subtitles",
            "Audio saved", "Subtitles saved", "refused", "saved in the player", "starts over", "starts a picked file", "starts a picked edition",
            "starts picked audio", "starts subtitles",
        ];

        public void Add(string what) => this[what] = this.GetValueOrDefault(what) + 1;
    }
}
