using Bale.Core.Native;

namespace Bale.Xbox.Services;

/// <summary>
/// rav1g.dll, the GPU AV1 decoder, as Rust found it once per process (native/bale-native/src/console/rav1g.rs). Only a usable library
/// gets the rav1g route and its 2160p60 AV1 claim; otherwise AV1 stays on dav1d at 1080p60.
/// </summary>
internal static class Rav1gLibrary
{
    /// <summary>The package carries rav1g.dll.</summary>
    internal static bool Present => Read().IsPresent;

    /// <summary>The completed check found a usable library; false while it runs (dav1d is the safe default) or when not.</summary>
    internal static bool Usable => Read().IsUsable;

    /// <summary>The check's fixed words, for the log and the debug stats.</summary>
    internal static string Detail => Read().Detail;

    private static ConsoleRav1g Read() => ConsoleFacts.Read("rav1g", ConsoleAnswer.Rav1g)!;
}
