namespace Bale.Core.Tests;

/// <summary>
/// Leaving the app ends the viewing (behavior-spec PL-8): a return closes the player to the page it was opened from,
/// never on an error. The page compiles only on Windows, so its source is read here.
/// </summary>
public sealed class PlayerAwayWiringTests
{
    private static string Source(string file) =>
        File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", file)).ReplaceLineEndings("\n");

    /// <summary>From the signature to the brace that closes the method (four spaces in).</summary>
    private static string Method(string source, string signature)
    {
        var start = source.IndexOf(signature, StringComparison.Ordinal);
        Assert.True(start >= 0, signature);
        return source[start..source.IndexOf("\n    }\n", start, StringComparison.Ordinal)];
    }

    [Fact]
    public void AReturnToTheAppClosesThePlayer()
    {
        var back = Method(Source("PlayerPage.xaml.cs"), "Task RestoreAfterBackgroundAsync()");
        Assert.Contains("PagesWindow.LeavePlayer(this);", back);
        Assert.DoesNotContain("ShowErrorAsync", back);
        Assert.DoesNotContain("StartAttemptAsync", back);
    }

    [Fact]
    public void WhatWasPlayedIsNotedWhileTheSessionStillKnowsIt()
    {
        var leave = Method(Source("PlayerPage.xaml.cs"), "Task SuspendPlaybackAsync()");
        var noted = leave.IndexOf("_face?.Tell(PlayerNews.RecordReturn);", StringComparison.Ordinal);
        Assert.True(noted > 0 && noted < leave.IndexOf("ShutdownAsync();", StringComparison.Ordinal));
    }

    [Fact]
    public void NoNextEpisodeStartsOnceTheAppWasLeft()
    {
        var next = Method(Source("PlayerPage.Face.cs"), "Task PlayNextAsync(string start)");
        var stop = next.IndexOf("if (_suspended) return;", StringComparison.Ordinal);
        Assert.True(stop > 0 && stop < next.IndexOf("PagesWindow.OpenNext(", StringComparison.Ordinal));
    }
}
