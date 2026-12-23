using System.Diagnostics;
using System.Globalization;
using Bale.Core;
using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Xbox;

/// <summary>
/// A start asks the server while the player still fades in. Its first request goes out before anything else is known
/// (<see cref="PlaybackHeadStart"/>): what the server answers depends on nothing the player does until its start. Only a mount
/// has to wait for the fade, because it needs the room the menus take.
/// </summary>
public sealed partial class PlayerPage
{
    private CancellationTokenSource? _headStart;
    /// <summary>The current start's <see cref="MakeRoomAsync"/>: neither a mount nor an error screen comes before it is through.</summary>
    private Task _room = Task.CompletedTask;

    /// <summary>
    /// Opening a film sends up to three requests at once (range_stream.rs). Each saves the time a new connection takes, two to
    /// four trips to the server and back.
    /// </summary>
    private const int WarmedConnections = 3;

    private static void WarmConnections(SiloClient client)
    {
        for (var i = 0; i < WarmedConnections; i++) RustTransport.WarmConnection(client.Server);
    }

    /// <summary>Waits until the player covers the page before it, and frees what the menus and the last play hold.</summary>
    private async Task MakeRoomAsync()
    {
        var began = Stopwatch.GetTimestamp();
        // Keep outgoing art intact during PageFrame's fade. Once the player covers it,
        // release cached UI before allocating a decoder/presenter in Xbox's shared pool.
        if (Frame is PageFrame pageFrame) await pageFrame.WhenTransitionSettledAsync();
        if (!_active || _leaving || _suspended) return;
        var fade = Stopwatch.GetElapsedTime(began);
        UiResidency.EnterPlayback();
        // A previous attempt or page may still hold its decoder memory; 4K starts on top of it can OOM.
        if (!await PlaybackMemoryRelease.Shared.WaitAsync(PlaybackMemoryRelease.StartWaitLimit))
            Log.Info("player: previous playback memory release still running");
        Log.Info(string.Create(CultureInfo.InvariantCulture,
            $"player: room | fade={fade.TotalMilliseconds:0}ms release={(Stopwatch.GetElapsedTime(began) - fade).TotalMilliseconds:0}ms"));
    }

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

    /// <summary>The viewer's session services, and the log's start line with how long they took.</summary>
    private static async Task<PlaybackSessionServices> PrepareStartAsync(SiloClient client, PlaybackHeadStart? headStart)
    {
        var began = Stopwatch.GetTimestamp();
        try { return await PlaybackSessions.PrepareAsync(client, headStart); }
        finally
        {
            Log.Info(string.Create(CultureInfo.InvariantCulture,
                $"player: start | prepare={Stopwatch.GetElapsedTime(began).TotalMilliseconds:0}ms"));
        }
    }
}
