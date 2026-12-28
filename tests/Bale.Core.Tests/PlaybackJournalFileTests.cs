using System.Net;
using System.Text;
using System.Text.Json;
using Bale.Core.Playback;
using Bale.Core.Tests.Reference;
using static Bale.Core.Tests.PlaybackTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// The journal's file outlives an update of the app: what C# wrote is read and sent by Rust, and what Rust writes is read by
/// an older version. <see cref="FilePlaybackJournal"/> here is the C# one.
/// </summary>
public sealed class PlaybackJournalFileTests : IDisposable
{
    private readonly JournalFile _file = new();

    private static PlaybackJournalOwner Owner(Uri server) => new(server.AbsoluteUri, "login", "account", "profile", "installation");

    private PlaybackProgressReporter Reporter(SiloClient client) =>
        client.Playback.CreateProgressReporter(new Installation(), _file.Path, "login");

    /// <summary>Rust's own tests read this file and write it again (tests/journal.rs).</summary>
    [Fact]
    public async Task TheFileOfRustsTestsIsWhatTheAppWrote()
    {
        var owner = Owner(new("https://silo.example.com/"));
        await _file.Journal.WriteAsync(
        [
            new(owner, "pending")
            {
                Sequence = 7, LastPosition = new(12.5, true),
                Progress = new("installation", 6, 10, false),
                Stop = new("installation", "stop-id", 7, 12.5, true),
            },
            new(owner, "settled") { Terminal = true },
        ]);
        Assert.Equal(await File.ReadAllTextAsync(Path.Combine(AppContext.BaseDirectory, "Fixtures/playback-journal-v1.json")),
            await File.ReadAllTextAsync(_file.Path));
    }

    [Fact]
    public async Task AnOlderAppReadsWhatRustWrites()
    {
        // Every request's answer is lost, so that the journal keeps all it can.
        using var http = new HandlerServer(new Server { IsAway = true });
        using var client = Create(http);
        var (owner, reporter) = (Owner(client.Server), Reporter(client));
        await reporter.AttachSessionAsync("plays", 1.25, true);
        await reporter.AttachSessionAsync("stopped");
        await Assert.ThrowsAsync<HttpRequestException>(() => reporter.StopAsync("stopped", 17.25, true));

        var entries = await _file.Journal.ReadAsync();
        var stop = entries[1].Stop!;
        Assert.True(Guid.TryParseExact(stop.StopId, "D", out _));
        Assert.Equal(
        [
            new(owner, "plays") { LastPosition = new(1.25, true) },
            new(owner, "stopped") { Sequence = 1, LastPosition = new(17.25, true), Stop = new("installation", stop.StopId, 1, 17.25, true) },
        ], entries);

        // The older version writes the same file.
        var written = await File.ReadAllTextAsync(_file.Path);
        await _file.Journal.WriteAsync(entries);
        Assert.Equal(await File.ReadAllTextAsync(_file.Path), written);
    }

    [Theory]
    [InlineData("{incomplete", typeof(JsonException))]
    [InlineData("null", typeof(InvalidDataException))]
    public async Task ADamagedFileIsAnErrorAndStays(string text, Type error)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(_file.Path)!);
        await File.WriteAllTextAsync(_file.Path, text);
        await Assert.ThrowsAsync(error, () => _file.Journal.ReadAsync());
        using var http = new HandlerServer(new Server());
        using var client = Create(http);
        var reporter = Reporter(client);
        await Assert.ThrowsAsync(error, () => reporter.AttachSessionAsync("session"));
        Assert.Equal(text, await File.ReadAllTextAsync(_file.Path));
    }

    [Fact]
    public async Task AFileThatCannotBeWrittenIsAnIOException()
    {
        // A folder is in its place.
        Directory.CreateDirectory(Path.Combine(_file.Path, "in the way"));
        using var http = new HandlerServer(new Server());
        using var client = Create(http);
        await Assert.ThrowsAsync<IOException>(() => Reporter(client).AttachSessionAsync("session"));
    }

    public void Dispose() => _file.Dispose();

    private sealed class Server : HttpMessageHandler
    {
        public bool IsAway { get; init; }
        public List<(string Path, string Body)> Stops { get; } = [];

        protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            if (IsAway) throw new HttpRequestException("away");
            var answer = Capabilities;
            if (request.Method == HttpMethod.Delete)
            {
                var body = await request.Content!.ReadAsStringAsync(cancellationToken);
                Stops.Add((request.RequestUri!.AbsolutePath, body));
                using var stop = JsonDocument.Parse(body);
                answer = $$"""{"outcome":"stopped","stop_id":{{stop.RootElement.GetProperty("stop_id").GetRawText()}}}""";
            }
            return new(HttpStatusCode.OK) { Content = new StringContent(answer, Encoding.UTF8, "application/json") };
        }
    }
}
