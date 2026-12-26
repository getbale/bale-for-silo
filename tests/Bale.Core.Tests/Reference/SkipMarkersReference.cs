using Bale.Core.Playback;
using Bale.Core.Settings;

// The C# originals, before the Rust port (docs/rust-port.md), for differential tests only.
namespace Bale.Core.Tests.Reference;

internal sealed class ReferenceMarkerTimeline
{
    private readonly MarkerRange[][] _byKind;

    private ReferenceMarkerTimeline(IReadOnlyList<(MarkerKind Kind, MarkerRange Range)> regions) =>
        _byKind = Enum.GetValues<MarkerKind>().Select(kind => regions.Where(region => region.Kind == kind).Select(region => region.Range).ToArray())
            .ToArray();

    public static ReferenceMarkerTimeline Empty { get; } = new([]);

    public bool IsEmpty => _byKind.All(ranges => ranges.Length == 0);

    public static ReferenceMarkerTimeline Resolve(IEnumerable<(MarkerKind Kind, double Start, double End)>? segments,
        MarkerRange? intro = null, MarkerRange? credits = null, MarkerRange? recap = null, MarkerRange? preview = null)
    {
        var regions = segments?.Select(segment => (segment.Kind, new MarkerRange(segment.Start, segment.End))).ToList()
            ?? new List<(MarkerKind, MarkerRange)>();
        if (segments is null)
        {
            if (intro is { } i) regions.Add((MarkerKind.Intro, i));
            if (credits is { } c) regions.Add((MarkerKind.Credits, c));
            if (recap is { } r) regions.Add((MarkerKind.Recap, r));
            if (preview is { } p) regions.Add((MarkerKind.Preview, p));
        }
        return new(regions
            .Where(region => double.IsFinite(region.Item2.Start) && double.IsFinite(region.Item2.End)
                && region.Item2.Start >= 0 && region.Item2.End > region.Item2.Start)
            .OrderBy(region => region.Item2.Start).ThenBy(region => region.Item2.End)
            .ToList());
    }

    public IReadOnlyList<MarkerRange> Ranges(MarkerKind kind) => _byKind[(int)kind];
    public int Count(MarkerKind kind) => _byKind[(int)kind].Length;

    public MarkerRange? Active(MarkerKind kind, double position)
    {
        if (!double.IsFinite(position)) return null;
        MarkerRange? active = null;
        foreach (var range in _byKind[(int)kind])
            if (range.Contains(position)) active = range;
        return active;
    }

    public MarkerRange? OccurrenceAt(MarkerKind kind, double position)
    {
        if (!double.IsFinite(position)) return null;
        var occurrences = Ranges(kind);
        MarkerRange? latest = null;
        MarkerRange? active = null;
        foreach (var range in occurrences)
        {
            if (range.Start > position) break;
            if (latest is not { } last || range.End > last.End) latest = range;
            if (position < range.End) active = range;
        }
        if (active is { } playing) return occurrences.First(range => range.End == playing.End);
        return latest ?? (occurrences.Count > 0 ? occurrences[0] : null);
    }

    public double? FinalCreditsStart()
    {
        var credits = Ranges(MarkerKind.Credits);
        if (credits.Count == 0) return null;
        var start = credits[^1].Start;
        for (var i = credits.Count - 1; i >= 0; i--)
            if (credits[i].End >= start - 1) start = Math.Min(start, credits[i].Start);
        return start;
    }
}

/// <summary>One occurrence in one file; the kind belongs to it, so a recap and credits with the same bounds are decided separately.</summary>
internal readonly record struct ReferenceOccurrence(string Prefix, MarkerKind Kind, MarkerRange Range);

internal sealed class ReferenceIntroSkipPrompt(long promptMs = IntroSkipPrompt.PromptMs, long pauseGraceMs = IntroSkipPrompt.PauseGraceMs)
{
    private readonly HashSet<ReferenceOccurrence> _resolved = [];
    private ReferenceOccurrence? _expired;
    private ReferenceOccurrence? _active;
    private IntroPromptKind _activeKind;
    private IntroSkipMode? _lastMode;
    private long _remainingMs;
    private long? _runningSince;
    private long? _stallSince;
    private int _run;

    public IntroPromptPill? Pill { get; private set; }

    /// <summary>Where the pill's action goes; null when no pill shows.</summary>
    public double? Target => Pill is null ? null
        : _active is { } active ? _activeKind == IntroPromptKind.Undo ? active.Range.Start : active.Range.End
        : _expired?.Range.End;

    public double? Update(double position, MarkerRange? range, string? keyPrefix, IntroSkipMode mode, PromptActivity activity, long nowMs,
        bool controlsUp = false, MarkerKind kind = MarkerKind.Intro, bool skipsByItself = false)
    {
        var (active, until) = Settle(activity, nowMs);
        if (mode != _lastMode)
        {
            _lastMode = mode;
            Clear();
        }

        if (keyPrefix is null || range is not { } inside)
        {
            Clear();
            return null;
        }
        var here = new ReferenceOccurrence(keyPrefix, kind, inside);

        // The undo stays with the intro it skipped, wherever the playhead is.
        if (_activeKind == IntroPromptKind.Undo && _active == here)
        {
            Gate(active, until, controlsUp, nowMs);
            return null;
        }

        if (!double.IsFinite(position) || !inside.Contains(position)
            || _active is { } offered && offered != here || _expired is { } timedOut && timedOut != here)
            Clear();
        if (!double.IsFinite(position) || !inside.Contains(position)) return null;

        if (mode == IntroSkipMode.Never || _resolved.Contains(here))
        {
            ClearPrompt();
            return null;
        }

        if (skipsByItself)
        {
            if (activity != PromptActivity.Playing) return null;
            _resolved.Add(here);
            Clear();
            return inside.End;
        }

        if (_expired is not null)
        {
            ReturnWithControls(controlsUp);
            return null;
        }

        if (_active is not null)
        {
            Gate(active, until, controlsUp, nowMs);
            return null;
        }
        if (activity != PromptActivity.Playing) return null;
        _active = here;
        _activeKind = mode == IntroSkipMode.Always ? IntroPromptKind.Undo : IntroPromptKind.Skip;
        _remainingMs = promptMs;
        _runningSince = nowMs;
        _run++;
        Publish();
        return _activeKind == IntroPromptKind.Undo ? inside.End : null;
    }

    public double? Select()
    {
        if (Target is not { } target) return null;
        _resolved.Add((_active ?? _expired)!.Value);
        Clear();
        return target;
    }

    public bool Dismiss()
    {
        if (_active is not { } offered) return false;
        _resolved.Add(offered);
        Clear();
        return true;
    }

    public void Reset()
    {
        _resolved.Clear();
        _lastMode = null;
        _stallSince = null;
        Clear();
    }

    private (bool Active, long Until) Settle(PromptActivity activity, long nowMs)
    {
        switch (activity)
        {
            case PromptActivity.Playing:
                _stallSince = null;
                return (true, nowMs);
            case PromptActivity.Paused:
                _stallSince = null;
                return (false, nowMs);
            default:
                _stallSince ??= nowMs;
                var frozenAt = _stallSince.Value + pauseGraceMs;
                return nowMs < frozenAt ? (true, nowMs) : (false, frozenAt);
        }
    }

    private void Gate(bool active, long until, bool controlsUp, long nowMs)
    {
        if (_runningSince is { } since)
        {
            _remainingMs -= Math.Max(0, until - since);
            _runningSince = active ? nowMs : null;
        }
        else if (active) _runningSince = nowMs;
        if (_remainingMs > 0)
        {
            Publish();
            return;
        }
        var timedOut = _active!.Value;
        ClearPrompt();
        if (_activeKind == IntroPromptKind.Undo)
        {
            _resolved.Add(timedOut);
            return;
        }
        _expired = timedOut;
        ReturnWithControls(controlsUp);
    }

    private void ReturnWithControls(bool controlsUp) =>
        Pill = controlsUp ? new IntroPromptPill(IntroPromptKind.Returned, _run, 0, false, promptMs) : null;

    private void Publish() =>
        Pill = new IntroPromptPill(_activeKind, _run, Math.Max(0, _remainingMs), _runningSince is not null, promptMs);

    private void Clear()
    {
        _expired = null;
        ClearPrompt();
    }

    private void ClearPrompt()
    {
        _active = null;
        _runningSince = null;
        _remainingMs = 0;
        Pill = null;
    }
}

internal sealed class ReferencePlaybackSkipMarkers(long promptMs = IntroSkipPrompt.PromptMs, long pauseGraceMs = IntroSkipPrompt.PauseGraceMs)
{
    public static bool EndsPlayback(double target, double? duration) =>
        duration is > 0 and var end && double.IsFinite(end) && !double.IsNaN(target) && target >= end - PlaybackSkipMarkers.EndSlackSeconds;

    private readonly ReferenceIntroSkipPrompt _intro = new(promptMs, pauseGraceMs);
    private readonly ReferenceIntroSkipPrompt _segment = new(promptMs, pauseGraceMs);

    public SkipPill? Pill { get; private set; }

    public SkipMarkerSeek? Update(ReferenceMarkerTimeline? markers, SkipMarkerFacts facts)
    {
        var timeline = markers ?? ReferenceMarkerTimeline.Empty;
        var (position, file, now) = (facts.Position, facts.FileKey, facts.NowMs);
        var activity = facts.Presented ? facts.Activity : PromptActivity.Stalled;
        var introSkip = _intro.Update(position, timeline.OccurrenceAt(MarkerKind.Intro, position), file, facts.Mode, activity, now,
            facts.ControlsUp);

        var recap = timeline.Active(MarkerKind.Recap, position);
        var kind = recap is null ? MarkerKind.Credits : MarkerKind.Recap;
        var waits = facts.Covered || _intro.Pill is not null;
        var segmentSkip = _segment.Update(position, recap ?? timeline.Active(MarkerKind.Credits, position), file, IntroSkipMode.Ask,
            waits ? PromptActivity.Paused : facts.Loading ? PromptActivity.Stalled : activity, now, facts.ControlsUp, kind,
            skipsByItself: kind == MarkerKind.Credits && facts.AutoSkipCredits);

        Pill = _intro.Pill is { } intro ? IntroPill(intro)
            : _segment.Pill is { } segment && facts is { Presented: true, Loading: false } ? SegmentPill(kind, segment)
            : null;
        return introSkip is { } introEnd ? new SkipMarkerSeek(introEnd, SkipPillKind.SkipIntro, true)
            : segmentSkip is { } creditsEnd ? new SkipMarkerSeek(creditsEnd, SkipPillKind.SkipCredits, true)
            : null;
    }

    public SkipMarkerSeek? Select(double position)
    {
        if (Pill is not { } pill) return null;
        double target;
        if (_intro.Pill is not null) target = _intro.Select()!.Value;
        else if (position < _segment.Target) target = _segment.Select()!.Value;
        else return null;
        Pill = null;
        return new SkipMarkerSeek(target, pill.Kind, false);
    }

    public bool Back()
    {
        if (Pill is not { Timed: true }) return false;
        Pill = null;
        return _intro.Pill is not null ? _intro.Dismiss() : _segment.Dismiss();
    }

    public void Reset()
    {
        _intro.Reset();
        _segment.Reset();
        Pill = null;
    }

    private static SkipPill IntroPill(IntroPromptPill pill) => pill.Kind == IntroPromptKind.Undo
        ? new SkipPill(SkipPillKind.WatchIntro, PlaybackSkipMarkers.WatchIntroLabel, PlaybackSkipMarkers.IntroSkippedCaption, pill.Progress, true, true, pill.Run)
        : Offer(SkipPillKind.SkipIntro, PlaybackSkipMarkers.SkipIntroLabel, pill);

    private static SkipPill SegmentPill(MarkerKind kind, IntroPromptPill pill) => kind == MarkerKind.Recap
        ? Offer(SkipPillKind.SkipRecap, PlaybackSkipMarkers.SkipRecapLabel, pill)
        : Offer(SkipPillKind.SkipCredits, PlaybackSkipMarkers.SkipCreditsLabel, pill);

    private static SkipPill Offer(SkipPillKind kind, string label, IntroPromptPill pill)
    {
        var timed = pill.Kind != IntroPromptKind.Returned;
        return new SkipPill(kind, label, null, pill.Progress, timed, timed, pill.Run);
    }
}
