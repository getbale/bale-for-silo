using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// Tells the server where the viewer's plays are and where they ended, one thing after the other. The journal, the reports'
/// numbers and what is sent again are in Rust (native/bale-core/src/player_session/reporter.rs). There is one for a viewer
/// at a time.
/// </summary>
public sealed class PlaybackProgressReporter : IDisposable
{
    private readonly BaleCoreApi.Player _player;

    /// <param name="player">The viewer's, without a journal so far.</param>
    /// <param name="journal">The journal's file; null keeps it in memory only.</param>
    internal PlaybackProgressReporter(BaleCoreApi.Player player, PlaybackRequestScope scope, string origin, string loginId, string installationId,
        string? journal)
    {
        _player = player;
        player.OpenJournal(json =>
        {
            json.WriteStartObject("journal_of");
            json.WriteString("origin", origin);
            json.WriteString("login_id", loginId);
            json.WriteString("account_id", scope.AccountId);
            json.WriteString("profile_id", scope.ProfileId);
            json.WriteString("installation_id", installationId);
            json.WriteEndObject();
            if (journal is not null) json.WriteString("path", journal);
        });
    }

    /// <summary>Call once after a successful start decision, before giving the session to a player.</summary>
    public Task AttachSessionAsync(string sessionId, double startPosition = 0, bool isPaused = false, CancellationToken cancellationToken = default) =>
        TellAsync("attach", sessionId, startPosition, isPaused, cancellationToken);

    /// <summary>
    /// Where the play is. The next report carries it, and the journal every ten seconds of film and at every pause.
    /// </summary>
    public Task RecordPositionAsync(string sessionId, double position, bool isPaused, CancellationToken cancellationToken = default) =>
        TellAsync("place", sessionId, position, isPaused, cancellationToken);

    /// <summary>
    /// Tells the server now, which has two seconds to take it. Of those that wait for another one's answer only the newest
    /// is sent.
    /// </summary>
    public Task ReportProgressAsync(string sessionId, double position, bool isPaused, CancellationToken cancellationToken = default) =>
        TellAsync("post", sessionId, position, isPaused, cancellationToken);

    /// <summary>
    /// Ends the session at this place. It is in the journal before it is sent, and is sent again after the app's next start
    /// if the server doesn't answer now.
    /// </summary>
    public Task StopAsync(string sessionId, double finalPosition, bool isPaused, CancellationToken cancellationToken = default) =>
        TellAsync("stop", sessionId, finalPosition, isPaused, cancellationToken);

    /// <summary>The server lost this session (<see cref="PlaybackSessionLoss"/>): there is nothing left to tell it.</summary>
    public Task AbandonLostSessionAsync(string sessionId, CancellationToken cancellationToken = default) =>
        _player.AskAsync(json =>
        {
            json.WriteString("ask", "abandon");
            json.WriteString("session", sessionId);
        }, BaleCoreApiJson.Default.JsonElement, cancellationToken);

    /// <summary>Sends the stops that are left from before. Sessions that play are left alone.</summary>
    /// <returns>How many it settled.</returns>
    public Task<int> ReplayAsync(CancellationToken cancellationToken = default) =>
        _player.AskAsync(json => json.WriteString("ask", "replay"), BaleCoreApiJson.Default.Int32, cancellationToken);

    /// <summary>
    /// Reports the play every ten seconds, paused or not, until it is cancelled or the server ended the session for good.
    /// The player then leaves with the notice, renews nothing and starts nothing.
    /// </summary>
    public async Task<PlaybackServerEnd> RunAsync(string sessionId, CancellationToken cancellationToken) =>
        (await WatchAsync(sessionId, renews: false, cancellationToken).ConfigureAwait(false)).End!.Value;

    /// <summary>
    /// <see cref="RunAsync"/> that also returns when the server lost the session. The result's
    /// <see cref="PlaybackHeartbeatExit.End"/> is null then.
    /// </summary>
    public Task<PlaybackHeartbeatExit> RunUntilEndedOrLostAsync(string sessionId, CancellationToken cancellationToken) =>
        WatchAsync(sessionId, renews: true, cancellationToken);

    private async Task<PlaybackHeartbeatExit> WatchAsync(string sessionId, bool renews, CancellationToken cancellationToken)
    {
        var answer = await _player.AskAsync(json =>
        {
            json.WriteString("ask", "watch");
            json.WriteString("session", sessionId);
            json.WriteBoolean("renews", renews);
        }, BaleCoreApiJson.Default.SessionOver, cancellationToken).ConfigureAwait(false);
        return new(answer.End is { } end ? PlaybackServerEnds.Named(end) : null);
    }

    /// <summary>Asks something about the session at a place of its film.</summary>
    private async Task TellAsync(string ask, string sessionId, double position, bool isPaused, CancellationToken cancellationToken)
    {
        // JSON has no way to write them.
        if (!double.IsFinite(position)) throw new ArgumentOutOfRangeException(nameof(position));
        await _player.AskAsync(json =>
        {
            json.WriteString("ask", ask);
            json.WriteString("session", sessionId);
            json.WriteNumber("position", position);
            json.WriteBoolean("is_paused", isPaused);
        }, BaleCoreApiJson.Default.JsonElement, cancellationToken).ConfigureAwait(false);
    }

    /// <summary>Also ends the viewer's plays: the journal has one writer at a time.</summary>
    public void Dispose() => _player.Dispose();
}

/// <summary>Why the reports ended: <see cref="End"/> when the server ended the session for good, null when it lost it.</summary>
public readonly record struct PlaybackHeartbeatExit(PlaybackServerEnd? End)
{
    public bool SessionLost => End is null;
}

/// <summary>The answer to <c>watch</c> (reporter_queue.rs).</summary>
/// <param name="End">ended.rs's word for the server's reason; null for a lost session.</param>
internal sealed record SessionOver(string? End);
