// The C# originals of what a title's page writes, before the Rust port (docs/rust-port.md, "Page data"), for differential
// tests only: DetailFeed's requests, without its cache and its line of track choices, which stay in C#.
using Bale.Core.Api;
using Bale.Core.Api.Models;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests.Reference;

internal static class TitleWritesReference
{
    public static Task SetWatchlistAsync(SiloApiClient api, string contentId, bool on) =>
        on ? api.Api.V2.Watchlist[contentId].PutAsync() : api.Api.V2.Watchlist[contentId].DeleteAsync();

    public static async Task<bool> IsFavoriteAsync(SiloApiClient api, string contentId)
    {
        try
        {
            return await api.Api.V2.Favorites[contentId].GetAsync().ConfigureAwait(false) is not null;
        }
        catch (ApiException ex) when (ex.ResponseStatusCode == 404)
        {
            return false;
        }
    }

    public static Task SetFavoriteAsync(SiloApiClient api, string contentId, bool on) =>
        on ? api.Api.V2.Favorites[contentId].PutAsync() : api.Api.V2.Favorites[contentId].DeleteAsync();

    public static Task SetPlayedAsync(SiloApiClient api, string contentId, bool on) =>
        on ? api.Api.V2.Watched[contentId].PostAsync() : api.Api.V2.Watched[contentId].DeleteAsync();

    public static Task ChooseAudioAsync(SiloApiClient api, string ownerId, AudioPreferenceUpdate? choice) =>
        choice is null ? api.Api.V2.AudioPrefs[ownerId].DeleteAsync() : api.Api.V2.AudioPrefs[ownerId].PutAsync(choice);

    public static Task ChooseSubtitlesAsync(SiloApiClient api, string ownerId, SubtitlePreferenceUpdate? choice) =>
        choice is null ? api.Api.V2.SubtitlePrefs[ownerId].DeleteAsync() : api.Api.V2.SubtitlePrefs[ownerId].PutAsync(choice);
}
