using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// silo-server candidate_routes_v3.go: DV7 originals are a client-executed base-layer promise.
/// Implemented in Rust (native/bale-core/src/dolby_vision7.rs).
/// </summary>
public static class DolbyVision7Policy
{
    /// <summary>
    /// Includes unexpected DV7 originals too: the native container/system-decoder path must never
    /// take one just because a server omitted its reason or changed its range wording.
    /// </summary>
    public static bool RequiresBaseLayer(PlaybackPlan plan) =>
        BaleCoreNative.Call("dolby_vision7.requires_base_layer", writer => writer.Server("plan", plan), BaleCoreJson.Default.Boolean);
}
