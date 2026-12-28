using System.Text.Json;

namespace Bale.Xbox.Services;

/// <summary>
/// What this side still has of the connection to the server. When it is read and tested, and what a start makes of it, is Rust's
/// (native/bale-core/src/connection_speed.rs).
/// </summary>
internal static class ConnectionSpeedService
{
    /// <summary>The buffering-quality mode decides a start's learned_limit; a start never waits for this read.</summary>
    internal static async void ReadPlaybackSettings()
    {
        if (Session.Client is not { } client) return;
        try { await client.Settings.RefreshAsync().ConfigureAwait(false); }
        catch (Exception ex) { Log.Info($"connection speed: settings read failed ({ex.GetType().Name})"); }
    }

    /// <summary>What Rust knows of the connection is something else now.</summary>
    internal static void Follow(JsonElement known) => Session.Client?.Playback.Speed.Follow(known);
}
