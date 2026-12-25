using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Core.Settings;

namespace Bale.Core.Detail;

/// <summary>A title's page on screen, as <see cref="TitlePage"/> uses it.</summary>
public interface ITitlePageView
{
    /// <summary>Asked before each drawing.</summary>
    TitlePageLook Look();

    /// <param name="drawing">What bale_ui_detail_set reads; it is gone once this returns.</param>
    void DrawAll(ReadOnlySpan<byte> drawing);

    /// <summary>The hero and the buttons alone.</summary>
    /// <param name="drawing">What bale_ui_detail_set_top reads, likewise.</param>
    void DrawTop(ReadOnlySpan<byte> drawing);

    /// <param name="shape">"series", "movie" or, while nothing says what the title is, "none".</param>
    void ShowLoading(string shape);

    /// <summary>The title can't be shown. Retry is <see cref="TitlePage.Retry"/>.</summary>
    void ShowError(string message);
}

/// <summary>What a drawing says that the page doesn't know.</summary>
/// <param name="Overlays">Null: no badges.</param>
public sealed record TitlePageLook(LayoutTokens Tokens, double RasterScale, CardOverlayPreferences? Overlays);

/// <summary>What decides the tracks nobody picked: the viewer's settings, and what the console can play.</summary>
public sealed record AutoTracks(string? AudioLanguage, SubtitleAutoContext? Subtitles, ClientAudioCapabilities Audio);

/// <summary>The viewer's own subtitle settings, over which a title lays the server's for it.</summary>
/// <param name="PreferredLanguage">Null: no preference. "" would be: no subtitles.</param>
public sealed record SubtitleAutoContext(string? PreferredLanguage, string? Mode = null, bool ShowForced = false);

/// <summary>What the player is started with.</summary>
/// <param name="StartsOver">The saved position belongs to another edition or part than the chosen one: there is no Resume.</param>
public sealed record TitlePageLaunch(ItemDetail Title, PlaybackSelection Selection, bool StartsOver);

/// <summary>
/// Runs a title's page. Rust holds the page and decides what it reads, writes and shows
/// (native/bale-core/src/title_page.rs); this tells it what happens, one event at a time, and carries out the steps it answers
/// with, all on the thread that uses it. It lives as long as the page's entry in the back stack; the view comes and goes.
/// </summary>
public sealed class TitlePage : IDisposable
{
    private readonly DetailFeed _feed;
    private readonly PlaybackSettingsFeed _settings;
    private readonly TitlePageEvent _open;
    private readonly string? _library;
    private readonly Action<string, Exception> _log;
    private readonly BaleCoreTitlePage _page = BaleCoreTitlePage.Open();
    // Ends the reads. A write goes on after the page is gone.
    private readonly CancellationTokenSource _closed = new();
    private readonly Queue<Action> _turns = new();
    private bool _isTakingTurns;
    private ITitlePageView? _view;
    private bool _wasOpened;
    // DetailFeed.Changes when the page was last on screen.
    private int _changesSeen;
    // What a return reads starts after this.
    private Task _settled = Task.CompletedTask;
    // The display that Rust's Auto goes by.
    private DisplayVersionMatch? _display;

    /// <param name="kind">The type of the card that opens the page; null when nothing says it.</param>
    /// <param name="log">Is told what failed. An exception may name an address.</param>
    /// <param name="season">The season a series opens on; null for the one of its play target.</param>
    /// <param name="episode">The episode of that season; null for the one the season suggests.</param>
    /// <param name="library">The library the title is opened from (<see cref="DetailFeed.GetAsync"/>).</param>
    public TitlePage(SiloClient client, string id, string? kind, Action<string, Exception> log, long? season = null, string? episode = null,
        string? library = null)
    {
        ArgumentNullException.ThrowIfNull(client);
        _feed = client.Detail;
        _settings = client.Settings;
        _open = new TitlePageEvent.Open(id, kind, season, episode);
        _library = library;
        _log = log;
    }

    // The questions. While the page of an ended entry fades out, bale_ui may still ask them: they are answered as before the
    // title is here.

    /// <summary>What the page is about; null before it has its title.</summary>
    public TitlePageIds? Ids() => IsClosed ? null : _page.Ids();

    /// <summary>What Play plays; null while nothing can.</summary>
    public TitlePagePlay? Play() => IsClosed ? null : _page.Play();

    /// <param name="row">The <c>kind</c> of the card's section in the drawing.</param>
    /// <param name="item">The card's id there. Null comes back when the page no longer has it.</param>
    public TitlePageCard? Card(string row, string item) => IsClosed ? null : _page.Card(row, item);

    /// <inheritdoc cref="BaleCoreTitlePage.Pictures"/>
    public Uri?[] Pictures(string[] keys) => IsClosed ? new Uri?[keys.Length] : _page.Pictures(keys);

    /// <summary>The rows of "…"; none before the page has its title.</summary>
    public TitlePageMore More()
    {
        TellDisplay();
        return IsClosed ? new(Array.Empty<TitlePageMoreRow>(), DividerBefore: 0) : _page.More();
    }

    /// <summary>The rows of a selector, whose <see cref="Pick"/> is the next; null when it can't open.</summary>
    public PlaybackSelectorOption[]? Menu(PlaybackSelectorKind kind)
    {
        TellDisplay();
        return IsClosed ? null : _page.Menu(kind);
    }

    /// <summary>The shown file of what Play plays, when it is an AV1 one whose title is here.</summary>
    public (TitleFiles Files, string? FileId)? Av1File() => !IsClosed && _page.Av1File() is { } shown && _page.Title(shown.Title) is { } title
        ? (new TitleFiles(title), shown.File) : null;

    /// <inheritdoc cref="BaleCoreTitlePage.Reader"/>
    public SynopsisReaderContent? Reader() => IsClosed ? null : _page.Reader();

    /// <inheritdoc cref="BaleCoreTitlePage.Trailer"/>
    public TrailerCard? Trailer() => IsClosed ? null : _page.Trailer();

    public TitlePageProgress Progress() => IsClosed ? new("loading", SeasonsRead: false, PlayLoading: false, HasCast: false) : _page.Progress();

    /// <summary>What Auto goes by besides the display; null until it is known.</summary>
    public AutoTracks? Auto { get; private set; }

    /// <summary>
    /// The page is on screen: for the first time, or again, as it was left. When something may have changed the title since
    /// (<paramref name="changed"/>, <see cref="DetailFeed.Changes"/>), it is read again once the writes on their way are over.
    /// </summary>
    /// <param name="changed">This page started the player.</param>
    /// <param name="played">What the player left (<see cref="SeriesPlaybackReturn"/>), when the viewer comes from there.</param>
    /// <param name="started">The title this page started the player with.</param>
    public void Attach(ITitlePageView view, bool changed = false, SeriesPlaybackReturn? played = null, string? started = null)
    {
        _view = view;
        if (!_wasOpened)
        {
            _wasOpened = true;
            Retry();
            return;
        }
        changed |= _feed.Changes != _changesSeen;
        if (changed) _settled = SettleAsync();
        Tell(new TitlePageEvent.Back(changed, played is null ? null
            : new(played.EpisodeId, played.SeasonNumber, played.UnresolvedFinishedEpisodeNumber, started)));
    }

    /// <summary>What was read before the last write or the player's end is out of the way.</summary>
    private async Task SettleAsync()
    {
        await _feed.WhenWritesSettledAsync();
        _feed.ForgetAll();
    }

    /// <summary>The page is no longer on screen. What it asked for still counts, and it asks for nothing more.</summary>
    public void Detach()
    {
        _view = null;
        _changesSeen = _feed.Changes;
        Tell(new TitlePageEvent.Left());
    }

    /// <summary>Reads the title from the start.</summary>
    public void Retry() => Tell(_open);

    public void Tell(TitlePageEvent happened) => InTurn(() => Carry(_page.Step(happened)));

    /// <summary>Draws everything again: the badges look different now.</summary>
    public void DrawAll() => InTurn(() => Draw(all: true));

    /// <summary>What decides the tracks nobody picked is known, or was read again.</summary>
    public void GoBy(AutoTracks auto) => InTurn(() =>
    {
        Auto = auto;
        TellViewer();
    });

    /// <summary>The viewer chose this row of the open selector. The server gets a track, not a file or an edition.</summary>
    public void Pick(PlaybackSelectorKind kind, PlaybackSelectorOption row) =>
        Tell(new TitlePageEvent.Pick(kind, row.FileId, row.EditionId, row.TrackIndex));

    /// <summary>Picks a file of <paramref name="read"/>, which is the page's title as it was just read for that: the page may not know the file.</summary>
    public void PickFile(ItemDetail read, string fileId) =>
        InTurn(() => Carry(_page.Step(new TitlePageEvent.Pick(PlaybackSelectorKind.Version, fileId), read.Files.Title)));

    /// <summary>
    /// Starts the title <paramref name="id"/> with the file and the tracks the page shows. The page's own title will do, except
    /// after a return for which it is still being read again: that one is waited for. Null once the page has ended.
    /// </summary>
    public async Task<TitlePageLaunch?> LaunchAsync(string id)
    {
        if (IsClosed) return null;
        var title = _page.Title(id)?.Detail() is { } shown ? shown with { LibraryId = _library } : null;
        if (title is null)
        {
            await _settled;
            title = await _feed.GetAsync(id, _library);
            if (IsClosed) return null;
        }
        TellDisplay();
        var start = _page.Launch(title.Files.Title);
        return new(title, start.Selection, start.StartsOver);
    }

    /// <summary>The page won't be shown again.</summary>
    public void Dispose()
    {
        _view = null;
        _closed.Cancel();
        _page.Dispose();
    }

    private bool IsClosed => _closed.IsCancellationRequested;

    /// <summary>
    /// Auto goes by the connected display too. It may be another one after each visit elsewhere, and in the app's first seconds it
    /// isn't known yet: every turn looks, and so does each question that depends on it.
    /// </summary>
    private void TellDisplay()
    {
        if (!ReferenceEquals(_display, DisplayVersionMatch.Current)) InTurn(static () => { });
    }

    private void TellViewer()
    {
        _display = DisplayVersionMatch.Current;
        JsonElement? match = _display is { } display
            ? JsonSerializer.SerializeToElement(display, BaleCoreJson.Default.DisplayVersionMatch) : null;
        Carry(_page.Step(new TitlePageEvent.Viewer(match, Auto)));
    }

    /// <summary>What comes while steps are carried out waits its turn: an answer from the cache, or focus after a drawing.</summary>
    private void InTurn(Action turn)
    {
        _turns.Enqueue(turn);
        if (_isTakingTurns) return;
        _isTakingTurns = true;
        while (!IsClosed && _turns.TryDequeue(out var next))
        {
            try
            {
                if (!ReferenceEquals(_display, DisplayVersionMatch.Current)) TellViewer();
                next();
            }
            catch (Exception ex)
            {
                _log("Title page", ex);
            }
        }
        _isTakingTurns = false;
    }

    private void Carry(TitlePageStep[] steps)
    {
        foreach (var step in steps)
        {
            if (IsClosed) return;
            switch (step)
            {
                case TitlePageStep.Read part:
                    _ = ReadAsync(part);
                    break;
                case TitlePageStep.Write write:
                    _ = WriteAsync(write.Ask, write.Flag, _feed.WriteFlagAsync(write.Id, write.Flag, write.On));
                    break;
                case TitlePageStep.Save save:
                    _ = WriteAsync(save.Ask, "playback choice", _feed.SaveTrackChoiceAsync(save.OwnerId, save.Kind, save.Body));
                    break;
                case TitlePageStep.State { Loading: { } shape }:
                    _view?.ShowLoading(shape);
                    break;
                case TitlePageStep.State { Error: { } message }:
                    _view?.ShowError(message);
                    break;
                case TitlePageStep.Draw { What: var what }:
                    Draw(all: what == "all");
                    break;
            }
        }
    }

    private void Draw(bool all)
    {
        if (_view is not { } view) return;
        var look = view.Look();
        var options = new TitlePageDrawOptions(look.Overlays?.Native, look.Tokens.Poster.Width, look.RasterScale,
            DateOnly.FromDateTime(DateTime.Now));
        using var drawing = all ? _page.Draw(options) : _page.DrawTop(options);
        // Nothing is drawn before the page has its title.
        if (drawing.Span.SequenceEqual("null"u8)) return;
        if (all) view.DrawAll(drawing.Span);
        else view.DrawTop(drawing.Span);
    }

    /// <summary>Reads a part of the page and tells how that went.</summary>
    private async Task ReadAsync(TitlePageStep.Read part)
    {
        var token = _closed.Token;
        var id = part.Id ?? string.Empty;
        try
        {
            // The choice of a track is in its own answer already.
            if (part.What != "tracks") await _settled.WaitAsync(token);
            switch (part.What)
            {
                case "title" or "episode" or "tracks":
                    var read = part.What == "tracks" ? _feed.ReadAgainAsync(id, _library) : _feed.GetAsync(id, _library);
                    var title = await read.WaitAsync(token);
                    // The feed's cache keeps this one: it isn't disposed here.
                    InTurn(() => Carry(_page.Step(new TitlePageEvent.Answer(part.Ask), title.Files.Title)));
                    break;
                case "seasons":
                    TakeAnswer(part, await _feed.SeasonsPageAsync(id, _library, token));
                    break;
                case "episodes":
                    TakeAnswer(part, await _feed.EpisodesPageAsync(id, part.Season!.Value, part.SeasonId, _library, token));
                    break;
                case "similar":
                    TakeAnswer(part, await _feed.SimilarPageAsync(id, token));
                    break;
                case "collections":
                    var (row, cards) = await _feed.CollectionsPageAsync(id, part.Type!, token);
                    TakeAnswer(part, cards, row);
                    break;
                case "art":
                    var titleArt = _settings.RefreshTitleArtAsync();
                    var images = _settings.RefreshEpisodeImagesAsync();
                    var art = new TitlePageArt(await titleArt.WaitAsync(token),
                        PageSectionsOptions.EpisodeImagesName(await images.WaitAsync(token)));
                    TakeAnswer(part, null, JsonSerializer.SerializeToElement(art, TitlePageJson.Default.TitlePageArt));
                    break;
                case "state":
                    TakeAnswer(part, await _feed.StateAsync(id, part.Series, part.Playing, part.Seasons ?? [], _library, token));
                    break;
                default:
                    throw new InvalidOperationException($"A title's page has no part {part.What}.");
            }
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            _log($"Title page: read {part.What}", ex);
            Tell(new TitlePageEvent.Failed(part.Ask, ex is ApiException { ResponseStatusCode: 404 },
                FailureText.For(ex, "Couldn't load this title.")));
        }
    }

    /// <param name="page">Is disposed once the title's page has taken it.</param>
    private void TakeAnswer(TitlePageStep.Read part, BaleCorePage? page, JsonElement? facts = null) => InTurn(() =>
    {
        using (page) Carry(_page.Step(new TitlePageEvent.Answer(part.Ask, facts), page));
    });

    /// <summary>Tells how a write went.</summary>
    private async Task WriteAsync(uint ask, string what, Task write)
    {
        try
        {
            await write;
            Tell(new TitlePageEvent.Answer(ask));
        }
        catch (Exception ex)
        {
            _log($"Title page: write {what}", ex);
            Tell(new TitlePageEvent.Failed(ask, NotFound: false, Message: string.Empty));
        }
    }
}
