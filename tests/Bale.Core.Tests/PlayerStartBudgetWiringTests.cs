using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

/// <summary>
/// How the Xbox player page uses the start budget (PlayerPage.StartBudget.cs). The page compiles only on Windows, so
/// its wiring is pinned by source here, and the debug switches are compiled and exercised directly.
/// </summary>
[Collection(nameof(DebugStartBudget))]
public class PlayerStartBudgetWiringTests
{
    private static string Read(string name) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, name)).ReplaceLineEndings("\n");

    [Fact]
    public void EveryMountGetsABudgetAndTheTickSpendsIt()
    {
        var media = Read("PlayerPage.Media.cs.txt");
        var player = Read("PlayerPage.cs.txt");
        var budget = Read("PlayerPage.StartBudget.cs.txt");
        Assert.Contains("StartBudget = NewStartBudget(),", media);
        Assert.Contains("try { await OpenMountAsync(attempt, media, transport, playerStart, paused, rangeRefused); }\n        finally { media.Mounting = false; }", media);
        Assert.Contains("Cleanup(\"dispose start budget\", () => media.StartBudget?.Dispose());", media);
        Assert.Contains("UpdateBufferingQuality(isOutranked);\n        UpdateStartBudget();", player);
        // Ready, ended, offline and deferral facts; a mount's own open never defers it.
        Assert.Contains("Started = media.Started,", budget);
        Assert.Contains("Ended = media.FailureQueued,", budget);
        Assert.Contains("Offline = ConnectionSpeedService.DeviceOffline,", budget);
        Assert.Contains("Deferred = _lifecycle.CurrentCount == 0 && !media.Mounting,", budget);
    }

    [Fact]
    public void EveryTransportOpenCanBeAbandonedAndTheEnginesWaitEndsWithTheMount()
    {
        var media = Read("PlayerPage.Media.cs.txt");
        Assert.DoesNotContain("await transport.Open", media);
        Assert.Contains("await OpenStepAsync(transport.OpenNativeStreamAsync(media.Token, OlderReader(attempt), media.Start.To), media.Token)", media);
        Assert.Contains("await OpenStepAsync(transport.OpenNativeHlsAsync(playerStart, media.Token), media.Token)", media);
        Assert.Contains("await OpenStepAsync(transport.OpenNativeProgressiveAsync(media.Token), media.Token)", media);
        // FFmpeg's own open cannot be cancelled: the mount's token fails the reads it waits for, for its duration.
        var stop = media.IndexOf("using var stopReading = media.Token.UnsafeRegister(", StringComparison.Ordinal);
        Assert.True(stop >= 0 && stop < media.IndexOf("await FFmpegMediaSource.CreateFromInputStreamAsync(", StringComparison.Ordinal));
        Assert.Contains("opening.Stream?.StopReading();", media);
        Assert.Contains("opening.Progressive?.StopReading();", media);
        // The engine waits as long as the budget lets it: the mount's token is what ends the wait (bale_gpu engine_open.rs).
        Assert.Contains("await engine.OpenAsync(source, type, canSeek: media.Progressive is null, media.Token,", media);
        var engine = Read("EngineBackend.cs.txt");
        var open = engine[engine.IndexOf("public async Task<int> OpenAsync(", StringComparison.Ordinal)..];
        Assert.True(open.IndexOf("cancel.UnsafeRegister(static backend => ((EngineBackend)backend!).CancelOpen(), this);", StringComparison.Ordinal) is var told and > 0
            && told < open.IndexOf("await Task.Run(() => Open(", StringComparison.Ordinal));
        Assert.Contains("private void CancelOpen() => Volatile.Write(ref _cancelOpen, 1);", engine);
        Assert.Contains("fixed (int* cancel = &_cancelOpen)", engine);
        // A page that leaves while the engine still opens ends the wait too.
        Assert.Contains("public override void Dispose()\n    {\n        CancelOpen();", engine);
    }

    [Fact]
    public void AnOpenTheEngineRefusesIsAFailedMountButOneTheBudgetEndedIsTheBudgets()
    {
        var media = Read("PlayerPage.Media.cs.txt");
        var mount = media[media.IndexOf("private async Task MountEngineAsync(", StringComparison.Ordinal)..];
        var at = -1;
        foreach (var step in new[] { "var hr = await engine.OpenAsync(", "if (!ReferenceEquals(attempt.Media, media)) return;", "if (hr >= 0)",
            // The budget's cancel leaves as such, before anything counts as a refusal.
            "media.Token.ThrowIfCancellationRequested();",
            // Neither the decoder's nor the network's fault: the remounts and the one replan decide (RecoverCoreAsync logs hr).
            "QueueFailure(attempt, media, hr, isDecoder: false, isNetwork: false);" })
        {
            var next = mount.IndexOf(step, at + 1, StringComparison.Ordinal);
            Assert.True(next > at, step);
            at = next;
        }
        var player = Read("PlayerPage.cs.txt");
        Assert.Contains("Log.Info($\"player: failed hr=0x{unchecked((uint)hresult):X8}\");", player);
        // No other player to fall back to.
        foreach (var text in new[] { media, player }) Assert.DoesNotContain("new MediaPlayer", text);
        // A debug file has no server to ask: its error screen says what refused it.
        Assert.Contains("attempt.Media?.EngineRefused == true ? \"the media engine could not open the file\"", player);
        Assert.True(mount.IndexOf("media.EngineRefused = true;", StringComparison.Ordinal) < at);
    }

    [Fact]
    public void TheControllerIsAskedFirstAndOtherwiseTheSingleReplanRuns()
    {
        var budget = Read("PlayerPage.StartBudget.cs.txt");
        var ranOut = budget[budget.IndexOf("private void StartBudgetRanOut(", StringComparison.Ordinal)..];
        var held = ranOut.IndexOf("attempt.HeldStartDeadline = media;", StringComparison.Ordinal);
        var asked = ranOut.IndexOf("_bufferingController?.StartDeadlinePassed() == true", StringComparison.Ordinal);
        var queued = ranOut.IndexOf("QueueFailure(attempt, media, 0, isDecoder: false, isNetwork: false, PlaybackStartBudget.Failure);", StringComparison.Ordinal);
        Assert.True(held > 0 && asked > held && queued > asked, "held, then asked, then the failure");
        Assert.Contains("if (media.Mounting) InterruptOpening(media);", ranOut);

        var player = Read("PlayerPage.cs.txt");
        Assert.Contains("if (attempt.Media is { StartBudgetRanOut: true } && failure is null && !hdrOutputFailed) failure = PlaybackStartBudget.Failure;", player);
        Assert.Contains("if (StartDeadlineLoweringOwns(attempt))", player);
        Assert.Contains("&& !PlaybackEmbeddedSubtitleFailure.Is(failure) && !keepsClaims)", player);
    }

    [Fact]
    public void TheLoweringWaitsForTheOpenAndHandsBackARefusal()
    {
        var quality = Read("PlayerPage.BufferingQuality.cs.txt");
        // It waits for the player, keeping seeks made meanwhile for its replacement (PlaybackReplanSeekTests).
        Assert.Contains("if (restore || heldAttempt is not null)\n        {\n            // Seeks made while this waits for the player are kept for it too.\n            BeginReplanSeeks();\n            await _lifecycle.WaitAsync();\n        }", quality);
        Assert.Equal(3, quality.Split("await RecoverHeldStartDeadlineAsync(heldAttempt);").Length - 1);
        Assert.Contains("adopted = true;\n            // The lowering is adopted: the mount that ran out of its start budget is gone with its held failure.\n            attempt.HeldStartDeadline = null;", quality);
    }

    [Fact]
    public void TheDebugSwitchesAreValidatedAndTheHangIsOneShot()
    {
        try
        {
            Assert.Equal(PlaybackStartBudget.BudgetMs, DebugStartBudget.BudgetMs);
            Assert.True(DebugStartBudget.TrySetBudget("5"));
            Assert.Equal(5_000, DebugStartBudget.BudgetMs);
            Assert.False(DebugStartBudget.TrySetBudget("0"));
            Assert.False(DebugStartBudget.TrySetBudget("121"));
            Assert.False(DebugStartBudget.TrySetBudget("-1"));
            Assert.False(DebugStartBudget.TrySetBudget(null));
            Assert.Equal(5_000, DebugStartBudget.BudgetMs);
            Assert.Contains("start-budget=5s hang=none", DebugStartBudget.Describe());

            Assert.False(DebugStartBudget.TrySetHang("forever"));
            Assert.True(DebugStartBudget.TrySetHang("open"));
            Assert.Equal("open", DebugStartBudget.TakeHang());
            Assert.Null(DebugStartBudget.TakeHang());
            Assert.True(DebugStartBudget.TrySetHang("ready"));
            Assert.True(DebugStartBudget.TrySetHang("none"));
            Assert.Null(DebugStartBudget.TakeHang());
        }
        finally
        {
            DebugStartBudget.TrySetBudget("default");
            DebugStartBudget.TrySetHang("none");
        }
        Assert.Contains("start-budget=45s (default) hang=none", DebugStartBudget.Describe());
    }

    [Fact]
    public async Task TheDebugHangEndsWithTheMount()
    {
        using var mount = new CancellationTokenSource();
        var hang = DebugStartBudget.HangAsync(mount.Token);
        await Task.Delay(20);
        Assert.False(hang.IsCompleted);
        await mount.CancelAsync();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => hang);
    }

    [Fact]
    public void TheDebugRouteAndScriptMatch()
    {
        var server = Read("DebugServer.cs.txt");
        Assert.Contains("case (\"GET\", \"/start-budget\"):", server);
        Assert.Contains("case (\"POST\", \"/start-budget\"):", server);
        Assert.Contains("\"/start-budget\" or", server);
        Assert.Contains("GET /start-budget, POST /start-budget?seconds={1..120|default}&hang={none|open|ready}", server);
        var script = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "bale-debug.sh"));
        Assert.Contains("start-budget)", script);
        Assert.Contains("seconds=([0-9]+|default)|hang=(none|open|ready)", script);
    }
}

[CollectionDefinition(nameof(DebugStartBudget), DisableParallelization = true)]
public sealed class DebugStartBudgetCollection;
