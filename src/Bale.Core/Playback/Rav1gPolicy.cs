using System.Text.Json;
using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>One of the fork's fixed "Bale rav1g:" log lines: loaded, active, fallback, failed, output, destroyed or other.</summary>
public sealed record Rav1gLogEvent(string Kind, string Detail);

/// <summary>Whether rav1g.dll is usable (the fork will load it) and fixed words saying why or why not.</summary>
public sealed record Rav1gLibraryStatus(bool Usable, string Detail);

/// <summary>
/// The AV1 decoder (owner, 2026-11-26: rav1g is the default in every build, after debug builds since 2026-11-19): software
/// AV1 decodes with rav1g through the FFmpegInteropX fork's GPU provider (<c>bale_av1_decoder=1</c>, wrapper 2.1.0-bale.44)
/// wherever rav1g.dll is usable, else with dav1d on D3D11. The chain: rav1g, the fork's in-open dav1d fallback (at most
/// 1080 lines), one dav1d remount (<see cref="RemountOnDav1d"/>), then the ordinary replan or server transcode. Debug
/// builds can switch it per attempt (<c>av1-decoder</c>). Implemented in Rust (native/bale-core/src/av1_decoder.rs).
/// </summary>
public static class Rav1gPolicy
{
    /// <summary>The exports the fork resolves from rav1g.dll (BaleRav1gExports; scripts/rav1g-common.ps1).</summary>
    public static IReadOnlyList<string> LibraryExports { get; } = Array.AsReadOnly(BaleCoreNative.Call(
        "av1_decoder.library_exports", (string?)null, BaleCoreJson.Default.String, BaleCoreJson.Default.StringArray));

    /// <summary>The rav1g interface version the pinned wrapper is written against (scripts/rav1g.json abi_version).</summary>
    public static uint LibraryAbiVersion { get; } = BaleCoreNative.Call(
        "av1_decoder.library_abi_version", (string?)null, BaleCoreJson.Default.String, BaleCoreJson.Default.UInt32);

    /// <summary>
    /// Whether rav1g.dll is usable, as the fork's loader will judge it: packaged, loaded, every export of
    /// <see cref="LibraryExports"/>, interface <see cref="LibraryAbiVersion"/>. Not usable keeps AV1 on dav1d at 1080p60.
    /// </summary>
    public static Rav1gLibraryStatus Library(bool present, bool loaded, string? missingExport, uint? abiVersion) =>
        BaleCoreNative.Call("av1_decoder.library_status", writer =>
        {
            writer.WriteBoolean("present", present);
            writer.WriteBoolean("loaded", loaded);
            writer.Text("missing_export", missingExport);
            if (abiVersion is { } abi) writer.WriteNumber("abi_version", abi);
            else writer.WriteNull("abi_version");
        }, BaleCoreJson.Default.Rav1gLibraryStatus);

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

    /// <summary>Whether the pinned wrapper exports <c>bale_rav1g_prewarm</c> from FFmpegInteropX.dll (2.1.0-bale.48+).</summary>
    public static bool PrewarmSupported(string wrapperVersion) =>
        BaleCoreNative.Call("av1_decoder.prewarm_supported", wrapperVersion, BaleCoreJson.Default.String, BaleCoreJson.Default.Boolean);

    /// <summary>Whether the pinned wrapper exports <c>bale_rav1g_prewarm_prepare</c> (2.1.0-bale.86+, rav1g interface 4).</summary>
    public static bool PrewarmPrepareSupported(string wrapperVersion) =>
        BaleCoreNative.Call("av1_decoder.prewarm_prepare_supported", wrapperVersion, BaleCoreJson.Default.String, BaleCoreJson.Default.Boolean);

    /// <summary>
    /// rav1g's <c>prepare</c> bits for the prewarm (rav1g.h <c>RAV1G_PREPARE_*</c>): only the pipeline states this file's
    /// playback will use (its bit depth, and the display pass of its transfer when the pass runs), or null to prepare every
    /// state (unknown bit depth, not exactly one video track). A stream that needs more compiles it at its decoder's creation.
    /// </summary>
    /// <param name="displayWidth">The current display mode's raw width; 0 when unknown.</param>
    /// <param name="sdrDisplay">The display is known SDR (the route's tone map; rav1g's display pass maps PQ/HLG).</param>
    public static uint? PrewarmPrepare(TitleFiles files, string? fileId, int displayWidth, int displayHeight, bool sdrDisplay) =>
        files.Ask("av1_decoder.prewarm_prepare", writer =>
        {
            writer.Text("file", fileId);
            writer.WriteNumber("display_width", displayWidth);
            writer.WriteNumber("display_height", displayHeight);
            writer.WriteBoolean("sdr_display", sdrDisplay);
        }, BaleCoreJson.Default.NullableUInt32);

    /// <summary>The log words for <c>bale_rav1g_prewarm</c>'s return: 0 started, 1 already started, -1 failed.</summary>
    public static string PrewarmResult(int code) =>
        BaleCoreNative.Call("av1_decoder.prewarm_result", code, BaleCoreJson.Default.Int32, BaleCoreJson.Default.String);

    /// <summary>
    /// Whether the Detail page's selected or Auto version will play on rav1g, so the page starts rav1g's prewarm (owner,
    /// 2026-11-26), decided as a playback's claims and route would be: the decoder is rav1g, software AV1 is claimed (a
    /// measured console), rav1g.dll is usable, and the AV1 claims admit the version, so the server sends the original and
    /// its software AV1 route takes rav1g. A version they refuse (4K above the 40 Mbps soft ceiling, 8K, a profile other
    /// than Main) is transcoded and gets no prewarm.
    /// </summary>
    /// <param name="selected">The AV1 decoder: rav1g in release builds, the debug switch otherwise.</param>
    /// <param name="rav1gClaim">The claims may carry rav1g's 2160p60 entry: true in release builds; debug av1-claim 1080 passes false.</param>
    /// <param name="libraryUsable">rav1g.dll is usable (<see cref="Library"/>).</param>
    /// <param name="softwareVideo">Software video is measured on this console (DeviceIdentity).</param>
    public static bool PrewarmCandidate(string selected, bool rav1gClaim, bool libraryUsable, bool softwareVideo, TitleFiles files, string? fileId) =>
        files.Ask("av1_decoder.prewarm_candidate", writer =>
        {
            writer.WriteString("selected", selected);
            writer.WriteBoolean("rav1g_claim", rav1gClaim);
            writer.WriteBoolean("library_usable", libraryUsable);
            writer.WriteBoolean("software_video", softwareVideo);
            writer.Text("file", fileId);
        }, BaleCoreJson.Default.Boolean);

    /// <summary>
    /// rav1g's <c>prepare</c> bits for the prewarm a resting Home starts (owner, 2026-12-22), or null to start none: rav1g
    /// has to play AV1 here and Home to have an AV1 title. Without one, the Detail page still asks for its own version. Every
    /// pipeline state is prepared; the bits name those to compile first, which <paramref name="title"/> needs.
    /// </summary>
    /// <param name="title">Home's first AV1 title (<see cref="Browse.LandingRows.Av1Title"/>).</param>
    /// <param name="displayWidth">As <see cref="PrewarmPrepare"/>'s.</param>
    public static uint? PrewarmHome(string selected, bool libraryUsable, bool softwareVideo, Av1Title? title,
        int displayWidth, int displayHeight, bool sdrDisplay) =>
        BaleCoreNative.Call("av1_decoder.prewarm_home", writer =>
        {
            writer.WriteString("selected", selected);
            writer.WriteBoolean("library_usable", libraryUsable);
            writer.WriteBoolean("software_video", softwareVideo);
            writer.WritePropertyName("title");
            JsonSerializer.Serialize(writer, title, BaleCoreJson.Default.Av1Title);
            writer.WriteNumber("display_width", displayWidth);
            writer.WriteNumber("display_height", displayHeight);
            writer.WriteBoolean("sdr_display", sdrDisplay);
        }, BaleCoreJson.Default.NullableUInt32);

    /// <summary>The stats/where row: which decoder the open actually used, from the engine, the guard's mark and the logs.</summary>
    /// <param name="library">Why rav1g.dll is not usable (<see cref="Rav1gLibraryStatus.Detail"/>); null when it is.</param>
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
