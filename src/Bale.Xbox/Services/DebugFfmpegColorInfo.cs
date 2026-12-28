#if DEBUG_SERVER
using System.Globalization;

namespace Bale.Xbox.Services;

internal static class DebugFfmpegColorInfo
{
    internal const string MinimumWrapperVersion = "2.1.0-bale.26";

    // Earlier wrappers reject unknown bale_* keys rather than passing them to FFmpeg.
    internal static bool Supported(string version)
    {
        const string prefix = "2.1.0-bale.";
        return version.StartsWith(prefix, StringComparison.Ordinal)
            && int.TryParse(version.AsSpan(prefix.Length), NumberStyles.None, CultureInfo.InvariantCulture, out var revision)
            && revision >= 26;
    }

    internal static string Name(bool? colorInfo) => colorInfo is { } enabled ? enabled ? "on" : "off" : "default";

    internal static string? ValidationError(DebugFfmpegInputTuning tuning, string version)
        => tuning.ColorInfo is not null && !Supported(version)
            ? "colorinfo requires FFmpegInteropX wrapper 2.1.0-bale.26 or later; this package rejects unknown bale_* keys. No tuning changed."
            : null;
}
#endif
