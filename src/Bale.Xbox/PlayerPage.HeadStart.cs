using System.Diagnostics;
using System.Globalization;
using Bale.Core;
using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Xbox;

/// <summary>
/// A start's first request goes out while the player still fades in (<see cref="PlaybackHeadStart"/>): what the server answers
/// depends on nothing the player does until its start.
/// </summary>
public sealed partial class PlayerPage
{
    private CancellationTokenSource? _headStart;

    /// <returns>Null when this attempt won't ask the server for a start: nobody is signed in, the player is left already, or a debug file plays.</returns>
    private PlaybackHeadStart? BeginHeadStart()
    {
        if (!_active || _leaving || _suspended || _request is not { } request) return null;
#if DEBUG_SERVER
        if (request.DebugUrl is not null) return null;
#endif
        if (Session.Client is not { IsSignedIn: true, ProfileId: not null } client) return null;
        _headStart = new CancellationTokenSource();
        return client.Playback.BeginStart(_headStart.Token);
    }

    /// <summary>The attempt is started, failed or called off. Every way out of it ends here, so that nothing is asked for it afterwards.</summary>
    private void EndHeadStart()
    {
        _headStart?.Cancel();
        _headStart?.Dispose();
        _headStart = null;
    }

    /// <summary>The viewer's session services, and the log's start line with what the start waited for until it had them.</summary>
    private static async Task<PlaybackSessionServices> PrepareStartAsync(SiloClient client, PlaybackHeadStart? headStart, TimeSpan fade)
    {
        var began = Stopwatch.GetTimestamp();
        try { return await PlaybackSessions.PrepareAsync(client, headStart); }
        finally
        {
            Log.Info(string.Create(CultureInfo.InvariantCulture,
                $"player: start | fade={fade.TotalMilliseconds:0}ms prepare={Stopwatch.GetElapsedTime(began).TotalMilliseconds:0}ms"));
        }
    }
}
