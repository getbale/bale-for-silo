using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Tests.Reference;

internal static class PlaybackUpNextReference
{
    public const int CountdownSeconds = 10;

    public static EpisodeCard? NextInSeason(IReadOnlyList<EpisodeCard> season, long episodeNumber) =>
        season.Where(episode => episode.EpisodeNumber > episodeNumber).OrderBy(episode => episode.EpisodeNumber).FirstOrDefault();

    public static long? NextSeason(IReadOnlyList<SeasonChoice> seasons, long season)
    {
        var numbered = seasons.Where(choice => !choice.IsSpecials && choice.Number > 0 && choice.EpisodeCount > 0)
            .Select(choice => choice.Number).Order().ToList();
        var specials = season == 0 || seasons.Any(choice => choice.Number == season && choice.IsSpecials);
        if (specials) return numbered.Count > 0 ? numbered[0] : null;
        foreach (var number in numbered)
            if (number > season) return number;
        return null;
    }

    public static EpisodeCard? First(IReadOnlyList<EpisodeCard> season) =>
        season.OrderBy(episode => episode.EpisodeNumber).FirstOrDefault();

    public static int Clamp(long seconds) => (int)Math.Clamp(seconds, 0, NextUpPrompt.MaxSeconds);

    public static bool CrossesPromptPoint(double previous, double position, double? duration, int promptSeconds)
    {
        if (promptSeconds <= 0 || duration is not (> 0 and var end) || !double.IsFinite(end)) return false;
        var promptStart = end - promptSeconds;
        return previous < promptStart && position >= promptStart;
    }
}

internal sealed class PlaybackUpNextStateReference(bool autoPlay = true)
{
    private bool _handled;
    private bool _dismissed;
    private long _endedAt;
    private bool _requested;

    public bool AutoPlay { get; private set; } = autoPlay;

    public void SetAutoPlay(bool value, long nowMs, double position, double? duration)
    {
        if (AutoPlay == value) return;
        AutoPlay = value;
        if (!value)
        {
            Countdown = null;
            return;
        }
        if (!Visible || _dismissed) return;
        if (VideoEnded)
        {
            _endedAt = nowMs;
            Countdown = PlaybackUpNextReference.CountdownSeconds;
        }
        else if (!_requested && duration is { } end) Countdown = (int)Math.Ceiling(Math.Max(0, end - position));
    }

    public bool CanShowNow => !Visible;

    public bool ShowNow()
    {
        if (Visible) return false;
        _handled = true;
        _dismissed = false;
        _requested = true;
        Visible = true;
        VideoEnded = false;
        Countdown = null;
        return true;
    }

    public bool Visible { get; private set; }
    public bool Finished { get; private set; }
    public bool VideoEnded { get; private set; }
    public int? Countdown { get; private set; }

    public bool OnPosition(double previous, double current, double? duration, double? creditsStart, int promptSeconds, bool seeking)
    {
        if (!seeking) NoteCredits(current, creditsStart);
        if (_handled || seeking || !PlaybackUpNextReference.CrossesPromptPoint(previous, current, duration, promptSeconds)) return false;
        _handled = true;
        Visible = true;
        Countdown = AutoPlay && duration is { } end ? (int)Math.Ceiling(Math.Max(0, end - current)) : null;
        return true;
    }

    public void NoteCredits(double position, double? creditsStart)
    {
        if (creditsStart is { } credits && double.IsFinite(credits) && credits > 0 && position >= credits) Finished = true;
    }

    public void NoteEnded() => Finished = true;

    public UpNextEnd OnEnded(long nowMs)
    {
        NoteEnded();
        if (_dismissed) return UpNextEnd.Leave;
        if (Visible && !VideoEnded && Countdown is not null) return UpNextEnd.Advance;
        _handled = true;
        Visible = true;
        VideoEnded = true;
        _endedAt = nowMs;
        Countdown = AutoPlay ? PlaybackUpNextReference.CountdownSeconds : null;
        return UpNextEnd.Show;
    }

    public bool Tick(long nowMs, double position, double? duration)
    {
        if (!Visible || Countdown is null) return false;
        if (VideoEnded)
        {
            Countdown = Math.Max(0, PlaybackUpNextReference.CountdownSeconds - (int)((nowMs - _endedAt) / 1000));
            return Countdown == 0;
        }
        if (duration is { } end) Countdown = (int)Math.Ceiling(Math.Max(0, end - position));
        return false;
    }

    public void Dismiss()
    {
        _dismissed = true;
        Visible = false;
        Countdown = null;
    }
}
