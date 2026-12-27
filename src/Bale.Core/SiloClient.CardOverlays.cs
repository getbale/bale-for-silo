using Bale.Core.Browse;
using Bale.Core.Native;

namespace Bale.Core;

public sealed partial class SiloClient
{
    /// <summary>
    /// Reads the acting profile's overlay choices and this server's defaults, in Rust
    /// (native/bale-core/src/settings_calls/card_overlays.rs). This client never writes either.
    /// </summary>
    public async Task<CardOverlayPreferences> ReadCardOverlaysAsync(CancellationToken cancellation = default)
    {
        var scope = ProfileId is { } profile ? CaptureProfileScope(profile) : null;
        var read = await _native.CallAsync("settings.card_overlays", BaleCoreJson.Default.CardOverlayPreferencesDto, cancellation,
            arguments => arguments.WriteBoolean("has_profile", scope is not null), scope).ConfigureAwait(false);
        scope?.CheckCurrent();
        return CardOverlayPreferences.Of(read);
    }

#if DEBUG_SERVER
    /// <summary>The choices that the pages draw their cards with; null: not read yet.</summary>
    public async Task<CardOverlayPreferences?> ShownCardOverlaysAsync() =>
        await _native.CallAsync("look.known", BaleCoreJson.Default.CardOverlayPreferencesDto, CancellationToken.None).ConfigureAwait(false) is { } shown
            ? CardOverlayPreferences.Of(shown) : null;
#endif
}
