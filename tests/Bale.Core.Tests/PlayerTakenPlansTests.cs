namespace Bale.Core.Tests;

/// <summary>
/// The seven places where the player goes on with a plan of the server's. They differ in what they keep and do, and nobody knows
/// yet which differences are meant: each is as it was. What the play keeps of the plan is in Rust
/// (native/bale-core/src/player_session/tests/taken_plans.rs); this is what the page does with it, which runs on the console only.
/// </summary>
public sealed class PlayerTakenPlansTests
{
    private const string Take = "TakePlan(attempt, answer);";
    private const string Quality = "AdoptBufferingPlan(";
    private const string WaitingSeek = "TakeReplanSeek(";
    private const string AllSubtitles = "DisposeSubtitles();";

    private static string Method(string file, string from, string to)
    {
        var text = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", file));
        var start = text.IndexOf(from, StringComparison.Ordinal);
        Assert.True(start >= 0, from);
        var end = text.IndexOf(to, start, StringComparison.Ordinal);
        Assert.True(end >= 0, to);
        return text[start..end];
    }

    private static void InOrder(string text, params string[] parts)
    {
        var at = 0;
        foreach (var part in parts)
        {
            var next = text.IndexOf(part, at, StringComparison.Ordinal);
            Assert.True(next >= 0, part);
            at = next + part.Length;
        }
    }

    [Fact]
    public void AStartReportsItsOwnEstimateAndTakesNoWaitingSeek()
    {
        var start = Method("PlayerPage.xaml.cs", "private async Task StartAttemptAsync()", "private async Task AttachSessionAsync(");
        InOrder(start, "attempt.SessionId = decision.SessionId!;", "attempt.Play = started.Attempt!;", "await AttachSessionAsync(attempt);",
            "AdoptBufferingPlan(attempt, controllerInitiated: false, started.EstimateKbps);", "await MountPlanAsync(");
        Assert.DoesNotContain(WaitingSeek, start);
    }

    /// <summary>The only one that may get another session, and that keeps the subtitle file it fetched.</summary>
    [Fact]
    public void ARecoveryKeepsTheFetchedSubtitleAndTakesNoWaitingSeek()
    {
        var recovery = Method("PlayerPage.xaml.cs", "        var failedRoute = attempt.Media?.Route;", "    private async Task ShowErrorAsync(");
        InOrder(recovery, "DisposeMount(attempt);", "DisposeSubtitles(keepFetched: true);", "ClientBufferingReplan(\"failure_recovery\")",
            "await StopSessionAsync(attempt, position);", "await AttachSessionAsync(attempt);", Take,
            "AdoptBufferingPlan(attempt, controllerInitiated: false, kept?.BandwidthEstimateKbps);", "await MountPlanAsync(");
        Assert.DoesNotContain(WaitingSeek, recovery);
    }

    /// <summary>It asks for the kept estimate again after the answer: the controller may have changed it meanwhile.</summary>
    [Fact]
    public void ASeekKeepsTheSubtitlesAndReportsTheKeptEstimateOfThatMoment()
    {
        var seek = Method("PlayerPage.Seek.cs", "private async Task<Mount?> ReanchorSeekAsync(", "private async Task<Mount?> RemountHlsAsync(");
        InOrder(seek, "await RequestReanchorAsync(attempt, source);", "Pause(attempt);", "DisposeMount(attempt);",
            "ClientBufferingReplan(\"seek_reanchor\")?.BandwidthEstimateKbps;", Take, "AdoptBufferingPlan(attempt, controllerInitiated: false, kept);",
            "await MountPlanAsync(");
        Assert.DoesNotContain(WaitingSeek, seek);
        Assert.DoesNotContain("DisposeSubtitles", seek);
    }

    /// <summary>As a seek, but it opens the new stream at 0 and moves no clock.</summary>
    [Fact]
    public void ARefusedRangeOpensTheNewStreamAtItsBeginning()
    {
        var refused = Method("PlayerPage.Media.cs", "private async Task RemountRefusedRangeAsync(", "private void MountFailed(");
        Assert.Contains("case FilmFailure.RangeRefused when !rangeRefused && attempt.ServerFeatures.Contains(PlaybackSeekReanchor.Feature):",
            Method("PlayerPage.Media.cs", "private async Task OpenMountAsync(", "private static async Task OpenReaderAsync("));
        InOrder(refused, "await RequestReanchorAsync(", "DisposeMount(attempt);", "ClientBufferingReplan(\"seek_reanchor\")?.BandwidthEstimateKbps;", Take,
            "AdoptBufferingPlan(attempt, controllerInitiated: false, kept);", "await MountPlanAsync(attempt, 0, paused, rangeRefused: true);");
        Assert.DoesNotContain(WaitingSeek, refused);
        Assert.DoesNotContain("DisposeSubtitles", refused);
        Assert.DoesNotContain("_sourcePosition", refused);
    }

    [Fact]
    public void ATrackChangeThatRemountsTakesAWaitingSeekAndNewSubtitles()
    {
        var remount = Method("PlayerPage.Tracks.cs", "private async Task RemountOnTracksAnswerAsync(", "private async Task RemountOnAudioReportAsync(");
        InOrder(remount, AllSubtitles, "DisposeMount(attempt);", Take, WaitingSeek,
            "AdoptBufferingPlan(attempt, controllerInitiated: false, kept?.BandwidthEstimateKbps);", "await MountPlanAsync(");
    }

    /// <summary>The plan that the controller measures stays the one before it, though the server knows a new one.</summary>
    [Fact]
    public void AnAnswerInPlaceIsNoNewPlanForTheBufferingQuality()
    {
        var subtitle = Method("PlayerPage.Tracks.cs", "private bool TryAdoptSubtitleInPlace(", "private void SaveTrackPicks(");
        InOrder(subtitle, Take, "ChangeSubtitle(attempt, media);");
        var report = Method("PlayerPage.Tracks.cs", "await attempt.Play.ReportAudioAsync(", "catch (OperationCanceledException) { Log.Info(\"player: audio report timed out");
        InOrder(report, "await RemountOnAudioReportAsync(attempt, media, answer);", Take);
        foreach (var inPlace in new[] { subtitle, report })
        {
            Assert.DoesNotContain(Quality, inPlace);
            Assert.DoesNotContain(WaitingSeek, inPlace);
            Assert.DoesNotContain("MountPlanAsync(", inPlace);
        }
        Assert.DoesNotContain("Subtitles(", report);
    }

    [Fact]
    public void AQualityChangeIsTheControllersOwnPlan()
    {
        var quality = Method("PlayerPage.BufferingQuality.cs", "await SendBufferingReplanAsync(attempt, play, position, sent);", "private static async Task<PlaybackNewPlan> SendBufferingReplanAsync(");
        InOrder(quality, AllSubtitles, "DisposeMount(attempt);", Take, WaitingSeek,
            "AdoptBufferingPlan(attempt, controllerInitiated: true, sent.BandwidthEstimateKbps);", "await MountPlanAsync(");
    }

    /// <summary>An eighth place would be a decision of its own.</summary>
    [Fact]
    public void NoOtherPlaceTakesAPlan()
    {
        var pages = Directory.GetFiles(Path.Combine(AppContext.BaseDirectory, "xbox-src"), "PlayerPage*.cs").Select(File.ReadAllText).ToArray();
        // The start makes the play; the in-place answers are two.
        Assert.Equal(7, pages.Sum(page => page.Split(Take).Length - 1));
        Assert.Equal(1, pages.Sum(page => page.Split(".Take(answer);").Length - 1));
        Assert.Equal(1, pages.Sum(page => page.Split("attempt.Play = started.Attempt!;").Length - 1));
    }
}
