using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Core.Settings;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Detail;

/// <summary>A title's page on screen, as <see cref="TitlePage"/> uses it.</summary>
public interface ITitlePageView
{
    /// <summary>Asked before each drawing.</summary>
    TitlePageLook Look(TitlePageLine line);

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

/// <summary>Whose tracks the details line names.</summary>
/// <param name="Play">The episode Play plays; null without one, and for a title that plays itself.</param>
/// <param name="Playing">That episode's own title, once it is here.</param>
/// <param name="Transitioning">What Play plays, or its own title, is still to come: the line before this one stays.</param>
public sealed record TitlePageLine(ItemDetail Title, string? Play, ItemDetail? Playing, bool Transitioning)
{
    /// <summary>What Play plays: a series' episode, null until its own title is here, and never the series' files.</summary>
    public ItemDetail? Playable => Title.PlaysEpisodes ? Playing : Title;
}

/// <summary>What a drawing says that the page doesn't know.</summary>
/// <param name="Overlays">Null: no badges.</param>
/// <param name="Playback">What would play, which the details line says after the credit (<see cref="DetailsLine.Format"/>).</param>
/// <param name="SameClock">
/// False when another edition or part is chosen than the saved position's: there is no Resume then
/// (<see cref="PlayLabel.StartOverrideFor"/>).
/// </param>
public sealed record TitlePageLook(LayoutTokens Tokens, double RasterScale, CardOverlayPreferences? Overlays, string Playback, bool SameClock);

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
    // What the player, the selectors and the details line still need of the page's titles.
    private ItemDetail[] _records = [];
    // Since they were read a title may have played, which moves where it resumes, and the viewer may have chosen other tracks.
    private bool _areRecordsOld;

    /// <param name="kind">The type of the card that opens the page; null when nothing says it.</param>
    /// <param name="log">Is told what failed. An exception may name an address.</param>
    /// <param name="season">The season a series opens on; null for the one of its play target.</param>
    /// <param name="episode">The episode of that season; null for the one the season suggests.</param>
    public TitlePage(SiloClient client, string id, string? kind, Action<string, Exception> log, long? season = null, string? episode = null)
    {
        ArgumentNullException.ThrowIfNull(client);
        _feed = client.Detail;
        _settings = client.Settings;
        _open = new TitlePageEvent.Open(id, kind, season, episode);
        _log = log;
    }

    // The questions. While the page of an ended entry fades out, bale_ui may still ask them: they are answered as before the
    // title is here.

    /// <summary>Whose tracks the details line names; null before the page has its title.</summary>
    public TitlePageLine? Line() => !IsClosed && _page.Line() is { } line && Record(line.Title) is { } title
        ? new(title, line.Play, Record(line.Play), line.Transitioning) : null;

    /// <summary>What Play plays; null while nothing can.</summary>
    public TitlePagePlay? Play() => IsClosed ? null : _page.Play();

    /// <param name="row">The <c>kind</c> of the card's section in the drawing.</param>
    /// <param name="item">The card's id there. Null comes back when the page no longer has it.</param>
    public TitlePageCard? Card(string row, string item) => IsClosed ? null : _page.Card(row, item);

    /// <inheritdoc cref="BaleCoreTitlePage.Pictures"/>
    public Uri?[] Pictures(string[] keys) => IsClosed ? new Uri?[keys.Length] : _page.Pictures(keys);

    /// <summary>The rows this page adds to "…", without those for tracks and versions.</summary>
    public IReadOnlyList<TitlePageMoreRow> More() => IsClosed ? Array.Empty<TitlePageMoreRow>() : _page.More();

    /// <inheritdoc cref="BaleCoreTitlePage.Reader"/>
    public SynopsisReaderContent? Reader() => IsClosed ? null : _page.Reader();

    /// <inheritdoc cref="BaleCoreTitlePage.Trailer"/>
    public TrailerCard? Trailer() => IsClosed ? null : _page.Trailer();

    public TitlePageProgress Progress() => IsClosed ? new("loading", SeasonsRead: false, PlayLoading: false) : _page.Progress();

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
        if (changed)
        {
            _areRecordsOld = true;
            _settled = SettleAsync();
        }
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

    /// <summary>Draws the hero and the buttons again: another track is chosen, or Auto resolves to another.</summary>
    public void DrawTop() => InTurn(() => Draw(all: false));

    /// <summary>
    /// The title <paramref name="id"/>, to start the player with. The page's own record will do, except after a return for which
    /// the title is still being read again: that one is waited for.
    /// </summary>
    public async Task<ItemDetail> ReadToPlayAsync(string id)
    {
        if (!_areRecordsOld && Record(id) is { } record) return record;
        await _settled;
        return await _feed.GetAsync(id);
    }

    /// <summary>
    /// The server took the viewer's choice of a track, or a file is picked that the page didn't know yet, and
    /// <paramref name="read"/> is that title read after it. For the episode Play plays it takes the older record's place; the
    /// page's title takes the files and tracks alone, as its flags may have changed since.
    /// </summary>
    /// <param name="withPosition">The page's title also takes where it resumes.</param>
    public void TakeTracks(ItemDetail read, bool withPosition = false)
    {
        var title = Line()?.Title.ContentId;
        ItemDetail Newest(ItemDetail record)
        {
            if (record.ContentId != read.ContentId) return record;
            if (record.ContentId != title) return read;
            var newer = record.WithTracks(read);
            return withPosition ? newer with { PlaybackPositionSeconds = read.PlaybackPositionSeconds } : newer;
        }
        _records = _records.Select(Newest).ToArray();
        _areRecordsOld = false;
        DrawTop();
    }

    /// <summary>The page won't be shown again.</summary>
    public void Dispose()
    {
        _view = null;
        _closed.Cancel();
        _page.Dispose();
    }

    private bool IsClosed => _closed.IsCancellationRequested;

    private ItemDetail? Record(string? id) => Array.Find(_records, record => record.ContentId == id);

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
                next();
            }
            catch (Exception ex)
            {
                _log("Title page", ex);
            }
        }
        _isTakingTurns = false;
    }

    /// <param name="read">The records that came with the answer these steps follow.</param>
    private void Carry(TitlePageStep[] steps, ItemDetail[]? read = null, bool isState = false)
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
                    _ = WriteAsync(write);
                    break;
                case TitlePageStep.Keep { Titles: var ids }:
                    Keep(ids, read ?? [], isState);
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
        if (_view is not { } view || Line() is not { } line) return;
        var look = view.Look(line);
        // Only the cards have badges, which name a language.
        var languages = all ? _page.Languages() : [];
        var options = new TitlePageDrawOptions(look.Overlays?.Native, look.Tokens.Poster.Width, look.RasterScale,
            languages.ToDictionary(code => code, code => CardOverlayValues.LanguageName(code) ?? code), look.Playback, look.SameClock);
        using var drawing = all ? _page.Draw(options) : _page.DrawTop(options);
        if (all) view.DrawAll(drawing.Span);
        else view.DrawTop(drawing.Span);
    }

    /// <summary>
    /// The page uses the titles <paramref name="ids"/> now, and no others. After a Watched write the shown ones take only the
    /// watched state: tracks the viewer has chosen may be newer than what was read.
    /// </summary>
    private void Keep(string[] ids, ItemDetail[] read, bool isState)
    {
        ItemDetail Newest(string id)
        {
            var record = Record(id);
            var now = Array.Find(read, title => title.ContentId == id);
            if (now is null || !isState || record is null) return now ?? record!;
            var renewed = record.WithWatchedState(now);
            return _areRecordsOld ? renewed.WithTracks(now) : renewed;
        }
        _records = ids.Select(Newest).ToArray();
        if (isState) _areRecordsOld = false;
    }

    /// <summary>Reads a part of the page and tells how that went.</summary>
    private async Task ReadAsync(TitlePageStep.Read part)
    {
        var token = _closed.Token;
        var id = part.Id ?? string.Empty;
        try
        {
            await _settled.WaitAsync(token);
            switch (part.What)
            {
                case "title" or "episode":
                    var title = await _feed.GetAsync(id).WaitAsync(token);
                    // Its page stays with the record.
                    InTurn(() => Carry(_page.Step(new TitlePageEvent.Answer(part.Ask), title.Files!.Title), [title]));
                    break;
                case "seasons":
                    TakeAnswer(part, await _feed.SeasonsPageAsync(id, token));
                    break;
                case "episodes":
                    TakeAnswer(part, await _feed.EpisodesPageAsync(id, part.Season!.Value, token));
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
                    var (titles, state) = await _feed.StateAsync(id, part.Series, part.Playing, part.Seasons ?? [], token);
                    TakeAnswer(part, state, read: titles);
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
    private void TakeAnswer(TitlePageStep.Read part, BaleCorePage? page, JsonElement? facts = null, ItemDetail[]? read = null) => InTurn(() =>
    {
        using (page) Carry(_page.Step(new TitlePageEvent.Answer(part.Ask, facts), page), read, isState: read is not null);
    });

    private async Task WriteAsync(TitlePageStep.Write write)
    {
        try
        {
            await _feed.WriteFlagAsync(write.Id, write.Flag, write.On);
            Tell(new TitlePageEvent.Answer(write.Ask));
        }
        catch (Exception ex)
        {
            _log($"Title page: write {write.Flag}", ex);
            Tell(new TitlePageEvent.Failed(write.Ask, NotFound: false, Message: string.Empty));
        }
    }
}
