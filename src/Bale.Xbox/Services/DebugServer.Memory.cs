#if DEBUG_SERVER
using System.Text.Json;

namespace Bale.Xbox.Services;

internal sealed partial class DebugServer
{
    /// <summary>What only .NET knows of its memory, as JSON for the debug server's <c>mem</c> (native/bale-native/src/debug_server/memory.rs).
    /// <paramref name="collects"/> forces a full blocking collection first and runs finalizers twice, which lets go of the WinRT wrappers
    /// that only a finalizer frees.</summary>
    private static async Task<(string Status, string Body)> ManagedMemoryAsync(bool collects)
    {
        if (collects) await Task.Run(Collect);
        var info = GC.GetGCMemoryInfo(GCKind.Any);
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteNumber("heap", GC.GetTotalMemory(false));
            json.WriteNumber("heap_size", info.HeapSizeBytes);
            json.WriteNumber("committed", info.TotalCommittedBytes);
            json.WriteNumber("fragmented", info.FragmentedBytes);
            json.WriteStartArray("collections");
            for (var generation = 0; generation < 3; generation++) json.WriteNumberValue(GC.CollectionCount(generation));
            json.WriteEndArray();
            json.WriteNumber("idle_releases", PlaybackResources.IdleReleases);
            json.WriteEndObject();
        }
        return ("200 OK", System.Text.Encoding.UTF8.GetString(stream.ToArray()));
    }

    private static void Collect()
    {
        for (var pass = 0; pass < 2; pass++)
        {
            GC.Collect(GC.MaxGeneration, GCCollectionMode.Forced, blocking: true, compacting: true);
            GC.WaitForPendingFinalizers();
        }
    }
}
#endif
