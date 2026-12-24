// How the C# page put a title's drawing together, before the Rust port (docs/rust-port.md, "Page data"), for differential tests
// only: Show, ShowTop, Top and what they used of RustDetailPage.xaml.cs, the parts of LoadSeasonsAsync, SelectSeasonAsync and
// FillWindowAsync that chose a season and an episode, ShowMoreMenu's own rows with DetailRouting and DetailActions, the seasons
// around the shown one (EpisodeSeasonWindow) and SynopsisReaderContent.FromDetail. The page's fields are properties here. Left
// out: where focus goes, which the page in Rust says in its own way.
using System.Globalization;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Layout;
using Bale.Core.Settings;

namespace Bale.Core.Tests.Reference;

internal sealed class TitleDrawingReference(ItemDetail detail, SeriesArtReference art)
{
    private static readonly LayoutTokens Tokens = LayoutTokens.Xbox;

    private readonly Dictionary<int, IReadOnlyList<EpisodeReference>> _episodes = new();
    private int _shown = -1;
    private int? _placeSlot;
    // The shown season's episodes are still to come: SelectSeasonAsync goes on then.
    private bool _selecting;
    private bool _firstEpisode;
    private bool _anew;
    private string? _playDetailFor;
    private ItemDetail? _playDetail;
    private string? _openedBy;

    public ItemDetail Detail { get; } = detail;

    public IReadOnlyList<SeasonReference> Seasons { get; private set; } = [];

    /// <summary>The remembered episode: the one a page was opened with, before its season is here.</summary>
    public string? EpisodeId { get; set; }

    /// <summary>The season a page was opened with.</summary>
    public long? EpisodeSeason { get; set; }

    public bool SeriesOverview { get; set; } = true;

    public ItemCollectionsRow? Collections { get; set; }

    public IReadOnlyList<MediaCard> Similar { get; set; } = [];

    public bool TitleArt { get; set; } = true;

    public EpisodeImagePreference EpisodeImages { get; set; } = EpisodeImagePreference.Unknown;

    public string Alert { get; set; } = string.Empty;

    public DetailLabels.PlaybackSummaryValues Playback { get; set; } = DetailLabels.PlaybackSummaryValues.Empty;

    public PlaybackSelection Selection { get; set; } = PlaybackSelection.Auto;

    /// <summary>The shown season's position; -1 without seasons.</summary>
    public int Shown => _shown;

    /// <summary>LoadSeasonsAsync: the season the page opens with.</summary>
    /// <param name="anew">"Show Series Info", which goes back to that in Rust: the remembered episode doesn't matter then.</param>
    public void Open(IReadOnlyList<SeasonReference> seasons, bool anew = false)
    {
        Seasons = seasons;
        if (seasons.Count == 0) return;
        var choices = seasons.Select((season, index) => (season: season.Choice, index)).ToList();
        var play = choices.FirstOrDefault(entry => !entry.season.IsSpecials && entry.season.Number == Detail.PlaySeasonNumber, (null!, -1)).index;
        if (play < 0) play = choices.FirstOrDefault(entry => !entry.season.IsSpecials, (null!, 0)).index;
        if (EpisodeSeason is { } number && choices.FindIndex(entry => entry.season.Number == number) is var back and >= 0) play = back;
        Select(play, firstEpisode: false, anew);
    }

    /// <summary>SelectSeasonAsync; the rest of it follows once the season's episodes are here.</summary>
    public void Select(int index, bool firstEpisode, bool anew = false)
    {
        (_shown, _selecting, _firstEpisode, _anew) = (index, true, firstEpisode, anew);
        if (_episodes.ContainsKey(index)) Selected();
    }

    /// <summary>ReadSeasonAsync.</summary>
    public void EpisodesCame(long season, IReadOnlyList<EpisodeReference> episodes)
    {
        var index = Seasons.ToList().FindIndex(entry => entry.Choice.Number == season);
        _episodes[index] = episodes;
        if (_selecting && index == _shown) Selected();
    }

    private void Selected()
    {
        _selecting = false;
        var episodes = _episodes[_shown];
        if (_firstEpisode) SeriesOverview = false;
        // New in Rust: a season without episodes shows no cards, so its rail rests on none.
        if (episodes.Count > 0) _placeSlot = _firstEpisode ? 0 : (Tokens.Wide.Count - 1) / 2;
        var remembered = _firstEpisode || _anew ? null : episodes.FirstOrDefault(episode => episode.Card.Plays(EpisodeId));
        EpisodeId = (remembered ?? (_firstEpisode ? null : NextUp(episodes)) ?? episodes.FirstOrDefault())?.Card.ContentId ?? EpisodeId;
        FollowPlayEpisode();
    }

    /// <summary>The season's suggested target, as TvItemDetailViewModel.resolveNextUpEpisode chooses it.</summary>
    private static EpisodeReference? NextUp(IReadOnlyList<EpisodeReference> episodes) =>
        episodes.FirstOrDefault(episode => episode.IsInProgress)
        ?? episodes.FirstOrDefault(episode => !episode.Card.Played)
        ?? episodes.FirstOrDefault();

    /// <summary>OnFocus, on an episode.</summary>
    public void Focus(string episode, int season)
    {
        EpisodeId = episode;
        SeriesOverview = false;
        _shown = season;
        FollowPlayEpisode();
    }

    /// <summary>FillWindowAsync's first step. The season of Play's episode stays: that is new in Rust.</summary>
    public void DropDistantSeasons()
    {
        if (!_episodes.ContainsKey(_shown)) return;
        var window = SeasonWindow();
        foreach (var index in _episodes.Keys.Where(index => !window.Wants(index) && !_episodes[index].Any(episode => episode.Card.Plays(EpisodeId))).ToArray())
            _episodes.Remove(index);
    }

    /// <summary>LoadPlayDetailAsync.</summary>
    public void PlayDetailCame(string episodeId, ItemDetail loaded)
    {
        if (_playDetailFor == episodeId) _playDetail = loaded;
    }

    /// <summary>LoadAsync, when an episode gives way to its series.</summary>
    public void PlayDetailIsHere(ItemDetail episode) =>
        (_openedBy, _playDetailFor, _playDetail) = (episode.ContentId, episode.ContentId, episode);

    /// <summary>Top's first step.</summary>
    private void FollowPlayEpisode()
    {
        if (!Detail.PlaysEpisodes || PlayEpisode?.ContentId == _playDetailFor) return;
        (_playDetailFor, _playDetail) = (PlayEpisode?.ContentId, null);
    }

    public EpisodeCard? PlayEpisode =>
        EpisodeId is null ? null : _episodes.Values.SelectMany(list => list).FirstOrDefault(episode => episode.Card.Plays(EpisodeId))?.Card;

    public EpisodeCard? HeroEpisode => Detail.IsSeries && !SeriesOverview ? PlayEpisode : null;

    /// <summary>
    /// The episode that opened the page is in none of the seasons that are here. The page in Rust shows and plays it all the
    /// same; today's has nothing to play.
    /// </summary>
    public bool HasOnlyItsEpisode => _openedBy is not null && EpisodeId == _openedBy && PlayEpisode is null;

    public ItemDetail? PlaybackDetail => Detail.PlaysEpisodes
        ? _playDetail is { } episode && episode.ContentId == EpisodeId ? episode : null : Detail;

    /// <summary>PlayTarget, and the range OpenPlayerAsync adds to it.</summary>
    public (string Id, long? EpisodeNumberEnd)? PlayTarget => !Playability.CanPlay(Detail.Type) ? null
        : !Detail.PlaysEpisodes ? (Detail.PlayTargetId, null)
        : PlayEpisode is { } episode ? (episode.ContentId, episode.EpisodeNumberEnd) : null;

    /// <summary>The loaded run of seasons, their episodes back to back with each one's season position.</summary>
    public List<(int Season, EpisodeReference Episode)> EpisodeRun()
    {
        var run = new List<(int, EpisodeReference)>();
        if (_shown < 0 || !_episodes.ContainsKey(_shown)) return run;
        var window = SeasonWindow();
        for (var index = window.LoadedFirst; index < window.LoadedEnd; index++)
            if (_episodes.TryGetValue(index, out var list)) run.AddRange(list.Select(episode => (index, episode)));
        return run;
    }

    /// <summary>The shown season has episodes on screen.</summary>
    public bool ShowsEpisodes => _episodes.TryGetValue(_shown, out var episodes) && episodes.Count > 0;

    /// <summary>
    /// PM-Series-3/4/6: the seasons that are wanted around the shown one, and the run of them that is here without a gap.
    /// Season positions are in feed order, with Specials first.
    /// </summary>
    private readonly record struct Window(int First, int End, int LoadedFirst, int LoadedEnd)
    {
        public bool Wants(int season) => season >= First && season < End;
        public int? FetchLeft => LoadedFirst > First ? LoadedFirst - 1 : null;
        public int? FetchRight => LoadedEnd < End ? LoadedEnd : null;
    }

    private Window SeasonWindow()
    {
        const int limit = 5;
        var shown = Math.Max(0, _shown);
        var first = Math.Max(0, Math.Min(shown - (limit / 2), Seasons.Count - limit));
        var end = Math.Min(Seasons.Count, first + limit);
        if (!_episodes.ContainsKey(shown)) return new(first, end, shown, shown);
        var (loadedFirst, loadedEnd) = (shown, shown + 1);
        while (loadedFirst > first && _episodes.ContainsKey(loadedFirst - 1)) loadedFirst--;
        while (loadedEnd < end && _episodes.ContainsKey(loadedEnd)) loadedEnd++;
        return new(first, end, loadedFirst, loadedEnd);
    }

    private int Skeletons(int? season) =>
        season is { } index && index < Seasons.Count ? (int)Math.Clamp(Seasons[index].Choice.EpisodeCount, 1, Tokens.Wide.Count - 1) : 0;

    /// <param name="badges">CardBadges, for a card that is no collection.</param>
    public string Show(CardOverlayMetrics? metrics, CardOverlayPreset preset, Func<MediaCard, IReadOnlyList<RustGridBadge>> badges,
        Func<string, string> pictureKey)
    {
        var (hero, actions) = Top();
        var sections = new List<DetailSection>();
        if (Seasons.Count > 0)
        {
            var run = EpisodeRun();
            var at = run.FindIndex(entry => entry.Episode.Card.Plays(EpisodeId));
            sections.Add(RustDetailItemsReference.Episodes(Seasons.Select(season => season.Tab).ToList(), run, Math.Max(0, _shown),
                at >= 0 ? at : null, art, TitleArt, EpisodeImages) with
                {
                    RememberSlot = at >= 0 ? _placeSlot : null,
                    Skeletons = run.Count == 0 ? (0, 0) : (Skeletons(SeasonWindow().FetchLeft), Skeletons(SeasonWindow().FetchRight)),
                });
            if (at >= 0) _placeSlot = null;
        }
        if (Detail.Type is not ("audiobook" or "audiobooks") && Type is not "episode")
            sections.AddRange(RustDetailItemsReference.Supporting(Detail, Collections, Similar, card => card.IsCollection ? [] : badges(card)));
        return RustDetailItemsReference.Json(hero, actions, sections, metrics, preset, pictureKey);
    }

    public string ShowTop(Func<string, string> pictureKey)
    {
        var (hero, actions) = Top();
        return RustDetailItemsReference.Json(hero, actions, [], null, CardOverlayPreset.Classic, pictureKey);
    }

    private (RustLandingHero Hero, IReadOnlyList<DetailAction> Actions) Top()
    {
        var episode = HeroEpisode;
        var editorial = episode is null ? Detail
            : Detail with { Ratings = _playDetail?.ContentId == episode.ContentId ? _playDetail.Ratings : [] };
        var details = DetailLabels.DetailsLine.Format(Detail.CreditLine, Playback.EditorialAudio, Playback.EditorialSubtitles, Playback.EditorialQuality);
        return (RustDetailItemsReference.Hero(editorial, details, episode, Detail.CreditLine, Alert),
            RustDetailItemsReference.Actions(Detail, HeroTrailer is not null, PlayEpisode, PlaybackDetail, Selection));
    }

    /// <summary>What the synopsis reader shows: the text of the title, or of the episode in the hero.</summary>
    public SynopsisReaderContent Reader()
    {
        var episode = HeroEpisode;
        var title = episode?.Title ?? (Detail.Type == "episode" ? NonBlank(Detail.Subtitle) ?? Detail.Title : Detail.Title);
        var metadata = episode is null ? HeroMetadata.FromDetail(Detail)
            : new HeroMetadata(NonBlank(Detail.ContentRating)?.ToUpperInvariant(), EpisodeFacts(episode), Detail.Ratings,
                HeroMetadata.SourceTokens("episode", Detail.Genres));
        return new(title, NonBlank(LayoutV2Editorial.MetadataText(metadata)), episode is null ? NonBlank(Detail.Tagline) : null,
            NonBlank(episode is null ? Detail.Overview : episode.Overview));
    }

    /// <summary>The hero's facts for an episode (TvDetailMetadata.seriesEpisodeFactsLine).</summary>
    private static List<string> EpisodeFacts(EpisodeCard episode) =>
        new[] { episode.AirDate?.ToString("MMM d, yyyy", CultureInfo.GetCultureInfo("en-US")), BrowseFeedReference.Runtime(episode.RuntimeMinutes) }
            .OfType<string>().ToList();

    private static string? NonBlank(string? text) => string.IsNullOrWhiteSpace(text) ? null : text.Trim();

    private string? Type => Detail.Type?.Trim().ToLowerInvariant();

    public TrailerCard? HeroTrailer => Detail.Trailers.FirstOrDefault(card => TrailerLaunch.For(card) is TrailerLink)
        ?? Detail.Trailers.FirstOrDefault(card => TrailerLaunch.For(card) is ExtraPlayback);

    /// <summary>ShowMoreMenu, without the rows for tracks and versions.</summary>
    public IEnumerable<string> More()
    {
        var season = _shown >= 0 && _shown < Seasons.Count ? Seasons[_shown].Choice : null;
        var episodeShown = Detail.IsSeries && !SeriesOverview;
        if (episodeShown) yield return "Show Series Info";
        yield return Detail.Flags.IsFavorite ? "Remove from Favorites" : "Add to Favorites";
        yield return $"Mark {WatchedKind(Detail.Type)} {(Detail.Flags.Played ? "Unwatched" : "Watched")}";
        if (episodeShown && season is { EpisodeCount: > 0, ContentId.Length: > 0 })
            yield return $"Mark {season.Title} {(season.Played ? "Unwatched" : "Watched")}";
        if (Type is not ("episode" or "season") || string.IsNullOrWhiteSpace(Detail.SeriesId)) yield break;
        if (Type is "episode" && Detail.SeasonNumber is > 0) yield return $"Go to Season {Detail.SeasonNumber}";
        yield return "Go to Series";
    }

    /// <summary>The More menu's type-specific watched verbs (TvItemDetailScreen.watchedMarkLabel / watchedUnmarkLabel).</summary>
    private static string WatchedKind(string type) => type switch
    {
        "series" => "Series",
        "season" => "Season",
        "episode" => "Episode",
        "movie" => "Movie",
        _ => "as",
    };
}
