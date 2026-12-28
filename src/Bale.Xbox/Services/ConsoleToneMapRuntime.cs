using Bale.Core.Native;

namespace Bale.Xbox.Services;

/// <summary>What the console's tone map (bale_gpu.dll) can do, asked once per process (native/bale-native/src/console/stage.rs).</summary>
internal static class ConsoleToneMapRuntime
{
    private static readonly Lazy<ConsoleStage> Stage = new(() => ConsoleFacts.Read("stage", ConsoleAnswer.Stage)!);

    internal static bool IsAvailable => Stage.Value.IsAvailable;

    /// <summary>The stage writes 10-bit SDR.</summary>
    internal static bool SupportsP010 => Stage.Value.P010;

    /// <summary>Area downscale to a smaller output.</summary>
    internal static bool SupportsDownscale => Stage.Value.Downscale;

    /// <summary>The SDR scale-only stage, including 8-bit sources.</summary>
    internal static bool SupportsSdrDownscale => Stage.Value.SdrDownscale;

    /// <summary>
    /// The stage's NV12 output is ordered-dithered, so 8-bit stage output may be requested on an 8-bit SDR display (engine_output.rs,
    /// bale_tonemap_output_depth=8).
    /// </summary>
    internal static bool SupportsDitheredNv12 => Stage.Value.DitheredNv12;
}
