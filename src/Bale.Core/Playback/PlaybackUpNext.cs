using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// The episode Up Next offers (NextEpisodeResolver.kt): the next episode of the season by number, else the
/// first episode of the next numbered season. The last special continues into the first numbered season
/// (Apple c466777f); a regular episode never continues into Specials.
/// </summary>
public static class PlaybackUpNext
{
    public const int CountdownSeconds = 10;

    public static unsafe EpisodeCard? NextInSeason(IReadOnlyList<EpisodeCard> season, long episodeNumber)
    {
        var count = season.Count;
        if (count == 0) return null;
        if (count <= 256)
        {
            long* numbers = stackalloc long[count];
            for (var i = 0; i < count; i++) numbers[i] = season[i].EpisodeNumber;
            var idx = BaleCorePlaybackUpNext.bale_core_up_next_next_in_season(numbers, (nuint)count, episodeNumber);
            return idx >= 0 ? season[idx] : null;
        }
        var rented = new long[count];
        for (var i = 0; i < count; i++) rented[i] = season[i].EpisodeNumber;
        fixed (long* ptr = rented)
        {
            var idx = BaleCorePlaybackUpNext.bale_core_up_next_next_in_season(ptr, (nuint)count, episodeNumber);
            return idx >= 0 ? season[idx] : null;
        }
    }

    /// <summary>
    /// The episode after the one playing <paramref name="contentId"/>: a multi-episode row continues after its range
    /// end (after E15–E16 comes E17), including when <paramref name="contentId"/> is a folded episode of that row.
    /// </summary>
    public static EpisodeCard? NextAfter(IReadOnlyList<EpisodeCard> season, string? contentId, long episodeNumber) =>
        NextInSeason(season, DetailEpisodes.Playing(season, contentId)?.LastEpisodeNumber ?? episodeNumber);

    /// <summary>The season to continue into after the last episode of <paramref name="season"/>, or null.</summary>
    public static unsafe long? NextSeason(IReadOnlyList<SeasonChoice> seasons, long season)
    {
        var count = seasons.Count;
        if (count == 0) return null;
        if (count <= 256)
        {
            NativeSeasonChoiceInfo* items = stackalloc NativeSeasonChoiceInfo[count];
            for (var i = 0; i < count; i++)
            {
                var c = seasons[i];
                items[i] = new NativeSeasonChoiceInfo
                {
                    Number = c.Number,
                    EpisodeCount = c.EpisodeCount,
                    IsSpecials = (byte)(c.IsSpecials ? 1 : 0),
                };
            }
            return BaleCorePlaybackUpNext.bale_core_up_next_next_season(items, (nuint)count, season, out var next) != 0 ? next : null;
        }
        var rented = new NativeSeasonChoiceInfo[count];
        for (var i = 0; i < count; i++)
        {
            var c = seasons[i];
            rented[i] = new NativeSeasonChoiceInfo
            {
                Number = c.Number,
                EpisodeCount = c.EpisodeCount,
                IsSpecials = (byte)(c.IsSpecials ? 1 : 0),
            };
        }
        fixed (NativeSeasonChoiceInfo* ptr = rented)
            return BaleCorePlaybackUpNext.bale_core_up_next_next_season(ptr, (nuint)count, season, out var next) != 0 ? next : null;
    }

    /// <summary>PM-Series-5: resolve a numbered successor if playback finished before Up Next was ready.</summary>
    public static async Task<EpisodeCard?> NextForReturnAsync(long season, long episode,
        Func<Task<IReadOnlyList<SeasonChoice>>> seasons, Func<long, Task<IReadOnlyList<EpisodeCard>>> episodes,
        string? contentId = null)
    {
        if (season > 0 && NextAfter(await episodes(season).ConfigureAwait(false), contentId, episode) is { } sameSeason)
            return sameSeason;
        var choices = await seasons().ConfigureAwait(false);
        while (NextSeason(choices, season) is { } following)
        {
            if (First(await episodes(following).ConfigureAwait(false)) is { } first) return first;
            season = following;
        }
        return null;
    }

    /// <summary>
    /// PM-Series-5: the episode a series page selects on a return: what the player recorded, or the next numbered one when
    /// playback finished before the player knew it. With nothing after it the finished one stays.
    /// </summary>
    public static async Task<SeriesPlaybackReturn> LandingAsync(SeriesPlaybackReturn played, IReadOnlyList<SeasonChoice> seasons,
        Func<long, Task<IReadOnlyList<EpisodeCard>>> episodes)
    {
        if (played is not { UnresolvedFinishedEpisodeNumber: { } episode, SeasonNumber: { } season }) return played;
        var next = await NextForReturnAsync(season, episode, () => Task.FromResult(seasons), episodes, played.EpisodeId).ConfigureAwait(false);
        return next is null ? played : new(played.SeriesId, next.ContentId, next.SeasonNumber);
    }

    /// <summary>The first episode of a season's list.</summary>
    public static unsafe EpisodeCard? First(IReadOnlyList<EpisodeCard> season)
    {
        var count = season.Count;
        if (count == 0) return null;
        if (count <= 256)
        {
            long* numbers = stackalloc long[count];
            for (var i = 0; i < count; i++) numbers[i] = season[i].EpisodeNumber;
            var idx = BaleCorePlaybackUpNext.bale_core_up_next_first_in_season(numbers, (nuint)count);
            return idx >= 0 ? season[idx] : null;
        }
        var rented = new long[count];
        for (var i = 0; i < count; i++) rented[i] = season[i].EpisodeNumber;
        fixed (long* ptr = rented)
        {
            var idx = BaleCorePlaybackUpNext.bale_core_up_next_first_in_season(ptr, (nuint)count);
            return idx >= 0 ? season[idx] : null;
        }
    }
}

/// <summary>
/// When the Up Next card opens before an episode ends (Android e580e1811, shared NextUpPrompt.kt):
/// <c>playback.next_up_prompt_seconds</c> before the end of the file, as on iOS/tvOS. Credits markers
/// do not move this point.
/// </summary>
public static class NextUpPrompt
{
    /// <summary>The manifest's default, which the TV apps also assume before a read (TvSettingsViewModel.kt).</summary>
    public const int DefaultSeconds = 30;

    /// <summary>The contract's range is 0–120 s; Apple clamps a stored value to it (PlayerSettings.swift).</summary>
    public const int MaxSeconds = 120;

    public static int Clamp(long seconds) => BaleCorePlaybackUpNext.bale_core_up_next_prompt_clamp(seconds);

    /// <summary>
    /// True when playback moves from <paramref name="previous"/> to <paramref name="position"/> across the
    /// point <paramref name="promptSeconds"/> before <paramref name="duration"/>. Only the crossing counts, so
    /// resuming or seeking past that point doesn't open the card. 0 ("At end") or an unknown duration never
    /// opens it early; the card then waits for the stream to end.
    /// </summary>
    public static bool CrossesPromptPoint(double previous, double position, double? duration, int promptSeconds) =>
        BaleCorePlaybackUpNext.bale_core_up_next_crosses_prompt_point(
            previous, position, (byte)(duration.HasValue ? 1 : 0), duration ?? 0, promptSeconds) != 0;
}

/// <summary>
/// TvPlayerViewModel.kt's Up Next surface. Raised when playback crosses the prompt point
/// (<see cref="NextUpPrompt"/>; never by a resume or seek that lands past it) with a countdown that mirrors
/// the remaining playback, so the advance waits for the stream to end; or raised at the end with a 10 s
/// wall-clock countdown. With auto-play off it shows without a countdown and never advances by itself.
/// </summary>
public enum UpNextEnd
{
    /// <summary>Play the next episode now.</summary>
    Advance,
    /// <summary>Show the card (its countdown, if any, runs from here).</summary>
    Show,
    /// <summary>Leave the player, as without Up Next.</summary>
    Leave,
}

public sealed class PlaybackUpNextState
{
    private NativeUpNextState _state;

    public PlaybackUpNextState(bool autoPlay = true)
    {
        BaleCorePlaybackUpNext.bale_core_up_next_state_init(ref _state, (byte)(autoPlay ? 1 : 0));
    }

    /// <summary>playback.auto_play_next: off shows the card without a countdown.</summary>
    public bool AutoPlay => _state.AutoPlay != 0;

    /// <summary>
    /// The setting changed (or its first read arrived). Off stops a running countdown; on starts one on a
    /// card already showing (the 10 s end countdown from now, or the before-end countdown to the end).
    /// </summary>
    public void SetAutoPlay(bool value, long nowMs, double position, double? duration) =>
        BaleCorePlaybackUpNext.bale_core_up_next_state_set_auto_play(
            ref _state, (byte)(value ? 1 : 0), nowMs, position, (byte)(duration.HasValue ? 1 : 0), duration ?? 0);

    /// <summary>The control bar's Up Next button is offered while the card is not up.</summary>
    public bool CanShowNow => !Visible;

    /// <summary>
    /// The viewer asked for the card early (TvPlayerViewModel.kt onUserRequestedNextUp): it shows without a
    /// countdown, since they are choosing; the end of the episode still runs the usual end countdown.
    /// </summary>
    public bool ShowNow() => BaleCorePlaybackUpNext.bale_core_up_next_state_show_now(ref _state) != 0;

    public bool Visible => _state.Visible != 0;

    /// <summary>
    /// The episode reached its credits or its end (Android e727c9af5): the series page moves on to the next
    /// episode when the player closes. Recorded before the card's once-per-item guard, so an Up Next opened by hand
    /// (or kept watching) still counts a later credits crossing; a seek that lands in the credits counts too. The
    /// card opening at the prompt point does not count: the story can still be playing (Android e580e1811).
    /// </summary>
    public bool Finished => _state.Finished != 0;

    /// <summary>Raised at the end of the stream (wall clock) rather than at the prompt point.</summary>
    public bool VideoEnded => _state.VideoEnded != 0;

    /// <summary>Seconds left on the countdown; null when there is none.</summary>
    public int? Countdown => _state.HasCountdown != 0 ? _state.Countdown : null;

    /// <summary>
    /// A sampled position. True when this sample raised the card: playback crossed
    /// <paramref name="promptSeconds"/> before the end (<see cref="NextUpPrompt.CrossesPromptPoint"/>). The credits
    /// marker only records <see cref="Finished"/>; it no longer moves the card (Android e580e1811).
    /// </summary>
    public bool OnPosition(double previous, double current, double? duration, double? creditsStart, int promptSeconds, bool seeking) =>
        BaleCorePlaybackUpNext.bale_core_up_next_state_on_position(
            ref _state, previous, current,
            (byte)(duration.HasValue ? 1 : 0), duration ?? 0,
            (byte)(creditsStart.HasValue ? 1 : 0), creditsStart ?? 0,
            promptSeconds, (byte)(seeking ? 1 : 0)) != 0;

    public void NoteCredits(double position, double? creditsStart) =>
        BaleCorePlaybackUpNext.bale_core_up_next_state_note_credits(
            ref _state, position, (byte)(creditsStart.HasValue ? 1 : 0), creditsStart ?? 0);

    public void NoteEnded() => BaleCorePlaybackUpNext.bale_core_up_next_state_note_ended(ref _state);

    /// <summary>
    /// The stream ended: a before-end card's countdown advances; a card the viewer hid leaves; otherwise the
    /// card shows with a 10 s countdown (none with auto-play off) and waits for the viewer.
    /// </summary>
    public UpNextEnd OnEnded(long nowMs) =>
        (UpNextEnd)BaleCorePlaybackUpNext.bale_core_up_next_state_on_ended(ref _state, nowMs);

    /// <summary>Advance the countdown. True when the player should advance now.</summary>
    public bool Tick(long nowMs, double position, double? duration) =>
        BaleCorePlaybackUpNext.bale_core_up_next_state_tick(
            ref _state, nowMs, position, (byte)(duration.HasValue ? 1 : 0), duration ?? 0) != 0;

    /// <summary>The viewer hid the card: no countdown, no automatic advance this episode.</summary>
    public void Dismiss() => BaleCorePlaybackUpNext.bale_core_up_next_state_dismiss(ref _state);
}

/// <summary>
/// SeriesPlaybackReturn (tvOS) / Android e727c9af5: the episode the series page selects when the player closes. The
/// episode on screen, or the Up Next episode once the one on screen is finished.
/// </summary>
public sealed record SeriesPlaybackReturn(string SeriesId, string EpisodeId, long? SeasonNumber)
{
    // Where the server counts a title as watched, by default (silo-server userstore/threshold.go WatchedFraction).
    private const double WatchedFraction = 0.9;

    /// <summary>The finished episode's number if the player still lacked a numbered next episode on Back.</summary>
    public long? UnresolvedFinishedEpisodeNumber { get; init; }

    /// <summary>
    /// A stop here finishes the episode although its credits weren't reached (tvOS reachesWatched): the server counts it as
    /// watched, so it isn't one to come back to.
    /// </summary>
    public static bool ReachesWatched(double position, double? duration) => duration is > 0 and { } end && position / end > WatchedFraction;

    public static SeriesPlaybackReturn? For(string? seriesId, string? episodeId, long? seasonNumber, bool finished, EpisodeCard? next,
        long? episodeNumber = null)
    {
        if (string.IsNullOrWhiteSpace(seriesId) || string.IsNullOrWhiteSpace(episodeId)) return null;
        return finished && next is { SeasonNumber: > 0 }
            ? new(seriesId, next.ContentId, next.SeasonNumber)
            : new(seriesId, episodeId, seasonNumber) { UnresolvedFinishedEpisodeNumber = finished ? episodeNumber : null };
    }
}
