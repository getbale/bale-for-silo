namespace Bale.Core.Tests;

/// <summary>
/// How the player page serves its face (native/bale-app/src/player_face, whose own tests say what it shows and asks for). The page
/// runs on the console only, so its side is pinned by source.
/// </summary>
public sealed class PlayerFaceWiringTests
{
    private static string Read(string file) =>
        File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", file)).ReplaceLineEndings("\n");

    /// <summary>From the signature to the brace that closes the method (four spaces in).</summary>
    private static string Method(string file, string signature)
    {
        var source = Read(file);
        var start = source.IndexOf(signature, StringComparison.Ordinal);
        Assert.True(start >= 0, signature);
        return source[start..source.IndexOf("\n    }\n", start, StringComparison.Ordinal)];
    }

    private static void InOrder(string text, params string[] parts)
    {
        var at = 0;
        foreach (var part in parts)
        {
            var next = text.IndexOf(part, at, StringComparison.Ordinal);
            Assert.True(next >= 0, "out of order or missing: " + part);
            at = next + part.Length;
        }
    }

    /// <summary>What the face shows outranks the buffering quality's pill, so it goes first; nothing of it waits for a seek.</summary>
    [Fact]
    public void ATickGoesToTheFaceFirst()
    {
        InOrder(Method("PlayerPage.xaml.cs", "private void OnTick("),
            "UpdatePlaybackState(current, first);", "_face?.Tick()", "UpdateBufferingQuality(isOutranked);", "UpdateStartBudget();",
            "UpdateSeekWatchdog();", "PushSubtitleClock();", "if (_seeking) return;", "if (_face?.WantsFigures == true) GiveFigures();");
        Assert.Contains("controller.SetCompetingPillVisible(isOutranked);", Read("PlayerPage.BufferingQuality.cs"));
    }

    [Fact]
    public void AnAttemptIsToldBeforeAnythingOfItIsAskedFor() =>
        InOrder(Method("PlayerPage.xaml.cs", "private async Task StartAttemptAsync()"),
            "new Attempt(request, client);", "_subtitles.BeginPlay();", "_face?.BeginAttempt(++_attempts);", "_bufferingController?.NewAttempt();",
            "await PrepareStartAsync(client, headStart);", "attempt.Play = started.Attempt!;", "TellPlan(attempt);", "await MountPlanAsync(");

    /// <summary>One queue for the triggers, the scrubber, the chapters, the skip pill and the media remote; a waiting seek counts as the place.</summary>
    [Fact]
    public void EverySeekOfTheFaceGoesThroughTheSkipQueue()
    {
        Assert.Contains("case PlayerRequestKind.SeekTo: QueueSeekTo(value); break;", Read("PlayerPage.Face.cs"));
        Assert.DoesNotContain("PlaybackSession.Position =", Read("PlayerPage.Face.cs"));
        Assert.Contains("SkipTarget = _skipTarget ?? double.NaN,", Read("PlayerPage.Face.cs"));
        InOrder(Method("PlayerPage.Seek.cs", "private void QueueSeekTo("),
            "!_active || _leaving || _suspended", "!CanSeek(attempt)", "return;", "_pendingSkipTarget = _skipTarget = target;",
            "if (!_skipProcessing) _ = ProcessSkipsAsync();");
        // While a quality or track change is on its way the seek waits for its stream, as skips always did.
        Assert.Contains("(_skipProcessing || _replanFinished is not null || attempt.Media is { Opened: true, Started: true, FailureQueued: false });",
            Read("PlayerPage.Seek.cs"));
        Assert.Contains("if (attempt is not null && CanSeek(attempt)) flags |= PlayerFlags.CanSeek;", Read("PlayerPage.Face.cs"));
    }

    /// <summary>
    /// Android's credits skip ends the stream at once (ExoPlayer, STATE_ENDED); the console's fast seek would land a keyframe early
    /// and play the last seconds first. That a target at the end asks for this and not for a seek: player_face/tests/skip_pill.rs.
    /// </summary>
    [Fact]
    public void ASkipToTheEndOfTheFileEndsItWithoutASeek()
    {
        InOrder(Method("PlayerPage.Face.cs", "private void EndAt(double target)"),
            "is not { Media: { Opened: true, Started: true, FailureQueued: false } } attempt) return;", "attempt.EndedAt = target;",
            "_pendingSkipTarget = null;", "Pause(attempt);", "PostPosition(attempt, SourcePosition(attempt), paused: true);", "BufferingMediaEnded();");
        // Every position read from there is the end (the final report and Up Next too), until a later seek; a seek that was already
        // running lands paused.
        InOrder(Method("PlayerPage.Seek.cs", "private double SourcePosition("),
            "if (attempt.EndedAt is { } ended) attempt.Position = ended;", "else if (attempt.Media is");
        // The queue reads as idle only after that pause (a wait that found it idle first saw the stream still playing).
        var queue = Method("PlayerPage.Seek.cs", "private async Task ProcessSkipsAsync()");
        InOrder(queue, "finally", "if (_attempt is { EndedAt: not null } ended) Pause(ended);", "Volatile.Write(ref _skipProcessing, false);");
        Assert.Single(queue.Split('\n'), line => line.Contains("_skipProcessing = false", StringComparison.Ordinal)
            || line.Contains("Volatile.Write(ref _skipProcessing, false)", StringComparison.Ordinal));
        InOrder(Method("PlayerPage.Seek.cs", "private async Task<SeekResult> SeekAsync("),
            "return new(SeekOutcome.InvalidPosition);", "attempt.EndedAt = null;");
    }

    /// <summary>The face plays the next episode or shows its card; without one, or without a face, the player closes.</summary>
    [Fact]
    public void TheFilmsEndGoesToTheFace()
    {
        InOrder(Method("PlayerPage.Face.cs", "private void EndFilm()"),
            "BufferingMediaEnded();", "if (_face?.Tell(PlayerNews.FilmEnds) != true && !_leaving) _ = StopAndGoBackAsync();");
        Assert.Equal(2, Read("PlayerPage.FilmNews.cs").Split("EndFilm();").Length - 1);
    }

    [Fact]
    public void TheNextEpisodeReplacesThisPlayer()
    {
        InOrder(Method("PlayerPage.Face.cs", "private async Task PlayNextAsync("),
            // Shutting down ends the face, and with it what it read of the next episode.
            "_face!.TakeNext(start, _request?.Detail.LibraryId);", "if (_suspended) return;", "_leaving = true;", "await ShutdownAsync();",
            "if (!ReferenceEquals(frame?.Content, this)) return;", "frame.Navigate(typeof(PlayerPage),", "{ HeadStart = _nextHeadStart }",
            "frame.BackStack.RemoveAt(frame.BackStack.Count - 1);", "GoBackFromHere(frame);");
        InOrder(Method("PlayerPage.xaml.cs", "private Task ShutdownAsync()"), "_active = false;", "_face?.Dispose();", "_face = null;");
    }

    /// <summary>Back closes what the face has open; the next one leaves, whatever became of the face.</summary>
    [Fact]
    public void BackAlwaysLeavesInTheEnd() =>
        InOrder(Method("PlayerPage.xaml.cs", "public bool OnBack()"),
            "if (_leaving || _face?.Back() == true) return true;", "_ = StopAndGoBackAsync();", "return true;");

    /// <summary>Playback goes on without controls, and the error page doesn't need them.</summary>
    [Fact]
    public void ALayerThatDoesntOpenLeavesTheFilmAlone()
    {
        var open = Method("PlayerPage.FaceLayer.cs", "PlayerLayer IPlayerFaceHost.OpenLayer()");
        InOrder(open, "TakeFaceLayerDown();", "return PlayerLayer.NoRoom;", "RustUi.OpenPlayer(", "if (_faceLayer is null)", "TakeFaceLayerDown();",
            "return PlayerLayer.Failed;", "ElementCompositionPreview.SetElementChildVisual(host, _faceContainer);", "return PlayerLayer.Open;");
        foreach (var action in new[] { "Pause(", "QueueSeekTo(", "StopAttemptAsync(", "RunPlaybackControlAsync(" })
            Assert.DoesNotContain(action, open);
        Assert.Contains("new RustSurface(SubtitleLayer, playerError: message)", Read("PlayerPage.xaml.cs"));
    }

    /// <summary>The page has nothing but the film and the subtitles; the face's element comes over both.</summary>
    [Fact]
    public void TheFaceIsDrawnOverTheFilmAndItsSubtitles()
    {
        var make = Method("PlayerPage.FaceLayer.cs", "private RustGridHost MakeFaceHost(Panel parent)");
        Assert.Contains("parent.Children.Add(host);", make);
        Assert.Contains("Visibility = Visibility.Collapsed,", make);
        Assert.Contains("IsTabStop = false,", make);
        Assert.Contains("VideoHost.Parent is not Panel parent", Read("PlayerPage.FaceLayer.cs"));
    }

    /// <summary>The shelf and the pills go by the key, the controls by what the device sent.</summary>
    [Fact]
    public void AKeyOfTheElementGoesToTheFaceWithBothItsNames() =>
        InOrder(Method("PlayerPage.FaceLayer.cs", "private void FaceKey("),
            "_face?.KeyInLayer((int)e.Key, (int)e.OriginalKey, isDown, isFirst) == true;", "if (isTaken) e.Handled = true;");

    /// <summary>A pick ends, however it does, before the shelf shows what became of it.</summary>
    [Fact]
    public void ThePicksOfTheShelfTakeThePathOfEveryTrackChange()
    {
        var face = Read("PlayerPage.Face.cs");
        Assert.Contains("PickAsync(ChangeTracksAsync((int)number, null))", face);
        Assert.Contains("PickAsync(PickSubtitleAsync((int)number))", face);
        InOrder(Method("PlayerPage.Face.cs", "private async Task PickAsync("), "try { await change; }", "catch (Exception ex)", "_face?.Tell(PlayerNews.PickEnded);");
    }

    /// <summary>However the page goes on with a plan, the face hears of it.</summary>
    [Fact]
    public void EveryPlanIsTold()
    {
        InOrder(Method("PlayerPage.Face.cs", "private void TakePlan("), "attempt.Play!.Take(answer);", "TellPlan(attempt);");
        // A track that changes in place is no plan of the server's.
        InOrder(Method("PlayerPage.Tracks.cs", "private async Task<bool?> TrySwitchAudioLocallyAsync("), "attempt.Play.SwitchedAudio(index);", "TellPlan(attempt);");
    }
}
