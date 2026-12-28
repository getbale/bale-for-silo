using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// Tells the server where a play of the tests is and where it ended, one thing after the other. The journal, the reports'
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
    /// Ends the session at this place. It is in the journal before it is sent, and is sent again after the app's next start
    /// if the server doesn't answer now.
    /// </summary>
    public Task StopAsync(string sessionId, double finalPosition, bool isPaused, CancellationToken cancellationToken = default) =>
        TellAsync("stop", sessionId, finalPosition, isPaused, cancellationToken);

    /// <summary>Reports the play every ten seconds, paused or not, until it is cancelled or the server ended the session for good.</summary>
    public Task RunAsync(string sessionId, CancellationToken cancellationToken) => _player.AskAsync(json =>
    {
        json.WriteString("ask", "watch");
        json.WriteString("session", sessionId);
        json.WriteBoolean("renews", false);
    }, BaleCoreApiJson.Default.JsonElement, cancellationToken);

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
