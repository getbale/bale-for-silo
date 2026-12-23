using Bale.Core.Native;

namespace Bale.Core.Browse;

/// <summary>
/// model/feature/RatingSourcesStore.kt + network/api/RatingsCapabilityApi.kt: the rating sources the
/// server shows, from GET /api/v2/capabilities/ratings, read as the current profile. Sort lists offer
/// a rating sort (RT Critic, RT Audience) only while its source is shown. Empty until the first
/// answer, so a rating the server may hide is never offered early; a failed probe keeps the previous
/// answer; <see cref="Reset"/> clears it on a profile or session change and drops late answers.
/// </summary>
public sealed class RatingSourcesFeed
{
    private static readonly IReadOnlySet<string> None = new HashSet<string>();
    private readonly BaleCoreApi _native;
    private readonly object _sync = new();
    private IReadOnlySet<string> _shown = None;
    private int _generation;

    internal RatingSourcesFeed(BaleCoreApi native) => _native = native;

    public IReadOnlySet<string> Shown { get { lock (_sync) return _shown; } }

    public void Reset()
    {
        lock (_sync)
        {
            _generation++;
            _shown = None;
        }
    }

    /// <summary>Probes the capability. A failure throws and leaves the previous answer in place.</summary>
    public async Task<IReadOnlySet<string>> RefreshAsync(CancellationToken cancellationToken = default)
    {
        int generation;
        lock (_sync) generation = _generation;
        var answer = await _native.CallAsync("ratings.sources", BaleCoreApiJson.Default.ShownRatingSources, cancellationToken).ConfigureAwait(false);
        var shown = answer.Sources.ToHashSet(StringComparer.Ordinal);
        lock (_sync)
        {
            if (generation == _generation) _shown = shown;
            return _shown;
        }
    }
}
