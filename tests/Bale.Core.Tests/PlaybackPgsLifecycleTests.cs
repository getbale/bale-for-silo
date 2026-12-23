using System.Collections.Concurrent;
using System.Net;
using System.Net.Sockets;
using System.Text;
using Bale.Core.Api.Models;
using Bale.Core.Connection;
using Bale.Core.Playback;
using Bale.Xbox;
using Bale.Xbox.Services;
using Windows.Media.Playback;
using Account = Bale.Core.Auth.Account;
using TokenPair = Bale.Core.Auth.TokenPair;
using static Bale.Core.Tests.PlaybackTestSupport;

namespace Bale.Core.Tests;

[Collection("Player seek")]
public class PlaybackPgsLifecycleTests
{
    private static PlaybackPlan Plan(double source = 1500, double origin = 1492)
    {
        var plan = PlaybackMediaTestSupport.Plan();
        plan.Delivery = "server_remux_hls";
        plan.Stream!.Protocol = "hls";
        plan.Timeline = new() { SourceStartSeconds = source, PlayerStartSeconds = source - origin, TimelineOffsetSeconds = origin };
        plan.Source!.DurationSeconds = 3600;
        plan.Subtitle = new()
        {
            Mode = "render", TrackId = "file:42:subtitle:0",
            Artifact = new() { Format = "sup", MimeType = "application/octet-stream", Url = "/api/v2/stream/session/subtitles/0.sup?file_id=42" },
        };
        return plan;
    }
    private static MediaPlaybackSession Session(double position) => new(position)
    {
        CanSeek = true, Ranges = [(0, 3600)], PlaybackState = MediaPlaybackState.Paused,
    };

    private static SiloClient CreateClient(PgsServer server)
    {
        var client = new SiloClient(server.BaseUri, new ClientIdentity("test", "Test", "test", "Bale"));
        client.SignIn(new TokenPair
        {
            AccessToken = "test-access", ExpiresIn = 3600, User = new Account { Id = "account" },
        }, profileId: "profile", profileToken: "test-profile-proof");
        return client;
    }

    [Fact]
    public async Task WindowsFollowMountedSourceTimeWhenPausedSeekingAndStartingOver()
    {
        using var server = new PgsServer();
        using var client = CreateClient(server);
        var installation = new Installation();
        var reporter = client.Playback.CreateProgressReporter(installation, new InMemoryPlaybackJournal(), "login");
        using var player = new PlayerPage(client, Start(), Plan(), installation, reporter, Session(8));
        player.BeginPgs();
        await player.WaitPgsAsync();
        Assert.Equal(new(1470,1650), player.PgsCoverage);
        Assert.Equal(1_500_000, player.SubtitleClocks.Last());
        Assert.True(player.IsPaused);
        player.Session.Position = TimeSpan.FromSeconds(38); player.TickPgs();
        await player.WaitPgsAsync();
        Assert.Single(server.Requests); // A covered forward seek needs no fetch.
        player.Session.Position = TimeSpan.FromSeconds(0); player.TickPgs();
        Assert.Single(server.Requests); // Covered backward seek retains its cue history.
        var clears = player.PgsClears;
        player.Session.Position = TimeSpan.FromSeconds(113); player.TickPgs(); // Source 1605: prefetch.
        await player.WaitPgsAsync();
        Assert.Equal(new(1575,1755),player.PgsCoverage);
        Assert.Equal(clears,player.PgsClears); // The current cue stays on screen during overlap.
        player.Session.Position = TimeSpan.FromSeconds(308); player.TickPgs();
        await player.WaitPgsAsync();
        Assert.Equal(new(1770,1950), player.PgsCoverage);
        Assert.Equal(1_800_000, player.SubtitleClocks.Last());
        player.ClearPgsForTest();
        Assert.Equal(0UL,player.PgsBoundToken);

        using var startOver = new PlayerPage(client,Start(),Plan(0,0),installation,reporter,Session(0));
        startOver.BeginPgs(); await startOver.WaitPgsAsync();
        Assert.Equal(new(0,180),startOver.PgsCoverage);
        Assert.Equal(0,startOver.SubtitleClocks.Last());
    }

    [Fact]
    public async Task ADecodeSupersededByASeekCannotCommitItsWindow()
    {
        using var server = new PgsServer();
        using var client = CreateClient(server);
        var reporter = client.Playback.CreateProgressReporter(new Installation(),new InMemoryPlaybackJournal(),"login");
        using var player = new PlayerPage(client,Start(),Plan(),new Installation(),reporter,Session(8));
        var decoding = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var resume = new ManualResetEventSlim();
        PgsSubtitleWindow.BeforeDecode = range =>
        {
            if (range.Start != 1470) return;
            decoding.TrySetResult();
            Assert.True(resume.Wait(TimeSpan.FromSeconds(10)));
        };
        try
        {
            player.BeginPgs();
            await decoding.Task.WaitAsync(TimeSpan.FromSeconds(10));
            player.Session.Position = TimeSpan.FromSeconds(308); player.TickPgs();
            resume.Set();
            await player.WaitPgsAsync();
            Assert.Equal(new(1770,1950),Assert.Single(player.PgsCommits));
        }
        finally { resume.Set(); PgsSubtitleWindow.BeforeDecode = null; }
    }

    [Fact]
    public async Task SeekingBackIntoRetainedCoverageRetiresAnIrrelevantPrefetch()
    {
        using var server = new PgsServer();
        using var client = CreateClient(server);
        var reporter = client.Playback.CreateProgressReporter(new Installation(),new InMemoryPlaybackJournal(),"login");
        using var player = new PlayerPage(client,Start(),Plan(),new Installation(),reporter,Session(8));
        player.BeginPgs(); await player.WaitPgsAsync();
        var decoding = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var disposed = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var resume = new ManualResetEventSlim();
        PgsSubtitleWindow.BeforeDecode = range =>
        {
            decoding.TrySetResult();
            Assert.True(resume.Wait(TimeSpan.FromSeconds(10)));
        };
        PgsSubtitleWindow.Disposed = range => disposed.TrySetResult();
        try
        {
            player.Session.Position = TimeSpan.FromSeconds(113); player.TickPgs(); // Source 1605.
            await decoding.Task.WaitAsync(TimeSpan.FromSeconds(10));
            player.Session.Position = TimeSpan.FromSeconds(0); player.TickPgs(); // Source 1492.
            resume.Set();
            await disposed.Task.WaitAsync(TimeSpan.FromSeconds(10));
            Assert.Equal(new(1470,1650),player.PgsCoverage);
            Assert.Equal(new(1470,1650),Assert.Single(player.PgsCommits));
        }
        finally { resume.Set(); PgsSubtitleWindow.BeforeDecode = null; PgsSubtitleWindow.Disposed = null; }
    }

    [Fact]
    public async Task ClearingAMountCancelsItsFetchAndNextMountGetsAFreshToken()
    {
        using var server = new PgsServer();
        using var client = CreateClient(server);
        var reporter = client.Playback.CreateProgressReporter(new Installation(),new InMemoryPlaybackJournal(),"login");
        using var player = new PlayerPage(client,Start(),Plan(),new Installation(),reporter,Session(8));
        player.BeginPgs(); await player.WaitPgsAsync();
        var first = player.PgsBoundToken;
        player.ClearPgsForTest(); player.BeginPgs(); await player.WaitPgsAsync();
        Assert.NotEqual(first,player.PgsBoundToken);
        Assert.Equal(2,server.Requests.Count);
        Assert.Equal(2,player.PgsCommits.Count);
    }

    private sealed class PgsServer : IDisposable
    {
        private readonly TcpListener _listener;
        private readonly CancellationTokenSource _cts = new();
        private readonly Task _loop;

        internal Uri BaseUri { get; }
        internal ConcurrentQueue<string> Requests { get; } = new();

        internal PgsServer()
        {
            _listener = new TcpListener(IPAddress.Loopback, 0);
            _listener.Start();
            BaseUri = new Uri($"http://127.0.0.1:{((IPEndPoint)_listener.LocalEndpoint).Port}");
            _loop = Task.Run(AcceptAsync);
        }

        private async Task AcceptAsync()
        {
            while (!_cts.IsCancellationRequested)
            {
                TcpClient client;
                try { client = await _listener.AcceptTcpClientAsync(_cts.Token).ConfigureAwait(false); }
                catch (OperationCanceledException) { break; }
                catch (SocketException) { break; }
                _ = Task.Run(() => HandleAsync(client));
            }
        }

        private async Task HandleAsync(TcpClient client)
        {
            using var _ = client;
            try
            {
                using var stream = client.GetStream();
                using var reader = new StreamReader(stream, Encoding.ASCII, leaveOpen: true);
                var requestLine = await reader.ReadLineAsync(_cts.Token).ConfigureAwait(false);
                if (string.IsNullOrEmpty(requestLine)) return;
                var parts = requestLine.Split(' ');
                if (parts.Length >= 2) Requests.Enqueue(parts[1]);
                while (await reader.ReadLineAsync(_cts.Token).ConfigureAwait(false) is { Length: > 0 }) { }
                var response = Encoding.ASCII.GetBytes("HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                await stream.WriteAsync(response, _cts.Token).ConfigureAwait(false);
            }
            catch (Exception) { }
        }

        public void Dispose()
        {
            _cts.Cancel();
            _listener.Stop();
            try { _loop.Wait(TimeSpan.FromSeconds(2)); } catch (Exception) { }
            _cts.Dispose();
        }
    }
}
