using Bale.Core.Playback;
using Bale.Core.Settings;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing the Rust-backed skip marker logic against the C# originals in
/// <c>Reference/SkipMarkersReference.cs</c> (docs/rust-port.md).
/// </summary>
public class RustPortSkipMarkersDifferentialTests
{
    private static readonly MarkerKind[] AllKinds = Enum.GetValues<MarkerKind>();
    private static readonly IntroSkipMode[] AllModes = [IntroSkipMode.Never, IntroSkipMode.Ask, IntroSkipMode.Always];
    private static readonly PromptActivity[] AllActivities = [PromptActivity.Playing, PromptActivity.Stalled, PromptActivity.Paused];

    [Fact]
    public void MarkerTimelineMatchesReferenceOnRandomInputs()
    {
        var rng = new Random(20261206);
        for (var i = 0; i < 300; i++)
        {
            var useSegments = rng.Next(4) != 0;
            List<(MarkerKind Kind, double Start, double End)>? segments = null;
            if (useSegments)
            {
                var count = rng.Next(0, 12);
                segments = new List<(MarkerKind, double, double)>(count);
                for (var s = 0; s < count; s++)
                    segments.Add((AllKinds[rng.Next(AllKinds.Length)], NextBound(rng), NextBound(rng)));
            }
            var intro = NextOptRange(rng);
            var credits = NextOptRange(rng);
            var recap = NextOptRange(rng);
            var preview = NextOptRange(rng);

            var rust = MarkerTimeline.Resolve(segments, intro, credits, recap, preview);
            var reference = ReferenceMarkerTimeline.Resolve(segments, intro, credits, recap, preview);

            Assert.Equal(reference.IsEmpty, rust.IsEmpty);
            Assert.Equal(reference.FinalCreditsStart(), rust.FinalCreditsStart());
            foreach (var kind in AllKinds)
            {
                Assert.Equal(reference.Count(kind), rust.Count(kind));
                Assert.Equal(reference.Ranges(kind), rust.Ranges(kind));
            }
            for (var q = 0; q < 20; q++)
            {
                var pos = NextPosition(rng);
                var kind = AllKinds[rng.Next(AllKinds.Length)];
                Assert.Equal(reference.Active(kind, pos), rust.Active(kind, pos));
                Assert.Equal(reference.OccurrenceAt(kind, pos), rust.OccurrenceAt(kind, pos));
            }
        }
    }

    [Fact]
    public void IntroSkipPromptMatchesReferenceOnRandomStreams()
    {
        var rng = new Random(20261207);
        string?[] keys = [null, "", "file-1", "file-2", "file-\uD800-unpaired"];
        MarkerRange?[] intros = [null, new(30, 90), new(600, 660), new(0, 10), new(30, 90)];

        for (var run = 0; run < 150; run++)
        {
            var promptMs = rng.Next(0, 4) switch { 0 => 0L, 1 => 1_000L, 2 => 3_000L, _ => 5_000L };
            var graceMs = rng.Next(0, 3) switch { 0 => 0L, 1 => 500L, _ => 1_500L };
            var rust = new IntroSkipPrompt(promptMs, graceMs);
            var reference = new ReferenceIntroSkipPrompt(promptMs, graceMs);
            long now = 0;

            for (var step = 0; step < 120; step++)
            {
                now += rng.Next(0, 2_000);
                var action = rng.Next(100);
                if (action < 70)
                {
                    var pos = NextPosition(rng);
                    var intro = intros[rng.Next(intros.Length)];
                    var key = keys[rng.Next(keys.Length)];
                    var mode = AllModes[rng.Next(AllModes.Length)];
                    var activity = AllActivities[rng.Next(AllActivities.Length)];

                    var rSeek = rust.Update(pos, intro, key, mode, activity, now);
                    var cSeek = reference.Update(pos, intro, key, mode, activity, now);
                    Assert.Equal(cSeek, rSeek);
                }
                else if (action < 85)
                {
                    Assert.Equal(reference.Select(), rust.Select());
                }
                else if (action < 95)
                {
                    Assert.Equal(reference.Dismiss(), rust.Dismiss());
                }
                else
                {
                    rust.Reset();
                    reference.Reset();
                }

                Assert.Equal(reference.Pill, rust.Pill);
            }
        }
    }

    [Fact]
    public void PlaybackSkipMarkersMatchesReferenceOnRandomStreams()
    {
        var rng = new Random(20261208);
        string?[] files = [null, "file-1", "file-2"];
        var segmentSets = new (MarkerKind Kind, double Start, double End)[][]
        {
            [],
            [(MarkerKind.Recap, 0, 25), (MarkerKind.Intro, 30, 90), (MarkerKind.Credits, 2975, 3160), (MarkerKind.Credits, 3189, 3300)],
            [(MarkerKind.Recap, 20, 60), (MarkerKind.Intro, 30, 90), (MarkerKind.Credits, 50, 120)],
        };
        var rustTimelines = segmentSets.Select(s => MarkerTimeline.Resolve(s)).ToArray();
        var refTimelines = segmentSets.Select(s => ReferenceMarkerTimeline.Resolve(s)).ToArray();

        for (var run = 0; run < 150; run++)
        {
            var rust = new PlaybackSkipMarkers(3_000, 1_000);
            var reference = new ReferencePlaybackSkipMarkers(3_000, 1_000);
            long now = 0;

            for (var step = 0; step < 120; step++)
            {
                now += rng.Next(0, 2_000);
                var idx = rng.Next(rustTimelines.Length + 1);
                var rustMarkers = idx < rustTimelines.Length ? rustTimelines[idx] : null;
                var refMarkers = idx < refTimelines.Length ? refTimelines[idx] : null;
                var pos = rng.Next(10) switch
                {
                    0 => 10,
                    1 => 35,
                    2 => 55,
                    3 => 90,
                    4 => 3000,
                    5 => 3170,
                    6 => 3200,
                    7 => double.NaN,
                    _ => rng.NextDouble() * 3400,
                };
                var file = files[rng.Next(files.Length)];
                var mode = AllModes[rng.Next(AllModes.Length)];
                var autoCredits = rng.Next(2) == 0;
                var activity = AllActivities[rng.Next(AllActivities.Length)];
                var presented = rng.Next(5) != 0;
                var loading = rng.Next(5) == 0;
                var facts = new SkipMarkerFacts
                {
                    Position = pos,
                    Markers = rustMarkers,
                    FileKey = file,
                    Mode = mode,
                    AutoSkipCredits = autoCredits,
                    Activity = activity,
                    Presented = presented,
                    Loading = loading,
                    NowMs = now,
                };

                var action = rng.Next(100);
                if (action < 70)
                {
                    var rSeek = rust.Update(facts);
                    var cSeek = reference.Update(refMarkers, pos, file, mode, autoCredits, activity, presented, loading, now);
                    Assert.Equal(cSeek, rSeek);
                }
                else if (action < 85)
                {
                    var rSeek = rust.Select(facts);
                    var cSeek = reference.Select(refMarkers, pos, file);
                    Assert.Equal(cSeek, rSeek);
                }
                else if (action < 95)
                {
                    Assert.Equal(reference.Back(), rust.Back());
                }
                else
                {
                    rust.Reset();
                    reference.Reset();
                }

                Assert.Equal(reference.Pill, rust.Pill);
            }
        }

        // EndsPlayback differential check
        double[] targets = [double.NaN, double.NegativeInfinity, double.PositiveInfinity, -1, 0, 98.9, 99.0, 99.5, 100.0, 105.0];
        double?[] durations = [null, double.NaN, double.PositiveInfinity, -10, 0, 100.0];
        foreach (var target in targets)
        foreach (var duration in durations)
            Assert.Equal(ReferencePlaybackSkipMarkers.EndsPlayback(target, duration), PlaybackSkipMarkers.EndsPlayback(target, duration));
    }

    private static double NextBound(Random rng) => rng.Next(12) switch
    {
        0 => double.NaN,
        1 => double.PositiveInfinity,
        2 => -5.0,
        3 => -0.0,
        4 => 0.0,
        _ => Math.Round(rng.NextDouble() * 100, 1),
    };

    private static MarkerRange? NextOptRange(Random rng) =>
        rng.Next(3) == 0 ? null : new MarkerRange(NextBound(rng), NextBound(rng));

    private static double NextPosition(Random rng) => rng.Next(12) switch
    {
        0 => double.NaN,
        1 => double.PositiveInfinity,
        2 => double.NegativeInfinity,
        3 => -1.0,
        4 => 0.0,
        5 => 30.0,
        6 => 35.0,
        7 => 90.0,
        _ => rng.NextDouble() * 700,
    };
}
