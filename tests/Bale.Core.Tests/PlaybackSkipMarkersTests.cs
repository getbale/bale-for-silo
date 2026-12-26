using Bale.Core.Playback;
using Bale.Core.Settings;

namespace Bale.Core.Tests;

/// <summary>
/// The player's skip markers: Android TV's intro prompt and its recap/credits prompt (IntroAutoSkipController.kt
/// observe / observeSegmentPill, MarkerSkipTarget.kt), and the automatic credits skip.
/// </summary>
public class PlaybackSkipMarkersTests
{
    private static readonly MarkerTimeline Markers = MarkerTimeline.Resolve(
    [
        (MarkerKind.Recap, 0, 25), (MarkerKind.Intro, 30, 90),
        (MarkerKind.Credits, 2975, 3160), (MarkerKind.Credits, 3189, 3300),
    ]);

    private static SkipMarkerFacts Facts(double position, IntroSkipMode mode = IntroSkipMode.Ask, bool autoCredits = false,
        PromptActivity activity = PromptActivity.Playing, bool presented = true, bool loading = false, long now = 0,
        string? file = "file-1", bool covered = false, bool controls = false) => new()
        {
            Position = position, Markers = Markers, FileKey = file, Mode = mode, AutoSkipCredits = autoCredits,
            Activity = activity, Presented = presented, Loading = loading, Covered = covered, ControlsUp = controls, NowMs = now,
        };

    [Fact]
    public void TheIntroOffersSkipIntroWhichTakesFocusAndRunsATimer()
    {
        var skips = new PlaybackSkipMarkers();
        Assert.Null(skips.Update(Facts(35)));
        var pill = Assert.IsType<SkipPill>(skips.Pill);
        Assert.Equal((SkipPillKind.SkipIntro, "Skip Intro", (string?)null), (pill.Kind, pill.Label, pill.Caption));
        Assert.True(pill.Timed);
        Assert.True(pill.TakesFocus);
        Assert.Equal(0, pill.Progress);
        skips.Update(Facts(37, now: 5_000));
        Assert.Equal(0.5, skips.Pill!.Progress, 6);
        Assert.Null(skips.Update(Facts(39, now: 10_000)));
        Assert.Null(skips.Pill);
        // Select on the offer seeks to the intro's end.
        skips.Update(Facts(95, now: 10_100));
        skips.Update(Facts(35, now: 10_200));
        Assert.Equal(new SkipMarkerSeek(90, SkipPillKind.SkipIntro, false), skips.Select(35));
        Assert.Null(skips.Pill);
    }

    [Fact]
    public void AlwaysSkipsTheIntroAndOffersWatchIntroUnderItsCaption()
    {
        var skips = new PlaybackSkipMarkers();
        Assert.Equal(new SkipMarkerSeek(90, SkipPillKind.SkipIntro, true), skips.Update(Facts(35, IntroSkipMode.Always)));
        var pill = skips.Pill!;
        Assert.Equal((SkipPillKind.WatchIntro, "Watch Intro", "Intro skipped"), (pill.Kind, pill.Label, pill.Caption));
        Assert.True(pill.TakesFocus);
        // Pinned to the intro while playback runs on past it; Watch Intro goes back to the start.
        Assert.Null(skips.Update(Facts(91, IntroSkipMode.Always, now: 1_000)));
        Assert.Equal(SkipPillKind.WatchIntro, skips.Pill!.Kind);
        Assert.Equal(new SkipMarkerSeek(30, SkipPillKind.WatchIntro, false), skips.Select(92));
        Assert.Null(skips.Update(Facts(35, IntroSkipMode.Always, now: 2_000)));
        Assert.Null(skips.Pill);
    }

    [Fact]
    public void TheUndoSurvivesTheReloadItsOwnSkipCauses()
    {
        // An HLS or remux seek remounts: the new mount is not presented for a moment, and must not take the undo down.
        var skips = new PlaybackSkipMarkers();
        skips.Update(Facts(35, IntroSkipMode.Always));
        skips.Update(Facts(90, IntroSkipMode.Always, activity: PromptActivity.Stalled, presented: false, loading: true, now: 500));
        Assert.Equal(SkipPillKind.WatchIntro, skips.Pill?.Kind);
        skips.Update(Facts(84, IntroSkipMode.Always, now: 1_000));
        Assert.Equal(SkipPillKind.WatchIntro, skips.Pill?.Kind);
    }

    [Fact]
    public void NothingIsOfferedOrSkippedBeforeTheMountPresents()
    {
        var skips = new PlaybackSkipMarkers();
        Assert.Null(skips.Update(Facts(35, IntroSkipMode.Always, presented: false)));
        Assert.Null(skips.Pill);
        Assert.Null(skips.Update(Facts(3000, autoCredits: true, presented: false)));
        Assert.Null(skips.Pill);
        Assert.Null(skips.Update(Facts(10, presented: false)));
        Assert.Null(skips.Pill);
        Assert.NotNull(skips.Update(Facts(35, IntroSkipMode.Always)));
    }

    [Fact]
    public void RecapAndCreditsAskLikeTheIntroWhateverItsMode()
    {
        foreach (var mode in new[] { IntroSkipMode.Never, IntroSkipMode.Ask, IntroSkipMode.Always })
        {
            var skips = new PlaybackSkipMarkers();
            Assert.Null(skips.Update(Facts(10, mode)));
            Assert.Equal(new SkipPill(SkipPillKind.SkipRecap, "Skip Recap", null, 0, true, true, 1), skips.Pill);
            Assert.Null(skips.Update(Facts(3000, mode, now: 1_000)));
            Assert.Equal(new SkipPill(SkipPillKind.SkipCredits, "Skip Credits", null, 0, true, true, 2), skips.Pill);
            skips.Update(Facts(3005, mode, now: 6_000));
            Assert.Equal(0.5, skips.Pill!.Progress, 6);
            Assert.Null(skips.Update(Facts(3010, mode, now: 11_000)));
            Assert.Null(skips.Pill);
            // Gone in the gap between two credits ranges, and the second makes its own offer.
            skips.Update(Facts(3170, mode, now: 12_000));
            Assert.Null(skips.Pill);
            skips.Update(Facts(3200, mode, now: 13_000));
            Assert.Equal((SkipPillKind.SkipCredits, 3), (skips.Pill!.Kind, skips.Pill.Run));
            // Each occurrence skips to its own end, never over the scene between them.
            Assert.Equal(new SkipMarkerSeek(3300, SkipPillKind.SkipCredits, false), skips.Select(3200));
            Assert.Null(skips.Pill);
            skips.Update(Facts(3000, mode, now: 14_000));
            Assert.Equal(new SkipMarkerSeek(3160, SkipPillKind.SkipCredits, false), skips.Select(3000));
        }
    }

    [Theory]
    [InlineData(35, SkipPillKind.SkipIntro)]
    [InlineData(10, SkipPillKind.SkipRecap)]
    [InlineData(3000, SkipPillKind.SkipCredits)]
    public void AnOfferWhoseTimerRanOutReturnsWithTheControlsUntimedAndWithoutTakingOver(double position, SkipPillKind kind)
    {
        var skips = new PlaybackSkipMarkers();
        skips.Update(Facts(position));
        skips.Update(Facts(position, now: 10_000));
        Assert.Null(skips.Pill);
        skips.Update(Facts(position, now: 11_000, controls: true));
        var pill = Assert.IsType<SkipPill>(skips.Pill);
        Assert.Equal((kind, 0.0, false, false), (pill.Kind, pill.Progress, pill.Timed, pill.TakesFocus));
        // Back goes on to the controls; the pill leaves with them and comes back with them.
        Assert.False(skips.Back());
        skips.Update(Facts(position, now: 12_000));
        Assert.Null(skips.Pill);
        skips.Update(Facts(position, now: 13_000, controls: true));
        Assert.Equal(kind, skips.Select(position)?.Kind);
        skips.Update(Facts(position, now: 14_000, controls: true));
        Assert.Null(skips.Pill);
    }

    [Fact]
    public void WithTheControlsUpTheOfferLosesItsTimerWithoutLeaving()
    {
        var skips = new PlaybackSkipMarkers();
        skips.Update(Facts(35, controls: true));
        Assert.True(skips.Pill?.Timed);
        skips.Update(Facts(45, now: 10_000, controls: true));
        Assert.Equal((SkipPillKind.SkipIntro, false), (skips.Pill!.Kind, skips.Pill.Timed));
        Assert.Equal(90, skips.Select(45)?.Target);
    }

    [Fact]
    public void TheRecapPillWaitsBehindTheIntroPillAndHidesDuringAReload()
    {
        var overlapping = MarkerTimeline.Resolve([(MarkerKind.Intro, 0, 60), (MarkerKind.Recap, 10, 40)]);
        var skips = new PlaybackSkipMarkers();
        skips.Update(Facts(15) with { Markers = overlapping });
        Assert.Equal(SkipPillKind.SkipIntro, skips.Pill?.Kind);
        skips.Update(Facts(16, now: 5_000) with { Markers = overlapping });
        Assert.True(skips.Back());
        // Its own ten seconds, in full.
        skips.Update(Facts(17, now: 5_250) with { Markers = overlapping });
        Assert.Equal((SkipPillKind.SkipRecap, 0.0), (skips.Pill!.Kind, skips.Pill.Progress));
        skips.Update(Facts(18, loading: true, now: 5_500) with { Markers = overlapping });
        Assert.Null(skips.Pill);
        skips.Update(Facts(19, now: 5_750) with { Markers = overlapping });
        Assert.Equal(SkipPillKind.SkipRecap, skips.Pill?.Kind);
        skips.Update(Facts(20, file: null, now: 6_000) with { Markers = overlapping });
        Assert.Null(skips.Pill);
    }

    [Fact]
    public void UpNextHoldsTheCreditsTimer()
    {
        var skips = new PlaybackSkipMarkers();
        skips.Update(Facts(3000));
        skips.Update(Facts(3004, now: 4_000));
        skips.Update(Facts(3005, now: 5_000, covered: true));
        skips.Update(Facts(3065, now: 65_000, covered: true));
        skips.Update(Facts(3066, now: 66_000));
        Assert.Equal(0.5, skips.Pill!.Progress, 6);
        // Credits that begin under Up Next make their offer once it is gone.
        var covered = new PlaybackSkipMarkers();
        covered.Update(Facts(3000, covered: true));
        Assert.Null(covered.Pill);
        covered.Update(Facts(3030, now: 30_000));
        Assert.Equal((SkipPillKind.SkipCredits, 0.0), (covered.Pill!.Kind, covered.Pill.Progress));
    }

    [Theory]
    [InlineData(35)]
    [InlineData(10)]
    [InlineData(3000)]
    public void BackDismissesATimedPillForGood(double position)
    {
        var skips = new PlaybackSkipMarkers();
        skips.Update(Facts(position));
        Assert.True(skips.Back());
        Assert.Null(skips.Pill);
        Assert.False(skips.Back());
        // Decided for this attempt, with the controls up too; a reset (a new attempt) offers it again.
        skips.Update(Facts(position + 1, now: 100, controls: true));
        Assert.Null(skips.Pill);
        skips.Update(Facts(200, now: 200));
        skips.Update(Facts(position, now: 300));
        Assert.Null(skips.Pill);
        skips.Reset();
        skips.Update(Facts(position, now: 400));
        Assert.NotNull(skips.Pill);
    }

    [Fact]
    public void SkipCreditsOnSkipsEachCreditsOccurrenceOnceWhilePlaying()
    {
        var skips = new PlaybackSkipMarkers();
        // Not while paused or seeking: entering the credits that way skips once playback runs there.
        Assert.Null(skips.Update(Facts(2980, autoCredits: true, activity: PromptActivity.Paused)));
        Assert.Null(skips.Update(Facts(2980, autoCredits: true, activity: PromptActivity.Stalled)));
        Assert.Null(skips.Pill);
        Assert.Equal(new SkipMarkerSeek(3160, SkipPillKind.SkipCredits, true), skips.Update(Facts(2980, autoCredits: true)));
        Assert.Null(skips.Pill);
        // Scrubbing back into the same credits plays them: that is what the viewer went back for.
        Assert.Null(skips.Update(Facts(3000, autoCredits: true, controls: true)));
        Assert.Null(skips.Pill);
        // The second occurrence is its own.
        Assert.Equal(new SkipMarkerSeek(3300, SkipPillKind.SkipCredits, true), skips.Update(Facts(3190, autoCredits: true)));
        // A recap still asks. Off (the default), credits ask too.
        Assert.Null(skips.Update(Facts(10, autoCredits: true)));
        Assert.Equal(SkipPillKind.SkipRecap, skips.Pill?.Kind);
        var off = new PlaybackSkipMarkers();
        Assert.Null(off.Update(Facts(2980)));
        Assert.Equal(SkipPillKind.SkipCredits, off.Pill?.Kind);
    }

    [Fact]
    public void AManualSkipCreditsDecidesItsOccurrence()
    {
        var skips = new PlaybackSkipMarkers();
        skips.Update(Facts(3000));
        Assert.Equal(3160, skips.Select(3000)?.Target);
        Assert.Null(skips.Update(Facts(3001, autoCredits: true)));
        Assert.Null(skips.Pill);
        skips.Reset();
        Assert.Equal(3160, skips.Update(Facts(3001, autoCredits: true))?.Target);
    }

    [Fact]
    public void SelectWithNoPillDoesNothing()
    {
        var skips = new PlaybackSkipMarkers();
        Assert.Null(skips.Select(3000));
        skips.Update(Facts(200));
        Assert.Null(skips.Pill);
        Assert.Null(skips.Select(200));
        // The playhead counts at the press: credits that ended meanwhile give nothing.
        skips.Update(Facts(3000));
        Assert.Null(skips.Select(3170));
    }

    [Theory]
    // The console's case: closing credits that run to the end of a 2652 s file skip to its duration.
    [InlineData(2652, true)]
    [InlineData(2651.4, true)]
    // At or within a second of the end, or past it.
    [InlineData(2651, true)]
    [InlineData(2700, true)]
    // Anything earlier still plays: a scene after the credits, or credits before the last minutes.
    [InlineData(2650.9, false)]
    [InlineData(2600, false)]
    [InlineData(0, false)]
    public void ASkipToTheEndOfTheFileEndsPlaybackInsteadOfSeeking(double target, bool ends) =>
        Assert.Equal(ends, PlaybackSkipMarkers.EndsPlayback(target, 2652));

    [Fact]
    public void WithoutAKnownDurationASkipAlwaysSeeks()
    {
        foreach (var duration in new double?[] { null, 0, -5, double.NaN, double.PositiveInfinity })
            Assert.False(PlaybackSkipMarkers.EndsPlayback(2652, duration), $"{duration}");
        Assert.False(PlaybackSkipMarkers.EndsPlayback(double.NaN, 2652));
        Assert.True(PlaybackSkipMarkers.EndsPlayback(double.PositiveInfinity, 2652));
    }

    [Fact]
    public void ClosingCreditsThatRunToTheEndSkipToIt()
    {
        // Manual and automatic Skip Credits both target the occurrence's end, here the file's.
        var markers = MarkerTimeline.Resolve([(MarkerKind.Credits, 2560, 2652)]);
        SkipMarkerFacts At(double position, bool autoCredits = false) => new()
        {
            Position = position, Markers = markers, FileKey = "file-1", Mode = IntroSkipMode.Ask, AutoSkipCredits = autoCredits,
            Activity = PromptActivity.Playing, Presented = true,
        };
        var manual = new PlaybackSkipMarkers();
        manual.Update(At(2600));
        Assert.Equal(SkipPillKind.SkipCredits, manual.Pill?.Kind);
        var press = Assert.IsType<SkipMarkerSeek>(manual.Select(2600));
        Assert.True(PlaybackSkipMarkers.EndsPlayback(press.Target, 2652));
        var automatic = Assert.IsType<SkipMarkerSeek>(new PlaybackSkipMarkers().Update(At(2561, autoCredits: true)));
        Assert.True(automatic.Automatic);
        Assert.True(PlaybackSkipMarkers.EndsPlayback(automatic.Target, 2652));
    }
}
