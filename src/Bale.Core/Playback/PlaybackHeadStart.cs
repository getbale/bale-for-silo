using System.Globalization;
using Bale.Core.Connection;

namespace Bale.Core.Playback;

/// <summary>
/// The first request of a start, sent before the rest of the start is known (<see cref="PlaybackClient.BeginStart"/>): what the
/// server offers this viewer. Nothing the player does until its start changes that answer, neither the page's fade nor the last
/// play's stop or memory, so it needn't wait for them. The answer counts for the viewer who asked, and not for long. A read that
/// fails is nobody's failure: the start asks again, and that answer counts.
/// </summary>
public sealed class PlaybackHeadStart
{
    /// <summary>How long after the asking an answer still counts.</summary>
    internal static readonly TimeSpan Lifetime = TimeSpan.FromSeconds(30);

    private readonly PlaybackClient _client;
    private readonly ProfileRequestOption? _viewer;
    private readonly CancellationToken _calledOff;
    private readonly long _asked;
    private readonly Task<ServerPlaybackCapabilities?> _answer;

    /// <param name="scope">Who starts. Without a viewer nothing is asked.</param>
    internal PlaybackHeadStart(PlaybackClient client, PlaybackRequestScope? scope, CancellationToken calledOff)
    {
        _client = client;
        _viewer = scope?.Request;
        _calledOff = calledOff;
        _asked = client.Time.GetTimestamp();
        _answer = scope is null ? Task.FromResult<ServerPlaybackCapabilities?>(null) : ReadAsync(scope);
    }

    /// <summary>How long the server took to answer.</summary>
    internal TimeSpan Took { get; private set; }

    /// <summary>
    /// What the server said, if that counts for a start of <paramref name="client"/> now. An answer that is still on its way is
    /// waited for, as the start's own read would be.
    /// </summary>
    /// <returns>Null when the start has to ask itself.</returns>
    /// <exception cref="OperationCanceledException">The start was called off: nothing is asked for it anymore.</exception>
    internal async Task<ServerPlaybackCapabilities?> AnswerAsync(PlaybackClient client, CancellationToken cancellationToken)
    {
        _calledOff.ThrowIfCancellationRequested();
        if (client != _client || _viewer is not { IsCurrent: true } || client.Time.GetElapsedTime(_asked) >= Lifetime) return null;
        var answer = await _answer.WaitAsync(cancellationToken).ConfigureAwait(false);
        _calledOff.ThrowIfCancellationRequested();
        return answer;
    }

    /// <returns>Null when it failed.</returns>
    private async Task<ServerPlaybackCapabilities?> ReadAsync(PlaybackRequestScope scope)
    {
        try
        {
            var capabilities = await _client.GetCapabilitiesAsync(scope, _calledOff).ConfigureAwait(false);
            Took = _client.Time.GetElapsedTime(_asked);
            return capabilities;
        }
        catch (Exception) { return null; }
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
