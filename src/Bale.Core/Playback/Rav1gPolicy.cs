using System.Text.Json;
using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>One of the fork's fixed "Bale rav1g:" log lines: loaded, active, fallback, failed, output, destroyed or other.</summary>
public sealed record Rav1gLogEvent(string Kind, string Detail);

/// <summary>
/// The AV1 decoder (owner, 2026-11-26: rav1g is the default in every build, after debug builds since 2026-11-19): software
/// AV1 decodes with rav1g through the FFmpegInteropX fork's GPU provider (<c>bale_av1_decoder=1</c>, wrapper 2.1.0-bale.44)
/// wherever rav1g.dll is usable, else with dav1d on D3D11. The chain: rav1g, the fork's in-open dav1d fallback (at most
/// 1080 lines), one dav1d remount (<see cref="RemountOnDav1d"/>), then the ordinary replan or server transcode. Debug
/// builds can switch it per attempt (<c>av1-decoder</c>). Implemented in Rust (native/bale-core/src/av1_decoder.rs).
/// </summary>
public static class Rav1gPolicy
{
    /// <summary>The fork's log prefix for rav1g lines.</summary>
    public const string LogPrefix = "Bale rav1g: ";

    /// <summary>
    /// A failed rav1g mount at a known height of at most 1080 remounts once on dav1d (no server replan), like the
    /// console-downscale-declined remount. HDMI, subtitle and start-budget failures, an open that already fell
    /// back to dav1d, taller/unknown sources and any second failure take the ordinary single replan.
    /// </summary>
    public static bool RemountOnDav1d(bool rav1gRoute, bool rav1gActive, bool remounted, bool hdrOutputFailed,
        bool subtitleFailure, bool startBudget, long? sourceHeight) =>
        BaleCoreNative.Call("av1_decoder.remount_on_dav1d", writer =>
        {
            writer.WriteBoolean("rav1g_route", rav1gRoute);
            writer.WriteBoolean("rav1g_active", rav1gActive);
            writer.WriteBoolean("remounted", remounted);
            writer.WriteBoolean("hdr_output_failed", hdrOutputFailed);
            writer.WriteBoolean("subtitle_failure", subtitleFailure);
            writer.WriteBoolean("start_budget", startBudget);
            writer.Number("source_height", sourceHeight);
        }, BaleCoreJson.Default.Boolean);

    /// <summary>The fork's rav1g log line, or null for any other line.</summary>
    public static Rav1gLogEvent? ParseLog(string line) => line.StartsWith(LogPrefix, StringComparison.Ordinal)
        ? BaleCoreNative.Call("av1_decoder.parse_log", line, BaleCoreJson.Default.String, BaleCoreJson.Default.Rav1gLogEvent)
        : null;

    /// <summary>The stats/where row: which decoder the open actually used, from the engine, the guard's mark and the logs.</summary>
    /// <param name="library">Why rav1g.dll is not usable (<see cref="ConsoleRav1g.Detail"/>); null when it is.</param>
    public static string Describe(string selected, bool rav1gRoute, string? library, bool? gpuEngine, string? verdict,
        string? fallback, string? failed, string? output, bool remounted) =>
        BaleCoreNative.Call("av1_decoder.describe", writer =>
        {
            writer.WriteString("selected", selected);
            writer.WriteBoolean("rav1g_route", rav1gRoute);
            writer.Text("library", library);
            if (gpuEngine is { } gpu) writer.WriteBoolean("gpu_engine", gpu);
            else writer.WriteNull("gpu_engine");
            writer.Text("verdict", verdict);
            writer.Text("fallback", fallback);
            writer.Text("failed", failed);
            writer.Text("output", output);
            writer.WriteBoolean("remounted", remounted);
        }, BaleCoreJson.Default.String);
}
