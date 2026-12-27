using System.Globalization;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// The first request of a start, sent before the rest of the start is known (<see cref="PlaybackClient.BeginStart"/>): what the
/// server offers this viewer (native/bale-core/src/player_session/head_start.rs). The answer counts for the viewer who asked, and
/// for 30 seconds. A read that fails is nobody's failure: the start asks again, and that answer counts.
/// </summary>
public sealed class PlaybackHeadStart
{
    private readonly BaleCoreApi.Player? _player;
    private readonly ulong _number;
    private volatile bool _calledOff;

    /// <param name="player">Who starts. Without a viewer nothing is asked.</param>
    internal PlaybackHeadStart(BaleCoreApi.Player? player)
    {
        _player = player;
        _number = player?.Begin(json => json.WriteString("ask", "head_start")) ?? 0;
    }

    /// <summary>The start won't happen: the request ends, and nothing is asked for it any more.</summary>
    public void CallOff()
    {
        _calledOff = true;
        _player?.CallOff(_number);
    }

    /// <returns>Its number if <paramref name="player"/> is the one that asked; else that one asks itself.</returns>
    /// <exception cref="OperationCanceledException">It was called off.</exception>
    internal ulong? For(BaleCoreApi.Player player)
    {
        if (_calledOff) throw new OperationCanceledException("The start was called off.");
        return player == _player ? _number : null;
    }
}

/// <summary>How long the server took for the requests of a start, for the log.</summary>
/// <param name="Capabilities">From asking what it offers to its answer. An early one's time passed while the player prepared.</param>
/// <param name="Early">That answer was the <see cref="PlaybackHeadStart"/>'s.</param>
/// <param name="Start">From asking for the start to its decision.</param>
public sealed record PlaybackStartTimes(TimeSpan Capabilities, bool Early, TimeSpan Start)
{
    public override string ToString() => string.Create(CultureInfo.InvariantCulture,
        $"capabilities={Capabilities.TotalMilliseconds:0}ms (early={(Early ? "yes" : "no")}) start={Start.TotalMilliseconds:0}ms");
}
