// The C# original, before the Rust port (docs/rust-port.md, "Page data"), for differential tests only: what
// RatingSourcesFeed read and which sources it showed.
using Bale.Core.Api;
using Bale.Core.Api.Models;

namespace Bale.Core.Tests.Reference;

internal static class RatingSourcesReference
{
    private static readonly IReadOnlySet<string> None = new HashSet<string>();

    public static async Task<IReadOnlySet<string>> ReadAsync(SiloApiClient api) =>
        ShownSources(await api.Api.V2.Capabilities.Ratings.GetAsync().ConfigureAwait(false));

    /// <summary>RatingsCapabilityApi.kt: the sources only while the capability's state is available.</summary>
    private static IReadOnlySet<string> ShownSources(RatingsCapability? capability) =>
        capability?.State == RatingsCapability_state.Available
            ? (capability.Sources ?? []).Select(source => source.Source).OfType<string>().Where(source => source.Length > 0).ToHashSet(StringComparer.Ordinal)
            : None;
}
