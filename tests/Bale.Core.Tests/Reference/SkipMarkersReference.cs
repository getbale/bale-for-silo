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

internal sealed class ReferenceIntroSkipPrompt(long promptMs = IntroSkipPrompt.PromptMs, long pauseGraceMs = IntroSkipPrompt.PauseGraceMs)
{
    private readonly HashSet<string> _resolved = new(StringComparer.Ordinal);
    private string? _expiredKey;
    private string? _activeKey;
    private MarkerRange _activeRange;
    private IntroPromptKind _activeKind;
    private IntroSkipMode? _lastMode;
    private long _remainingMs;
    private long? _runningSince;
    private long? _stallSince;
    private int _run;

    public IntroPromptPill? Pill { get; private set; }

    public double? Update(double position, MarkerRange? intro, string? keyPrefix, IntroSkipMode mode, PromptActivity activity, long nowMs)
    {
        var (active, until) = Settle(activity, nowMs);
        var key = keyPrefix is not null && intro is { } range ? $"{keyPrefix}@{range.Start:R}-{range.End:R}" : null;

        if (mode != _lastMode)
        {
            _lastMode = mode;
            _expiredKey = null;
            ClearPrompt();
        }

        if (_activeKey is not null && _activeKind == IntroPromptKind.Undo && key == _activeKey)
        {
            Gate(active, until, nowMs);
            return null;
        }

        if (key is null || intro is not { } inside || !double.IsFinite(position) || !inside.Contains(position))
        {
            _expiredKey = null;
            ClearPrompt();
            return null;
        }

        if (_activeKey is not null && _activeKey != key)
        {
            _expiredKey = null;
            ClearPrompt();
        }

        if (mode == IntroSkipMode.Never || _resolved.Contains(key) || key == _expiredKey)
        {
            ClearPrompt();
            return null;
        }

        if (_activeKey is null)
        {
            if (activity != PromptActivity.Playing) return null;
            _activeKey = key;
            _activeRange = inside;
            _activeKind = mode == IntroSkipMode.Always ? IntroPromptKind.Undo : IntroPromptKind.Skip;
            _remainingMs = promptMs;
            _runningSince = nowMs;
            _run++;
            Publish();
            return _activeKind == IntroPromptKind.Undo ? inside.End : null;
        }

        Gate(active, until, nowMs);
        return null;
    }

    public double? Select()
    {
        if (_activeKey is not { } key) return null;
        var target = _activeKind == IntroPromptKind.Skip ? _activeRange.End : _activeRange.Start;
        _resolved.Add(key);
        _expiredKey = null;
        ClearPrompt();
        return target;
    }

    public bool Dismiss()
    {
        if (_activeKey is not { } key) return false;
        _resolved.Add(key);
        _expiredKey = null;
        ClearPrompt();
        return true;
    }

    public void Reset()
    {
        _resolved.Clear();
        _expiredKey = null;
        _lastMode = null;
        _stallSince = null;
        ClearPrompt();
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

    private void Gate(bool active, long until, long nowMs)
    {
        if (_activeKey is null) return;
        if (_runningSince is { } since)
        {
            _remainingMs -= Math.Max(0, until - since);
            _runningSince = active ? nowMs : null;
        }
        else if (active) _runningSince = nowMs;
        if (_remainingMs <= 0)
        {
            Expire();
            return;
        }
        Publish();
    }

    private void Expire()
    {
        if (_activeKey is { } key)
        {
            if (_activeKind == IntroPromptKind.Undo) _resolved.Add(key);
            else _expiredKey = key;
        }
        ClearPrompt();
    }

    private void Publish() =>
        Pill = new IntroPromptPill(_activeKind, _run, Math.Max(0, _remainingMs), _runningSince is not null, promptMs);

    private void ClearPrompt()
    {
        _activeKey = null;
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
    private readonly HashSet<string> _creditsSkipped = new(StringComparer.Ordinal);

    public SkipPill? Pill { get; private set; }

    public SkipMarkerSeek? Update(ReferenceMarkerTimeline? markers, double position, string? fileKey, IntroSkipMode mode,
        bool autoSkipCredits, PromptActivity activity, bool presented, bool loading, long nowMs)
    {
        var timeline = markers ?? ReferenceMarkerTimeline.Empty;
        var introActivity = presented ? activity : PromptActivity.Stalled;
        var skip = _intro.Update(position, timeline.OccurrenceAt(MarkerKind.Intro, position), fileKey,
            mode, introActivity, nowMs);
        if (_intro.Pill is { } intro)
        {
            Pill = IntroPill(intro);
            return skip is { } introEnd ? new SkipMarkerSeek(introEnd, SkipPillKind.SkipIntro, true) : null;
        }
        var eligible = presented && !loading && fileKey is not null;
        if (eligible && autoSkipCredits && activity == PromptActivity.Playing
            && timeline.Active(MarkerKind.Credits, position) is { } credits && _creditsSkipped.Add(CreditsKey(fileKey!, credits)))
        {
            Pill = null;
            return new SkipMarkerSeek(credits.End, SkipPillKind.SkipCredits, true);
        }
        Pill = eligible && Target(timeline, position) is { } target ? MarkerPill(target.Kind) : null;
        return null;
    }

    public SkipMarkerSeek? Select(ReferenceMarkerTimeline? markers, double position, string? fileKey)
    {
        var kind = Pill?.Kind;
        if (_intro.Select() is { } intro)
        {
            Pill = null;
            return new SkipMarkerSeek(intro, kind ?? SkipPillKind.SkipIntro, false);
        }
        if (kind is not (SkipPillKind.SkipRecap or SkipPillKind.SkipCredits) || fileKey is not { } file
            || Target(markers ?? ReferenceMarkerTimeline.Empty, position) is not { } target) return null;
        if (target.Kind == SkipPillKind.SkipCredits) _creditsSkipped.Add(CreditsKey(file, target.Range));
        Pill = null;
        return new SkipMarkerSeek(target.Range.End, target.Kind, false);
    }

    public bool Back()
    {
        if (!_intro.Dismiss()) return false;
        Pill = null;
        return true;
    }

    public void Reset()
    {
        _intro.Reset();
        _creditsSkipped.Clear();
        Pill = null;
    }

    private static (SkipPillKind Kind, MarkerRange Range)? Target(ReferenceMarkerTimeline markers, double position) =>
        markers.Active(MarkerKind.Recap, position) is { } recap ? (SkipPillKind.SkipRecap, recap)
        : markers.Active(MarkerKind.Credits, position) is { } credits ? (SkipPillKind.SkipCredits, credits)
        : null;

    private static string CreditsKey(string file, MarkerRange range) => $"{file}:credits@{range.Start:R}-{range.End:R}";

    private static SkipPill IntroPill(IntroPromptPill pill) => pill.Kind == IntroPromptKind.Undo
        ? new SkipPill(SkipPillKind.WatchIntro, PlaybackSkipMarkers.WatchIntroLabel, PlaybackSkipMarkers.IntroSkippedCaption, pill.Progress, true, true, pill.Run)
        : new SkipPill(SkipPillKind.SkipIntro, PlaybackSkipMarkers.SkipIntroLabel, null, pill.Progress, true, true, pill.Run);

    private static SkipPill MarkerPill(SkipPillKind kind) =>
        new(kind, kind == SkipPillKind.SkipRecap ? PlaybackSkipMarkers.SkipRecapLabel : PlaybackSkipMarkers.SkipCreditsLabel, null, 0, false, false, 0);
}
