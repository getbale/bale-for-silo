using Bale.Core.Api.Models;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>The marker kinds of the server's contract (MarkerOccurrence.kind; silo-android MarkerTimeline.kt MarkerKind).</summary>
public enum MarkerKind { Intro, Credits, Recap, Preview }

/// <summary>One marker occurrence in source seconds, end-exclusive (silo-android model/catalog TimeRange).</summary>
public readonly record struct MarkerRange(double Start, double End)
{
    /// <summary>The spec's "inside": <c>start ≤ p &lt; end</c>.</summary>
    public bool Contains(double position) => position >= Start && position < End;
}

/// <summary>
/// Every marker occurrence of one file, in source-time order (silo-android shared/.../domain/player/MarkerTimeline.kt,
/// which mirrors the web player's <c>resolveMarkerRegions</c> / <c>markerOccurrenceAtTime</c>). The server's
/// <c>marker_segments</c> may list a kind more than once (two credits ranges around a mid-credits scene); its singular
/// <c>intro</c>/<c>credits</c>/<c>recap</c>/<c>preview</c> fields project only the first occurrence. Skips act on the
/// occurrence playing and never span the content between two of them.
/// </summary>
public sealed class MarkerTimeline
{
    internal MarkerTimelineHandle Handle { get; }

    private MarkerTimeline(MarkerTimelineHandle handle) => Handle = handle;

    public static MarkerTimeline Empty { get; } = new(MarkerTimelineHandle.Null);

    /// <summary>No valid occurrence of any kind.</summary>
    public bool IsEmpty => BaleCoreSkipMarkers.bale_core_marker_timeline_is_empty(Handle) != 0;

    /// <summary>
    /// Prefers <paramref name="segments"/>; the singular fields stand in when a server sends none. An empty list means no
    /// markers, even with stale singular fields. Invalid ranges (non-finite, negative start, end not after start) and
    /// unknown kinds are dropped; the rest are ordered by start, then end.
    /// </summary>
    public static unsafe MarkerTimeline Resolve(IEnumerable<(MarkerKind Kind, double Start, double End)>? segments,
        MarkerRange? intro = null, MarkerRange? credits = null, MarkerRange? recap = null, MarkerRange? preview = null)
    {
        NativeMarkerSegmentArg[]? args = null;
        if (segments is not null)
        {
            var list = new List<NativeMarkerSegmentArg>();
            foreach (var (kind, start, end) in segments)
                list.Add(new NativeMarkerSegmentArg { Kind = (byte)kind, Start = start, End = end });
            args = list.ToArray();
        }
        fixed (NativeMarkerSegmentArg* ptr = args)
        {
            var handle = BaleCoreSkipMarkers.bale_core_marker_timeline_create(
                hasSegments: segments is not null ? (byte)1 : (byte)0,
                segments: ptr,
                segmentsLen: args is not null ? (nuint)args.Length : 0,
                hasIntro: intro.HasValue ? (byte)1 : (byte)0,
                introStart: intro?.Start ?? 0,
                introEnd: intro?.End ?? 0,
                hasCredits: credits.HasValue ? (byte)1 : (byte)0,
                creditsStart: credits?.Start ?? 0,
                creditsEnd: credits?.End ?? 0,
                hasRecap: recap.HasValue ? (byte)1 : (byte)0,
                recapStart: recap?.Start ?? 0,
                recapEnd: recap?.End ?? 0,
                hasPreview: preview.HasValue ? (byte)1 : (byte)0,
                previewStart: preview?.Start ?? 0,
                previewEnd: preview?.End ?? 0);
            return new MarkerTimeline(handle);
        }
    }

    /// <summary>A catalog detail version's markers: the singular fields only (the catalog read carries no marker_segments).</summary>
    public static MarkerTimeline From(FileVersion? version) => version is null ? Empty
        : Resolve(null, Range(version.Intro), Range(version.Credits), Range(version.Recap), Range(version.Preview));

    /// <summary>
    /// The file's effective markers (getFileMarkers): every occurrence from <c>marker_segments</c>; the singular fields
    /// stand in only when a server leaves the list out.
    /// </summary>
    public static MarkerTimeline From(FileMarkers markers)
    {
        ArgumentNullException.ThrowIfNull(markers);
        var segments = markers.MarkerSegments?
            .Where(segment => segment.Kind is not null && segment.StartSeconds is not null && segment.EndSeconds is not null)
            .Select(segment => (Kind(segment.Kind!.Value), segment.StartSeconds!.Value, segment.EndSeconds!.Value))
            .ToList();
        return Resolve(segments, Range(markers.Intro), Range(markers.Credits), Range(markers.Recap), Range(markers.Preview));
    }

    /// <summary>Valid occurrences of <paramref name="kind"/>, ordered by start then end.</summary>
    public unsafe IReadOnlyList<MarkerRange> Ranges(MarkerKind kind)
    {
        var count = Count(kind);
        if (count == 0) return [];
        var raw = new NativeMarkerRange[count];
        fixed (NativeMarkerRange* ptr = raw)
        {
            var written = (int)BaleCoreSkipMarkers.bale_core_marker_timeline_ranges(Handle, (byte)kind, ptr, (nuint)count);
            var result = new MarkerRange[written];
            for (var i = 0; i < written; i++)
                result[i] = new MarkerRange(raw[i].Start, raw[i].End);
            return result;
        }
    }

    /// <summary>How many occurrences of <paramref name="kind"/> the file has (logging).</summary>
    public int Count(MarkerKind kind) => (int)BaleCoreSkipMarkers.bale_core_marker_timeline_count(Handle, (byte)kind);

    /// <summary>The occurrence of <paramref name="kind"/> playing at <paramref name="position"/>; ranges are end-exclusive.</summary>
    public MarkerRange? Active(MarkerKind kind, double position) =>
        BaleCoreSkipMarkers.bale_core_marker_timeline_active(Handle, (byte)kind, position, out var range) != 0
            ? new MarkerRange(range.Start, range.End)
            : null;

    /// <summary>
    /// The occurrence a prompt for <paramref name="kind"/> is about: the one playing or, between occurrences, the one that
    /// last started, so an undo offered after a skip stays anchored to the range it skipped. Before any starts, the
    /// first, so scrubbing back past it keeps that undo too. The prompt still checks the playhead against the range
    /// before offering anything.
    /// </summary>
    public MarkerRange? OccurrenceAt(MarkerKind kind, double position) =>
        BaleCoreSkipMarkers.bale_core_marker_timeline_occurrence_at(Handle, (byte)kind, position, out var range) != 0
            ? new MarkerRange(range.Start, range.End)
            : null;

    /// <summary>
    /// Where the closing credits begin: the start of the last credits range, extended back over credits ranges that run
    /// into it (1 s of rounding allowed), so a scene between two credits ranges still counts as part of the episode.
    /// </summary>
    public double? FinalCreditsStart() =>
        BaleCoreSkipMarkers.bale_core_marker_timeline_final_credits_start(Handle, out var start) != 0 ? start : null;

    private static MarkerRange? Range(Marker? marker) =>
        marker is { Start: { } start, End: { } end } ? new MarkerRange(start, end) : null;

    private static MarkerRange? Range(MarkerSegment? segment) =>
        segment is { StartSeconds: { } start, EndSeconds: { } end } ? new MarkerRange(start, end) : null;

    private static MarkerKind Kind(MarkerOccurrence_kind kind) => kind switch
    {
        MarkerOccurrence_kind.Intro => MarkerKind.Intro,
        MarkerOccurrence_kind.Credits => MarkerKind.Credits,
        MarkerOccurrence_kind.Recap => MarkerKind.Recap,
        _ => MarkerKind.Preview,
    };
}
