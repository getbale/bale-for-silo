#if DEBUG_SERVER
using System.Runtime.InteropServices;

namespace Bale.Xbox.Services;

/// <summary>
/// huitzil_packet_source.dll, an optional library that reads HLS into packets. No build packages it: without the file nothing
/// is loaded and HLS plays through Bale's own reader. It is loaded on first use, with the packet-source switch on, and
/// never freed: its worker threads and packets can outlive the player that opened them.
/// </summary>
internal static class PacketSourceLibrary
{
    internal const string FileName = "huitzil_packet_source.dll";
    private const uint Version = 1;

    private static readonly Lazy<(nint Api, string Detail)> Loaded = new(Load);

    /// <summary>The library's function table, or 0 when it is absent or unusable. The first call loads the library.</summary>
    internal static nint Api => Loaded.Value.Api;

    /// <summary>Why <see cref="Api"/> is or isn't usable, for the log and the debug server.</summary>
    internal static string Detail => Loaded.Value.Detail;

    // Pointer-only signature for DisableRuntimeMarshalling; LoadPackagedLibrary as Rav1gLibrary.
    [DllImport("api-ms-win-core-libraryloader-l2-1-0.dll", ExactSpelling = true)]
    private static extern unsafe nint LoadPackagedLibrary(char* libraryName, uint reserved);

    private static (nint Api, string Detail) Load()
    {
        (nint Api, string Detail) result;
        try { result = LoadTable(); }
        catch (Exception ex) { result = (0, $"check failed ({ex.GetType().Name})"); }
        Log.Info($"player: {FileName} {result.Detail}");
        return result;
    }

    private static unsafe (nint Api, string Detail) LoadTable()
    {
        if (!File.Exists(Path.Combine(Windows.ApplicationModel.Package.Current.InstalledLocation.Path, FileName)))
            return (0, "not packaged");
        nint module;
        int error;
        fixed (char* name = FileName)
        {
            module = LoadPackagedLibrary(name, 0);
            // No SetLastError with DisableRuntimeMarshalling (CA1420): read the thread's OS error right after the call.
            error = module == 0 ? Marshal.GetLastSystemError() : 0;
        }
        if (module == 0) return (0, $"failed to load (error {error})");
        if (!NativeLibrary.TryGetExport(module, "huitzil_packet_source_get_api", out var export))
            return (0, "has no huitzil_packet_source_get_api");
        var api = ((delegate* unmanaged[Cdecl]<uint, nint>)export)(Version);
        return api == 0 ? (0, $"does not support version {Version}") : (api, $"version {Version} ready");
    }
}
#endif
