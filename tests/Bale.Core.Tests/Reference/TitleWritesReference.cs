// The C# originals of what a title's page writes, before the Rust port (docs/rust-port.md, "Page data"), for differential
// tests only: DetailFeed's requests, without its cache and its line of track choices, which stay in C#.
using Bale.Core.Api;
using Bale.Core.Api.Models;

namespace Bale.Core.Tests.Reference;

internal static class TitleWritesReference
{
    public static Task ChooseAudioAsync(SiloApiClient api, string ownerId, AudioPreferenceUpdate? choice) =>
        choice is null ? api.Api.V2.AudioPrefs[ownerId].DeleteAsync() : api.Api.V2.AudioPrefs[ownerId].PutAsync(choice);

    public static Task ChooseSubtitlesAsync(SiloApiClient api, string ownerId, SubtitlePreferenceUpdate? choice) =>
        choice is null ? api.Api.V2.SubtitlePrefs[ownerId].DeleteAsync() : api.Api.V2.SubtitlePrefs[ownerId].PutAsync(choice);
}
