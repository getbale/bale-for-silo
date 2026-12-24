using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Core.Tests.Reference;
using AudioPassthroughCapabilities = Bale.Core.Detail.AudioPassthroughCapabilities;
using AudioPassthroughEntry = Bale.Core.Detail.AudioPassthroughEntry;
using Original = Bale.Core.Tests.Reference.DetailLabels;

namespace Bale.Core.Tests;

/// <summary>
/// A viewer on a title's page, at random. What happens is told to the page in Rust and to the parts of the C# page whose
/// place it took (Reference/TitlePageChoiceReference.cs). After each step both say, offer, start and write the same. A walk
/// stays on its thread: the display of the C# rules is that thread's.
/// </summary>
internal sealed class TitlePageWalk : IDisposable
{
    private const string NotSaved = "Couldn't save that playback choice. Try again.";
    private const string NotReadAgain = "Saved, but couldn't refresh playback choices. Try again.";
    private const string NotUpdated = "Couldn't update that. Try again.";
    private const string NoNewState = "Updated, but couldn't refresh this title. Try again.";
    private const string NoNewEpisodes = "Updated, but couldn't refresh episodes. Try again.";

    private static readonly PlaybackSelectorKind[] Selectors =
        [PlaybackSelectorKind.Audio, PlaybackSelectorKind.Subtitles, PlaybackSelectorKind.Edition, PlaybackSelectorKind.Version];

    private readonly Random _random;
    private readonly TitleFilesGenerator _answers;
    private readonly TitleWalkServer _server;
    private readonly Counts _seen;
    private readonly BaleCoreTitlePage _page = BaleCoreTitlePage.Open();
    private readonly Original.ReferencePageChoice _choice = new();
    private readonly Original.ReferencePageRecords _records = new();
    private readonly List<string> _happened = [];
    private readonly List<Waiting> _waiting = [];
    // The open selector.
    private (ItemDetail Of, PlaybackSelectorKind Kind, PlaybackSelectorOption[] Rows)? _menu;
    // The rows of earlier ones.
    private readonly List<PlaybackSelectorOption> _olderRows = [];
    // Counts the picks of a track, with the title of the last one: what the server says about an earlier one is of no interest.
    private int _trackPicks;
    private string? _lastPickOf;
    private string _alert = string.Empty;
    // What the last drawing said, and the values it was made of, which the rows of "…" have too.
    private Shown? _shown;
    private Original.PlaybackSummaryValues _values = Original.PlaybackSummaryValues.Empty;
    // The page has its new state still to read after a Watched write, not only after a return.
    private bool _isWatchedWritten;
    private bool _isAway;
    // Its seasons and episodes don't come at once.
    private readonly bool _isSlow;

    /// <summary>What the page has asked for and not been answered yet.</summary>
    /// <param name="Pick">The pick of a track it is for.</param>
    private sealed record Waiting(uint Ask, string What, TitlePageStep Step, int Pick)
    {
        /// <summary>The page has asked again since.</summary>
        public bool IsDropped { get; set; }
    }

    public TitlePageWalk(int seed, TitleWalkServer server, Counts seen)
    {
        _random = new Random(seed);
        _answers = new TitleFilesGenerator(_random);
        (_server, _seen) = (server, seen);
        _isSlow = _answers.Chance(25);
    }

    /// <summary>All that was told to the page.</summary>
    public string Path => string.Join("\n  ", _happened);

    public void Dispose()
    {
        _page.Dispose();
        Original.ReferenceDisplay.Match = null;
    }

    public void Go(int steps)
    {
        Original.ReferenceDisplay.Match = null;
        Open();
        Compare();
        for (; steps > 0; steps--)
        {
            Next();
            AnswerTheRest();
            Compare();
        }
    }

    /// <summary>A film, something else that plays itself, a series, or an episode or a season that gives way to its series.</summary>
    private void Open()
    {
        var id = _answers.Pick(new[] { "film", "film", "film", "show", "show", "show", "e1", "s-2" });
        var type = _answers.Pick(new[] { "movie", "movie", "movie", "episode", "video", "audiobook" });
        _server.Begin(_answers, id == "film" ? type : "movie");
        if (_answers.Chance(50)) Viewer();
        Tell(new TitlePageEvent.Open(id, null, null, null));
        if (_answers.Chance(10))
        {
            Tell(new TitlePageEvent.Failed(Taken("title").Ask, NotFound: false, string.Empty));
            Tell(new TitlePageEvent.Open(id, null, null, null));
        }
        var opened = _server.Read(id);
        _records.Keep([id], [opened], isState: false);
        Tell(new TitlePageEvent.Answer(Taken("title").Ask), opened.Files.Title);
        if (opened.SeriesEntry is { } entry)
        {
            var title = Taken("title");
            if (_answers.Chance(25))
            {
                Tell(new TitlePageEvent.Failed(title.Ask, NotFound: false, string.Empty));
            }
            else
            {
                var series = _server.Read(entry.SeriesId);
                _records.Keep(entry.EpisodeId is null ? [entry.SeriesId] : [entry.SeriesId, id], [series], isState: false);
                Tell(new TitlePageEvent.Answer(title.Ask), series.Files.Title);
            }
        }
        AnswerTheRest();
    }

    private Waiting Taken(string what)
    {
        var part = _waiting.Find(part => part.What == what)!;
        _waiting.Remove(part);
        return part;
    }

    private void Next()
    {
        if (_waiting.Count > 0 && _answers.Chance(30)) Answer(_answers.Pick(_waiting), fails: _answers.Chance(30));
        else if (_answers.Chance(10)) Viewer();
        else if (_answers.Chance(15)) _server.Change(_answers, _seen);
        else if (_isAway) Back();
        // A return from the player goes on to the next episode when that is here, whatever is open.
        else if (_menu is not null && _answers.Chance(25)) Focus();
        else if (_menu is not null) Pick();
        else
            switch (_random.Next(20))
            {
                case < 13:
                    OpenSelector();
                    break;
                case 13:
                    Focus();
                    break;
                case 14 or 15:
                    Toggle();
                    break;
                case 16 or 17:
                    (_isAway, _menu) = (true, null);
                    Tell(new TitlePageEvent.Left());
                    break;
                case 18:
                    StartAnother();
                    break;
                default:
                    PickFile();
                    break;
            }
    }

    /// <summary>What the choice doesn't go by is over at once.</summary>
    private void AnswerTheRest()
    {
        while (_waiting.Find(part => part.What is "art" or "similar" or "collections" || (!_isSlow && part.What is "seasons" or "episodes")) is { } part)
            Answer(part, fails: part.What is not ("seasons" or "episodes"));
    }

    private void Answer(Waiting part, bool fails)
    {
        _waiting.Remove(part);
        var ids = _page.Ids();
        var isLastPick = part.Pick == _trackPicks;
        BaleCorePage? answer = null;
        string? readsTracks = null;
        switch (part)
        {
            case { What: "seasons" }:
                (fails, answer) = (false, _server.Seasons);
                break;
            case { What: "episodes", Step: TitlePageStep.Read { Season: { } season } }:
                (fails, answer) = (false, _server.Episodes(season));
                break;
            case { What: "episode", Step: TitlePageStep.Read { Id: { } id } } when !fails:
                var episode = _server.Read(id);
                answer = episode.Files.Title;
                if (!part.IsDropped && ids?.Play == id) _records.Keep([ids.Title, id], [episode], isState: false);
                break;
            case { What: "state", Step: TitlePageStep.Read read } when !fails:
                answer = _server.State(read);
                if (part.IsDropped) break;
                var titles = new[] { read.Id, read.Playing }.OfType<string>().Select(_server.Read).ToArray();
                _records.Keep(new[] { ids!.Title, ids.Play }.OfType<string>()
                    .Where(id => _records.Of(id) is not null || titles.Any(title => title.ContentId == id)), titles, isState: true);
                _seen.Add(_isWatchedWritten ? "new state after a write" : "new state after a return");
                _isWatchedWritten = false;
                break;
            case { What: "state", IsDropped: false }:
                if (_isWatchedWritten) _alert = _records.Of(ids!.Title)!.PlaysEpisodes ? NoNewEpisodes : NoNewState;
                _isWatchedWritten = false;
                break;
            case { What: "flag", Step: TitlePageStep.Write write }:
                if (fails) _alert = NotUpdated;
                if (fails || write.Flag != "watched") break;
                _isWatchedWritten = true;
                DropWatched();
                break;
            case { What: "save", Step: TitlePageStep.Save }:
                _seen.Add(isLastPick ? fails ? "save refused" : "saved" : "end of an older save");
                if (!isLastPick) break;
                if (fails) _alert = NotSaved;
                else readsTracks = _lastPickOf;
                break;
            case { What: "tracks", Step: TitlePageStep.Read { Id: { } id } }:
                _seen.Add(isLastPick ? fails ? "tracks not read" : "tracks read" : "tracks of an older pick");
                if (isLastPick && fails) _alert = NotReadAgain;
                if (fails) break;
                var again = _server.Read(id);
                answer = again.Files.Title;
                if (!isLastPick) break;
                _records.TakeTracks(again, ids!.Title);
                // New in Rust: when the viewer has gone to another episode and back meanwhile, this is its own title too.
                if (ids.Play == id && _records.Of(id) is null) _records.Keep([ids.Title, id], [again], isState: false);
                break;
        }
        Tell(fails ? new TitlePageEvent.Failed(part.Ask, NotFound: false, string.Empty) : new TitlePageEvent.Answer(part.Ask), answer, readsTracks);
        if (part.What == "state") answer?.Dispose();
    }

    /// <summary>What the server knows has changed: the page asks for it again.</summary>
    private void DropWatched()
    {
        foreach (var part in _waiting.Where(part => part.What is "episode" or "seasons" or "episodes" or "state")) part.IsDropped = true;
    }

    /// <summary>Another display, or the viewer's settings are read, maybe with other values than before.</summary>
    private void Viewer()
    {
        if (_answers.Chance(50))
            Original.ReferenceDisplay.Match = _answers.Chance(25) ? null : new(_answers.Pick(new[] { 480, 720, 1080, 1440, 2160, 4320 }), Claims());
        if (_choice.Auto is null || _answers.Chance(60)) _choice.Auto = new Original.ReferenceAutoTracks(_answers.Pick(TitleFilesGenerator.Languages), Subtitles(), Audio());
        _seen.Add(Original.ReferenceDisplay.Match is null ? "no match" : "match");
        JsonElement? match = Original.ReferenceDisplay.Match is { } display
            ? JsonSerializer.SerializeToElement(display, BaleCoreJson.Default.DisplayVersionMatch) : null;
        Tell(new TitlePageEvent.Viewer(match, new(_choice.Auto.AudioLanguage, _choice.Auto.Subtitles, _choice.Auto.Audio)));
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

    /// <summary>What Play plays, as the page has it.</summary>
    private ItemDetail? Playable()
    {
        var ids = _page.Ids()!;
        var title = _records.Of(ids.Title)!;
        return title.PlaysEpisodes ? _records.Of(ids.Play) : title;
    }

    private void OpenSelector()
    {
        // The tracks more often: they are saved.
        var (kind, playable) = (Selectors[_answers.Pick(new[] { 0, 0, 1, 1, 2, 3 })], Playable());
        var expected = playable is null ? null : _choice.Menu(kind, playable);
        var rows = _page.Menu(kind);
        _happened.Add($"open {kind}");
        Assert.Equal(expected, rows);
        _menu = rows is null ? null : (playable!, kind, rows);
    }

    /// <summary>A row of the open selector; now and then one of an earlier one, or one no title has.</summary>
    private void Pick()
    {
        var (of, kind, rows) = _menu!.Value;
        _menu = null;
        var row = _random.Next(100) switch
        {
            < 10 => new PlaybackSelectorOption("", "", false, FileId: "gone", TrackIndex: 9, EditionId: "gone"),
            < 18 when _olderRows.Count > 0 => _answers.Pick(_olderRows),
            _ => _answers.Pick(rows.Where(row => row.IsEnabled).ToArray()),
        };
        _olderRows.AddRange(rows);
        var pick = kind switch
        {
            PlaybackSelectorKind.Edition => new TitlePageEvent.Pick(kind, Edition: row.EditionId),
            PlaybackSelectorKind.Version => new TitlePageEvent.Pick(kind, File: row.FileId),
            _ => new TitlePageEvent.Pick(kind, Track: row.TrackIndex),
        };
        if (Playable()?.ContentId != of.ContentId)
        {
            _seen.Add("pick for a title that no longer plays");
            Assert.Empty(Tell(pick));
            return;
        }

        var picked = _choice.Pick(of, kind, row);
        _seen.Add($"{kind}");
        _alert = picked.IsRefused ? NotSaved : string.Empty;
        if (picked.IsRefused) _seen.Add("no such track");
        if (picked.IsReadAgain || picked.IsRefused) (_trackPicks, _lastPickOf) = (_trackPicks + 1, of.ContentId);
        // The choice of another title than a film or an episode is saved nowhere, but the title is read again all the same.
        Tell(pick, readsTracks: picked is { IsReadAgain: true, Write: null } ? of.ContentId : null, saves: picked.Write);
    }

    /// <summary>The debug server's pick of a file, for which it reads the title.</summary>
    private void PickFile()
    {
        if (Playable() is not { } playable) return;
        var read = _server.Read(playable.ContentId);
        if (read.Versions.Select(version => version.FileId).OfType<string>().ToArray() is not { Length: > 0 } files) return;
        var file = _answers.Pick(files);
        _seen.Add("file of the debug server");
        _choice.Pick(read, PlaybackSelectorKind.Version, new(string.Empty, string.Empty, false, FileId: file));
        _records.TakeTracks(read, _page.Ids()!.Title, withPosition: true);
        Tell(new TitlePageEvent.Pick(PlaybackSelectorKind.Version, File: file), read.Files.Title);
    }

    /// <summary>Focus goes to an episode, which Play plays then.</summary>
    private void Focus()
    {
        if (_page.Ids()!.Play is null) return;
        Tell(new TitlePageEvent.Focus("episodes", _answers.Pick(TitleWalkServer.EpisodeIds), Column: 0, Slot: 1));
    }

    private void Toggle()
    {
        if (_waiting.Any(part => part.What == "flag")) return;
        _alert = string.Empty;
        Tell(new TitlePageEvent.Toggle(_answers.Pick(new[] { "watched", "watched", "favorite" })));
    }

    /// <summary>The viewer comes back, maybe from the player.</summary>
    private void Back()
    {
        var ids = _page.Ids()!;
        if (_answers.Chance(40))
        {
            var (audio, subtitle) = (_answers.Chance(50), _answers.Chance(50));
            _seen.Add("saved in the player");
            _choice.Saved(new(ids.Owner, audio, subtitle));
            Tell(new TitlePageEvent.Saved(audio, subtitle));
        }
        _isAway = false;
        var hasChanged = _answers.Chance(70);
        if (hasChanged)
        {
            _records.AreOld();
            DropWatched();
        }
        var played = _answers.Pick(TitleWalkServer.EpisodeIds);
        Tell(new TitlePageEvent.Back(hasChanged, ids.Play is null || _answers.Chance(50) ? null
            : new(played, played == "e3" ? 2 : 1, Finished: null, Started: ids.Play)));
    }

    /// <summary>A start of an episode by its card, or of a title the page has to read again first.</summary>
    private void StartAnother()
    {
        var id = _page.Ids()!.Play is null ? _page.Play()?.Id : _answers.Pick(TitleWalkServer.EpisodeIds);
        if (id is null) return;
        var (record, now) = (_records.ToPlay(id), _page.Title(id));
        Assert.Equal(record is null, now is null);
        if (record is null) _seen.Add("start that reads the title");
        var title = record ?? _server.Read(id);
        _happened.Add($"start {id}");
        AssertSameStart(title, now?.Detail() ?? title);
        // The page is drawn when the viewer comes back from there.
        CompareTop();
    }

    /// <summary>The page goes on, and asks for what the C# page would have.</summary>
    /// <param name="readsTracks">The title that is read again for its tracks.</param>
    /// <param name="saves">The choice that is saved.</param>
    private TitlePageStep[] Tell(TitlePageEvent happened, BaleCorePage? answer = null, string? readsTracks = null, JsonObject? saves = null)
    {
        _happened.Add(JsonSerializer.Serialize(happened, TitlePageJson.Default.TitlePageEvent));
        var steps = _page.Step(happened, answer);
        foreach (var step in steps)
        {
            Waiting? asked = step switch
            {
                TitlePageStep.Read read => new(read.Ask, read.What, step, _trackPicks),
                TitlePageStep.Write write => new(write.Ask, "flag", step, _trackPicks),
                TitlePageStep.Save save => new(save.Ask, "save", step, _trackPicks),
                _ => null,
            };
            if (asked is null) continue;
            _happened.Add($"  asks {asked.Ask}: {asked.What} {(step as TitlePageStep.Read)?.Id}");
            _waiting.Add(asked);
        }
        var tracks = steps.OfType<TitlePageStep.Read>().Where(read => read.What == "tracks").Select(read => read.Id);
        Assert.Equal(readsTracks is null ? [] : [readsTracks], tracks);
        var saved = steps.OfType<TitlePageStep.Save>().Select(save => new JsonObject
        {
            ["owner_id"] = save.OwnerId, ["kind"] = save.Kind.Word(), ["body"] = save.Body is { } body ? JsonNode.Parse(body.GetRawText()) : null,
        }).SingleOrDefault();
        Assert.True(JsonNode.DeepEquals(saves, saved), $"saved before: {saves?.ToJsonString()}\nand now:      {saved?.ToJsonString()}");

        if (_page.Ids() is { } ids)
        {
            // New in Rust: the own title of an episode that Play no longer plays is gone at once. C# had it until the next one's
            // came, so that going back sooner needed no read.
            _records.Keep(new[] { ids.Title, ids.Play }.OfType<string>().Where(id => _records.Of(id) is not null), [], isState: false);
            // Without a view nothing is drawn.
            if (_isAway) return steps;
            if (steps.OfType<TitlePageStep.Draw>().Any()) CompareTop();
            else Assert.Equal(_shown, Top());
        }
        return steps;
    }

    /// <summary>A drawing, as far as it goes by the choice.</summary>
    private void CompareTop()
    {
        var ids = _page.Ids()!;
        var progress = _page.Progress();
        var (title, playing) = (_records.Of(ids.Title)!, _records.Of(ids.Play));
        var isToCome = ids.Play is null ? !progress.SeasonsRead : progress.PlayLoading;
        _values = _choice.Values(title, ids.Play, playing, isToCome);
        if (isToCome) _seen.Add(_values.Version is null ? "nothing to say yet" : "last values stay");
        _shown = Top()!;
        Assert.Equal(_alert, _shown.Alert);
        // In the line's place.
        if (_alert.Length == 0) Assert.Equal(Original.ReferencePageChoice.Line(_values), _shown.Details);
        Assert.Equal(RustDetailItemsReference.Actions(title, hasTrailer: false, Row(ids.Play, playing), playing, _choice.Picks(title.PlaysEpisodes ? playing : title))
            .Select(action => (action.Kind, action.Label, action.Detail)), _shown.Actions);
    }

    /// <summary>What the page is asked between two drawings.</summary>
    private void Compare()
    {
        if (_isAway || _page.Ids() is not { } ids) return;
        if (_alert.Length > 0)
        {
            _seen.Add("alert");
            _alert = string.Empty;
            Tell(new TitlePageEvent.Alert(string.Empty));
        }
        var title = _records.Of(ids.Title)!;
        Assert.Equal(ReferencePlaybackTrackChoices.OwnerId(title), ids.Owner);
        var playable = title.PlaysEpisodes ? _records.Of(ids.Play) : title;
        var more = _page.More();
        Assert.Equal(_choice.Rows(title, playable, _values), more.Rows[..more.DividerBefore].Select(row => (row.Selector!.Value, row.Label, row.Value)));
        Assert.All(more.Rows[more.DividerBefore..], row => Assert.Null(row.Selector));
        // Asking for the rows opens a selector: a pick is of the title it was opened for.
        if (_menu is null)
            foreach (var kind in Selectors) Assert.Equal(playable is null ? null : _choice.Menu(kind, playable), _page.Menu(kind));

        if (_page.Play() is not { } play) return;
        var (record, now) = (_records.ToPlay(play.Id), _page.Title(play.Id));
        Assert.Equal(record is null, now is null);
        if (record is not null) AssertSameStart(record, now!.Detail());
    }

    /// <summary>An episode's facts for its Play button: from its row, or from its own title until its season is here.</summary>
    private EpisodeCard? Row(string? id, ItemDetail? own) => id is null ? null : _page.Card("episodes", id)?.Episode
        ?? new EpisodeCard(id, own!.SeasonNumber ?? 0, own.EpisodeNumber ?? 0, own.Title, null, null, null, null, null, false)
        {
            ResumeSeconds = own.ResumeSeconds, DurationSeconds = own.DurationSeconds,
        };

    /// <summary>What the player is started with.</summary>
    private void AssertSameStart(ItemDetail expected, ItemDetail title)
    {
        Assert.Equal(Facts(expected), Facts(title));
        var selection = _choice.Launch(expected);
        var start = _page.Launch(title.Files.Title);
        Assert.Equal((selection, _choice.StartsOver(expected)), (start.Selection, start.StartsOver));
        if (start.StartsOver) _seen.Add("starts over");
        if (selection.FileId is not null) _seen.Add("starts a picked file");
        if (selection.EditionId is not null) _seen.Add("starts a picked edition");
        if (selection.AudioIndex is not null) _seen.Add("starts picked audio");
        if (selection.SubtitleIndex is >= 0) _seen.Add("starts subtitles");
    }

    /// <summary>
    /// New in Rust: the title has the page's newest flags, and what a series would play. The player reads neither.
    /// </summary>
    private static string Facts(ItemDetail title) =>
        JsonSerializer.Serialize(title with { Flags = new(false, false, false), PlayTargetId = string.Empty, PlaySeasonNumber = null });

    private sealed record Shown(string Details, string Alert, (string Kind, string Label, string? Detail)[] Actions)
    {
        public bool Equals(Shown? other) => other is not null && Details == other.Details && Alert == other.Alert && Actions.SequenceEqual(other.Actions);
        public override int GetHashCode() => Details.GetHashCode(StringComparison.Ordinal);
    }

    /// <summary>What the hero and the buttons say; null without a title.</summary>
    private Shown? Top()
    {
        using var drawing = _page.DrawTop(new(Preferences: null, PosterWidth: 200, RasterScale: 1));
        using var json = JsonDocument.Parse(Encoding.UTF8.GetString(drawing.Span));
        if (json.RootElement.ValueKind == JsonValueKind.Null) return null;
        var hero = json.RootElement.GetProperty("hero");
        return new(Text(hero, "details") ?? string.Empty, Text(hero, "alert") ?? string.Empty,
            json.RootElement.GetProperty("actions").EnumerateArray().Select(action => (Text(action, "kind")!, Text(action, "label")!, Text(action, "detail"))).ToArray());

        static string? Text(JsonElement of, string name) => of.TryGetProperty(name, out var text) ? text.GetString() : null;
    }

    /// <summary>How often a thing happened.</summary>
    internal sealed class Counts : Dictionary<string, int>
    {
        public static readonly string[] Kinds =
        [
            "match", "no match", "nothing to say yet", "last values stay", "alert", "other effective audio", "other files", "other position",
            "Edition", "Version", "Audio", "Subtitles", "no such track", "saved", "save refused", "end of an older save",
            "tracks read", "tracks not read", "tracks of an older pick", "pick for a title that no longer plays", "file of the debug server",
            "saved in the player", "new state after a write", "new state after a return", "start that reads the title",
            "starts over", "starts a picked file", "starts a picked edition", "starts picked audio", "starts subtitles",
        ];

        public void Add(string what) => this[what] = this.GetValueOrDefault(what) + 1;
    }
}
