using Bale.Core.Api.Models;
using Bale.Core.Playback;
using static Bale.Core.Tests.PlaybackTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// A start asks for what the server offers before the player knows the rest of it: the same requests as without the head start,
/// in the same order, the first one earlier.
/// </summary>
public sealed class PlaybackHeadStartTests
{
    private const string Read = "GET /api/v2/playback/capabilities";
    private const string Post = "POST /api/v2/playback/start";
    private static readonly LoopbackApiAnswer Busy = new(503, "{}") { Headers = [("Retry-After", "1")] };

    private sealed class ManualClock : TimeProvider
    {
        private long _ticks;
        public override long TimestampFrequency => TimeSpan.TicksPerSecond;
        public override long GetTimestamp() => Interlocked.Read(ref _ticks);
        public void Advance(double seconds) => Interlocked.Add(ref _ticks, TimeSpan.FromSeconds(seconds).Ticks);
    }

    /// <summary>A server that admits every start.</summary>
    /// <param name="read">Its answer to the first, second … question what it offers.</param>
    private static LoopbackApiServer Server(Func<int, Task<LoopbackApiAnswer?>> read)
    {
        var reads = 0;
        return LoopbackApiServer.Of(request => Ask(request) == Read ? read(Interlocked.Increment(ref reads))
            : Task.FromResult<LoopbackApiAnswer?>(new(201, Decision)));
    }

    private static LoopbackApiServer Server(Func<int, LoopbackApiAnswer?> read) => Server(asked => Task.FromResult(read(asked)));
    private static LoopbackApiServer Server() => Server(_ => Capabilities);

    private static string Ask(LoopbackApiRequest request) => $"{request.Method} {request.Path}";
    private static string[] Asked(LoopbackApiServer server) => [.. server.Requests.Select(Ask)];

    private static async Task HasBeenAskedAsync(LoopbackApiServer server, int times)
    {
        for (var tries = 0; server.Requests.Length < times && tries < 1000; tries++) await Task.Delay(10);
        Assert.Equal(times, server.Requests.Length);
    }

    private static Task<PlaybackDecision> StartAsync(SiloClient client, PlaybackHeadStart? headStart, string profile = "profile",
        CancellationToken cancellationToken = default) =>
        client.Playback.StartAsync(Start() with { ProfileId = profile }, new Installation(), headStart, cancellationToken);

    [Fact]
    public async Task AFirstPlayAsksOnceAndBeforeItsStart()
    {
        using var server = Server();
        using var client = Create(server);

        var headStart = client.Playback.BeginStart();
        // Before the rest of the start is known.
        await HasBeenAskedAsync(server, 1);
        // The session's services take the installation from it, on the first play.
        Assert.Equal("installation", (await client.Playback.GetCapabilitiesAsync(headStart)).InstallationId);
        var decision = await StartAsync(client, headStart);

        Assert.Equal("session", decision.SessionId);
        Assert.Equal([Read, Post], Asked(server));
        Assert.True(client.Playback.LastStart!.Early);
    }

    [Fact]
    public async Task TheRequestsAreTheSameAsWithoutIt()
    {
        const string offer = """
            {"installation_id":"installation","state":"available","allowed":true,"protocol_versions":[3],
             "features":["sequenced_progress_v1","buffering_quality_v1","connection_speed_v1"],
             "bandwidth_probe_url":"/api/v2/playback/bandwidth-probe","bandwidth_probe_target_kbps":115000,
             "bandwidth_probe_automatic":true,"bandwidth_probe_max_age_seconds":604800}
            """;
        var requests = new List<string[]>();
        foreach (var early in new[] { false, true })
        {
            using var server = Server(_ => offer);
            using var client = Create(server);
            client.Playback.Speed.EstimatesEnabled = true;
            client.Playback.Speed.Update(null, new() { Probe = new(48_000, false, DateTimeOffset.UtcNow.AddHours(-1), "wifi") });

            await StartAsync(client, early ? client.Playback.BeginStart() : null);

            requests.Add([.. server.Requests.Select(request => string.Join('\n', request.Headers
                .Where(header => !header.Key.Equals("Host", StringComparison.OrdinalIgnoreCase)).Select(header => $"{header.Key}: {header.Value}")
                .Order(StringComparer.Ordinal).Prepend(Ask(request)).Append(request.Body)))]);
            // The schedule of the speed test comes with it.
            Assert.Equal(115_000, client.Playback.Speed.Schedule!.TargetKbps);
        }
        Assert.Equal(requests[0], requests[1]);
        Assert.Contains("\"bandwidth_estimate_kbps\":48000", requests[1][1]);
    }

    [Fact]
    public async Task AnAnswerStillOnItsWayIsWaitedFor()
    {
        var answered = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var server = Server(async _ =>
        {
            await answered.Task;
            return Capabilities;
        });
        using var client = Create(server);

        var start = StartAsync(client, client.Playback.BeginStart());
        await Task.WhenAny(start, Task.Delay(200));
        Assert.False(start.IsCompleted);
        Assert.Equal([Read], Asked(server));

        answered.SetResult();
        await start;
        Assert.Equal([Read, Post], Asked(server));
        Assert.True(client.Playback.LastStart!.Early);
    }

    [Fact]
    public async Task AFailedReadIsNobodysFailureTheStartAsksAgain()
    {
        // How often the server is asked until it counts as a failure: a read is sent again as every other is.
        (LoopbackApiAnswer Answer, int Times)[] failures =
        [
            (new(500, "{}"), 1), (new(403, "{}"), 1), (new(404, "{}"), 1), (new(200, "<html>", "text/html"), 1), (new(200), 1),
            (new(200, "{\"installation_id\":"), 1), (LoopbackApiAnswer.Lost, 2), (new(503, "{}") { Headers = [("Retry-After", "0")] }, 4),
        ];
        foreach (var (failure, times) in failures)
        {
            using var server = Server(read => read <= times ? failure : Capabilities);
            using var client = Create(server);

            var decision = await StartAsync(client, client.Playback.BeginStart());

            Assert.Equal("session", decision.SessionId);
            Assert.Equal([.. Enumerable.Repeat(Read, times + 1), Post], Asked(server));
            Assert.False(client.Playback.LastStart!.Early);
        }
    }

    [Fact]
    public async Task TheAnswerToTheSecondQuestionCounts()
    {
        using var server = Server(read => read == 1 ? new(500, """{"title":"First"}""") : new(403, """{"title":"Second"}"""));
        using var client = Create(server);

        var error = await Assert.ThrowsAsync<Problem>(() => StartAsync(client, client.Playback.BeginStart()));

        Assert.Equal("Second", error.Title);
        Assert.Equal([Read, Read], Asked(server));
    }

    /// <param name="answered">The answer is there before the viewer changes.</param>
    /// <param name="returns">The first viewer is back when the start comes: with new rights, for all Bale knows.</param>
    [Theory]
    [InlineData(true, false)]
    [InlineData(false, false)]
    [InlineData(true, true)]
    [InlineData(false, true)]
    public async Task AnAnswerForAnotherViewerDoesNotCount(bool answered, bool returns)
    {
        var changed = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var server = Server(async read =>
        {
            if (read == 1 && !answered) await changed.Task;
            return Capabilities;
        });
        using var client = Create(server);

        var headStart = client.Playback.BeginStart();
        if (answered) await client.Playback.GetCapabilitiesAsync(headStart);
        else await HasBeenAskedAsync(server, 1);
        client.UseProfile("other");
        if (returns) client.UseProfile("profile");
        changed.SetResult();
        var viewer = returns ? "profile" : "other";
        await StartAsync(client, headStart, viewer);

        Assert.Equal([$"{Read} profile", $"{Read} {viewer}", $"{Post} {viewer}"],
            server.Requests.Select(request => $"{Ask(request)} {request.Headers["X-Profile-Id"]}"));
        Assert.False(client.Playback.LastStart!.Early);
    }

    [Fact]
    public async Task AnAnswerOfAnotherServerDoesNotCount()
    {
        using var before = Server();
        using var server = Server();
        using var left = Create(before);
        using var client = Create(server);

        await StartAsync(client, left.Playback.BeginStart());

        Assert.Equal([Read, Post], Asked(server));
        Assert.False(client.Playback.LastStart!.Early);
    }

    [Theory]
    [InlineData(29.9, true)]
    [InlineData(30, false)]
    public async Task AnAnswerCountsForHalfAMinute(double seconds, bool counts)
    {
        var clock = new ManualClock();
        using var server = Server();
        using var client = Create(server, clock);
        var headStart = client.Playback.BeginStart();
        await client.Playback.GetCapabilitiesAsync(headStart);

        clock.Advance(seconds);
        await StartAsync(client, headStart);

        Assert.Equal(counts, client.Playback.LastStart!.Early);
        Assert.Equal(counts ? [Read, Post] : [Read, Read, Post], Asked(server));
    }

    [Fact]
    public async Task AnOldQuestionWithoutAnAnswerIsNotWaitedFor()
    {
        var clock = new ManualClock();
        using var server = Server(read => read == 1 ? (LoopbackApiAnswer?)null : Capabilities);
        using var client = Create(server, clock);
        var headStart = client.Playback.BeginStart();
        await HasBeenAskedAsync(server, 1);

        clock.Advance(30);
        await StartAsync(client, headStart).WaitAsync(TimeSpan.FromSeconds(30));

        Assert.Equal([Read, Read, Post], Asked(server));
    }

    /// <param name="answer">200: the answer is there when the viewer leaves. 503: the read would be sent again in a second. 0: nothing comes.</param>
    [Theory]
    [InlineData(200)]
    [InlineData(503)]
    [InlineData(0)]
    public async Task NothingIsAskedOnceThePlayerIsLeft(int answer)
    {
        using var server = Server(_ => answer switch { 200 => Capabilities, 503 => Busy, _ => null });
        using var client = Create(server);
        var headStart = client.Playback.BeginStart();
        await HasBeenAskedAsync(server, 1);
        // The session's services wait for the answer without a token of their own.
        var services = client.Playback.GetCapabilitiesAsync(headStart);
        if (answer == 200) await services;

        headStart.CallOff();

        if (answer != 200) await Assert.ThrowsAnyAsync<OperationCanceledException>(() => services);
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => client.Playback.GetCapabilitiesAsync(headStart));
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => StartAsync(client, headStart));
        // Longer than the busy server asked for.
        await Task.Delay(TimeSpan.FromSeconds(1.3));
        Assert.Equal([Read], Asked(server));
    }

    [Fact]
    public async Task TheStartsOwnEndDoesNotWaitForTheAnswer()
    {
        using var server = Server(_ => (LoopbackApiAnswer?)null);
        using var client = Create(server);
        using var attempt = new CancellationTokenSource();
        var start = StartAsync(client, client.Playback.BeginStart(), cancellationToken: attempt.Token);

        attempt.Cancel();

        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => start);
        await HasBeenAskedAsync(server, 1);
    }

    [Fact]
    public async Task WithoutAViewerNothingIsAskedAndTheStartSaysSo()
    {
        using var server = Server();
        using var client = new SiloClient(server.Uri, Identity);

        var headStart = client.Playback.BeginStart();

        await Assert.ThrowsAsync<InvalidOperationException>(() => StartAsync(client, headStart));
        Assert.Empty(server.Requests);
    }

    [Theory]
    [InlineData(false, "capabilities=120ms (early=yes) start=340ms")]
    [InlineData(true, "capabilities=120ms (early=no) start=340ms")]
    public async Task TheLogSaysHowLongTheServerTook(bool fails, string line)
    {
        var clock = new ManualClock();
        var reads = 0;
        using var server = LoopbackApiServer.Of(request =>
        {
            var failure = fails && Ask(request) == Read && Interlocked.Increment(ref reads) == 1;
            clock.Advance(failure ? 5 : Ask(request) == Read ? 0.12 : 0.34);
            return Task.FromResult<LoopbackApiAnswer?>(failure ? new LoopbackApiAnswer(500, "{}")
                : Ask(request) == Read ? Capabilities : new LoopbackApiAnswer(201, Decision));
        });
        using var client = Create(server, clock);

        await StartAsync(client, client.Playback.BeginStart());

        Assert.Equal(line, client.Playback.LastStart!.ToString());
    }

    private static string Source(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", file));

    private static string Section(string text, string from, string to)
    {
        var start = text.IndexOf(from, StringComparison.Ordinal);
        Assert.True(start >= 0, from);
        return text[start..text.IndexOf(to, start, StringComparison.Ordinal)];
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

    /// <summary>The page itself runs on the console only.</summary>
    [Fact]
    public void ThePlayerAsksBeforeItsFadeAndEveryWayOutEndsIt()
    {
        var page = Source("PlayerPage.xaml.cs");
        InOrder(Section(page, "private async Task StartAttemptAsync()", "private async Task AttachSessionAsync("),
            "var headStart = BeginHeadStart();", "await _lifecycle.WaitAsync();", "await StopAttemptAsync();", "_room = MakeRoomAsync();",
            "await PrepareStartAsync(client, headStart);",
            "await DetectClaimsAsync(attempt);", "await client.Playback.StartAsync(start, services.Installation, headStart, ct);",
            "PlaybackMessages.ValidatePlayable(decision)", "Log.Info($\"player: admitted | {client.Playback.LastStart}\");",
            "await AttachSessionAsync(attempt);", "OpenStreamEarly(attempt, playerStart);", "await MountPlanAsync(attempt, playerStart,",
            "        finally\n        {\n            EndHeadStart();\n            _starting = false;");
        // Back, the next episode, another page and leaving the app all shut the player down, also before there is an attempt.
        InOrder(Section(page, "private Task ShutdownAsync()", "private async Task ShutdownCoreAsync()"),
            "_active = false;", "EndHeadStart();", "_attempt?.Cancellation.Cancel();");

        var headStart = Source("PlayerPage.HeadStart.cs");
        InOrder(Section(headStart, "private PlaybackHeadStart? BeginHeadStart()", "private void EndHeadStart()"),
            "if (!_active || _leaving || _suspended || _request is not { } request) return null;",
            "if (request.DebugUrl is not null) return null;",
            "if (Session.Client is not { IsSignedIn: true, ProfileId: not null } client) return null;",
            "_headStart = request.HeadStart ?? PlayerRequest.BeginStart(client);", "_request = request with { HeadStart = null };");
        Assert.Contains("_headStart?.CallOff();", headStart);
        Assert.Contains("await PlaybackSessions.PrepareAsync(client, headStart);", headStart);
        Assert.Contains("await client.Playback.GetCapabilitiesAsync(headStart);", Source("Services/PlaybackSessions.cs"));
        // The first start, a retry and a renewed session are this method; the next episode opens a new player.
        Assert.Equal(1, page.Split("new Attempt(request, client)").Length - 1);
        Assert.Equal(2, page.Split("await StartAttemptAsync();").Length - 1);
        Assert.Contains("await StartAttemptAsync();", Source("PlayerPage.SessionRenewal.cs"));

        // Whoever opens the player asks before it reads the title.
        // A title's page says so when Play is pressed (native/bale-app/src/title_page/tests/plays.rs).
        InOrder(Source("RustAppPage.xaml.cs"), "case \"prepare_player\" when CanOpen(entry):", "_headStart = PlayerRequest.BeginStart(entry.Client);",
            "case \"open_player\" when CanOpen(entry):");
        InOrder(Section(Source("RustAppPage.Player.cs"), "private void OpenPlayer(", "private static double? Number("),
            "var headStart = _headStart;", "_headStart = null;", "Frame.Navigate(typeof(PlayerPage),", "{ HeadStart = headStart }");
        InOrder(Source("Services/CardPlayback.cs"), "PlayerRequest.BeginStart(client);", "await client.Detail.GetAsync(target, library);", "{ HeadStart = headStart };");
        InOrder(Section(Source("PlayerPage.UpNext.cs"), "private async Task AdvanceToNextAsync()", "catch (Exception ex)"),
            "PlayerRequest.BeginStart(attempt.Client);", "await attempt.Client.Detail.GetAsync(next.ContentId, attempt.Request.Detail.LibraryId);", "{ HeadStart = headStart }");

        // Only what needs the menus' room waits for the page's fade: a mount, and the error screen.
        InOrder(Section(headStart, "private async Task MakeRoomAsync()", "private PlaybackHeadStart? BeginHeadStart()"),
            "await pageFrame.WhenTransitionSettledAsync();", "if (!_active || _leaving || _suspended) return;", "UiResidency.EnterPlayback();",
            "PlaybackMemoryRelease.Shared.WaitAsync(");
        var media = Source("PlayerPage.Media.cs");
        InOrder(Section(media, "private async Task MountPlanAsync(", "private async Task OpenMountAsync("),
            "await _room;", "await WaitForMountCloseAsync(\"mount\");", "_hdrOutput.", "EarlyStreamFor(attempt, playerStart);", "new Mount(");
        InOrder(Section(page, "private async Task ShowErrorAsync(", "private void SetLoading("), "await _room.", "_state = \"error\";");
        // The stream opened early is this mount's or nobody's.
        InOrder(Section(media, "private async Task OpenMountAsync(", "Log.Info(\"player: FFmpeg before create stream\");"),
            "else if (attempt.EarlyStream is { } early)", "attempt.EarlyStream = null;", "await OpenStepAsync(early.Opening, media.Token);");
        InOrder(Section(page, "private async Task StopAttemptAsync()", "public bool OnBack()"),
            "attempt.Cancellation.Cancel();", "finally", "DropEarlyStream(attempt);", "attempt.Cancellation.Dispose();");
    }

    /// <summary>A resumed film starts a little before the place where the viewer stopped. Only what they have seen may move that place.</summary>
    [Fact]
    public void AFilmLeftBeforeItsFirstPictureStaysWhereItWas()
    {
        var page = Source("PlayerPage.xaml.cs");
        InOrder(page, "PlaceToReport(Attempt attempt, double position) =>", "attempt.HasPlayed || attempt.Request.SuppressResumeRewind ? position : 0;");
        // Everything Silo hears of a place goes through it: the session's first, the heartbeat's, a jump's and the last one.
        InOrder(page, "Reporter.AttachSessionAsync(attempt.SessionId!, PlaceToReport(attempt, attempt.Position)",
            "Reporter.RecordPositionAsync(attempt.SessionId!, PlaceToReport(attempt, position)",
            "Reporter.StopAsync(attempt.SessionId!, PlaceToReport(attempt, position)");
        InOrder(Source("PlayerPage.Seek.cs"), "Reporter.ReportProgressAsync(attempt.SessionId!, PlaceToReport(attempt, source)");
        InOrder(Source("PlayerPage.Media.cs"), "if (position > media.PlayingFrom.Value + 0.05) media.Started = true;",
            "if (media.Started) attempt.HasPlayed = _hasPlayed = true;");
        // Whoever goes on from an earlier attempt starts exactly where the viewer was, and its place counts. A start that
        // showed nothing is made again as it was.
        InOrder(Source("PlayerPage.SessionRenewal.cs"), "_request = attempt.HasPlayed ? request with { OverridePosition = position, SuppressResumeRewind = true } : request;");
        InOrder(page, "_request = _hasPlayed", "SuppressResumeRewind = true, StartPaused = false }", ": request with { StartPaused = false };");
        InOrder(page, "_sourcePosition = 0;", "_hasPlayed = false;");
    }

    /// <summary>The film starts while the player fades in: a viewer who turns away at once must not get it all the same.</summary>
    [Fact]
    public void BackReachesAPlayerThatStillFadesIn()
    {
        var app = Source("App.xaml.cs");
        Assert.Contains("PageFrame.IsTransitioning && !(IsBack(key) && sender is Frame { Content: PlayerPage });", app);
        InOrder(Section(app, "private static void OnPreviewKeyDown(", "private static void OnPreviewKeyUp("), "if (DropsInput(sender, e.Key))", "e.Handled = true;");
        InOrder(Section(app, "private static void OnPreviewKeyUp(", "private static VirtualKey PlayerTransportKey("), "if (DropsInput(sender, e.Key)) e.Handled = true;");
        InOrder(Section(app, "internal static bool GoBack(Frame frame)", "RustCardMenuHost.CloseActive()"),
            "if (PageFrame.IsTransitioning && frame.Content is not PlayerPage)", "return true;");
    }
}
