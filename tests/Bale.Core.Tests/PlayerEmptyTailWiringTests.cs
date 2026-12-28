namespace Bale.Core.Tests;

/// <summary>
/// How the Xbox player ends a mount that started past the media's end (silo-server 4bee8f8, PlayerPage.Media.cs
/// EndAtEmptyTail). The page compiles only on Windows, so its wiring is pinned by source here; the reader's flag is
/// RustHlsStreamTests and native/bale-core/src/hls.rs.
/// </summary>
public class PlayerEmptyTailWiringTests
{
    private static string Read(string name) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, name)).ReplaceLineEndings("\n");

    [Fact]
    public void AnOpenFailureAFailureOrAMountThatNeverStartsEndsThereInsteadOfReplanning()
    {
        // FFmpeg can't open an MPEG-TS stream of only PAT/PMT: that open failure ends playback, it doesn't replan
        // (native/bale-core/src/film_order/tests/failures.rs tells it from the others).
        var opening = Read("PlayerPage.Media.cs.txt");
        var tail = opening.IndexOf("case FilmFailure.EmptyTail:", StringComparison.Ordinal);
        var end = opening.IndexOf("EndAtEmptyTail(attempt, media);\n                break;", Math.Max(tail, 0), StringComparison.Ordinal);
        Assert.True(tail > 0 && end > tail && end < opening.IndexOf("case FilmFailure.Engine:", StringComparison.Ordinal));
        var media = Read("xbox-src/PlayerPage.FilmNews.cs");
        Assert.Contains("else if (!media.Started && reads is { EndedWithoutMedia: true }) EndAtEmptyTail(attempt, media);\n        else QueueFailure(attempt, media, failure.HResult, failure.IsDecoder, failure.IsNetwork);", media);

        var helper = media[media.IndexOf("private void EndAtEmptyTail(Attempt attempt, Mount media)", StringComparison.Ordinal)..];
        helper = helper[..helper.IndexOf("private void TrackProgressiveIdle(", StringComparison.Ordinal)];
        Assert.Contains("if (!IsCurrent(attempt, media) || media.FailureQueued || media.Started) return;", helper);
        // Marked finished first, so no failure, start budget or seek watchdog acts on it, then ended as MediaEnded does.
        var finished = helper.IndexOf("media.FailureQueued = true;", StringComparison.Ordinal);
        var ended = helper.IndexOf("EndFilm();", StringComparison.Ordinal);
        Assert.True(finished > 0 && ended > finished);
        Assert.DoesNotContain("QueueFailure", helper);
        Assert.DoesNotContain("RecoverCoreAsync", helper);

        var budget = Read("PlayerPage.StartBudget.cs.txt");
        var tick = budget[budget.IndexOf("private void UpdateStartBudget()", StringComparison.Ordinal)..];
        var check = tick.IndexOf("if (!media.Started && !media.Mounting && !media.FailureQueued && media.Film.Reads().Forward is { EndedWithoutMedia: true })", StringComparison.Ordinal);
        var spend = tick.IndexOf("if (budget.Update(now, facts)) StartBudgetRanOut(attempt, media);", StringComparison.Ordinal);
        Assert.True(check > 0 && spend > check, "an opened mount past the end ends before its budget is spent");
    }
}
