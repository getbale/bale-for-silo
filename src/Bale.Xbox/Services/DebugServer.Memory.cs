#if DEBUG_SERVER
using System.Globalization;
using System.Text;
using Windows.System;

namespace Bale.Xbox.Services;

internal sealed partial class DebugServer
{
    // Splits app memory into the managed GC heap and everything else (native decoders, MF, WinRT, Composition),
    // so a growing process commit can be attributed. gc=1 first forces a full blocking collection and runs
    // finalizers twice, which releases WinRT/COM wrappers that only finalization frees.
    private static async Task<(string Status, string Body)> MemoryAsync(bool collect)
    {
        var builder = new StringBuilder();
        if (collect)
        {
            // Off the UI thread: finalizers can take a while; the debug server is already on a worker.
            await Task.Run(() =>
            {
                GC.Collect(GC.MaxGeneration, GCCollectionMode.Forced, blocking: true, compacting: true);
                GC.WaitForPendingFinalizers();
                GC.Collect(GC.MaxGeneration, GCCollectionMode.Forced, blocking: true, compacting: true);
                GC.WaitForPendingFinalizers();
            });
            builder.Append("Forced full GC + finalizers\n");
        }

        var info = GC.GetGCMemoryInfo(GCKind.Any);
        static string MiB(long bytes) => (bytes / (1024.0 * 1024.0)).ToString("0.0", CultureInfo.InvariantCulture) + " MiB";
        builder.Append("Managed heap: ").Append(MiB(GC.GetTotalMemory(false)))
            .Append(" · GC heap size ").Append(MiB(info.HeapSizeBytes))
            .Append(" · GC committed ").Append(MiB(info.TotalCommittedBytes))
            .Append(" · fragmented ").Append(MiB(info.FragmentedBytes)).Append('\n');
        builder.Append("Collections: gen0=").Append(GC.CollectionCount(0))
            .Append(" gen1=").Append(GC.CollectionCount(1))
            .Append(" gen2=").Append(GC.CollectionCount(2)).Append('\n');
        ulong? total = null;
        try
        {
            var usage = MemoryManager.AppMemoryUsage;
            total = usage;
            var limit = MemoryManager.AppMemoryUsageLimit;
            // "of" is AppMemoryUsageLimit, "level" AppMemoryUsageLevel (Low/Medium/High/OverLimit). non-GC includes held pressure.
            builder.Append("App memory: ").Append(MiB((long)usage))
                .Append(" of ").Append(MiB((long)limit))
                .Append(" · non-GC ").Append(MiB(Math.Max(0, (long)usage - info.TotalCommittedBytes)))
                .Append(" · level ").Append(DebugMemoryPressure.Level(MemoryManager.AppMemoryUsageLevel)).Append('\n');
            builder.Append("Memory pressure: ").Append(DebugMemoryPressure.Describe(usage, limit)).Append('\n');
        }
        catch (Exception ex)
        {
            builder.Append("App memory: unavailable (0x").Append(ex.HResult.ToString("X8", CultureInfo.InvariantCulture)).Append(")\n");
        }
        builder.Append("Memory events: ").Append(DebugMemoryPressure.DescribeEvents()).Append('\n');
        var devices = DebugToneMapChurn.DeviceReleases();
        builder.Append("D3D11 devices: watched ").Append(devices.Watched.ToString(CultureInfo.InvariantCulture))
            .Append(" destroyed ").Append(devices.Released.ToString(CultureInfo.InvariantCulture))
            .Append(" alive ").Append((devices.Watched - devices.Released).ToString(CultureInfo.InvariantCulture)).Append('\n');
        builder.Append("Handles: ").Append(DebugProcessCpu.HandleCount()?.ToString(CultureInfo.InvariantCulture) ?? "unavailable").Append('\n');
        // Xbox-only budget split (hevc-xbox GetExtendedMemoryInfo): general heap vs graphics partition.
        builder.Append("Xbox memory: ").Append(DebugXboxMemory.Describe()).Append('\n');
        builder.Append("Playback resources: ").Append(PlaybackResources.Describe()).Append('\n');
        builder.Append("UI residency: ").Append(UiResidency.Describe()).Append('\n');
        builder.Append("UI lifetime: ").Append(DebugUiMemory.State.Describe())
            .Append("; rav1g-prewarm=").Append(Rav1gPrewarm.Requested ? "requested" : "not-requested").Append('\n');
        builder.Append("UI activity: ").Append(DebugUiMemory.State.DescribeActivity()).Append('\n');
        builder.Append("Reentry: ").Append(NoReentry).Append('\n');
        var ledger = DebugGpuMemory.Describe(out var videoBytes);
        var coreBytes = DebugRustMemory.CoreBytes();
        var gpuBytes = DebugRustMemory.GpuBytes();
        var ffmpegBytes = DebugRustMemory.FfmpegBytes();
        builder.Append(DebugMemorySplit.Describe(total, videoBytes, coreBytes, gpuBytes,
            rav1g: null, managed: (ulong)Math.Max(0, info.TotalCommittedBytes), artwork: UiResidency.EstimatedArtworkBytes,
            ffmpeg: ffmpegBytes)).Append('\n');
        builder.Append(DebugRustMemory.Describe(coreBytes, gpuBytes, rav1g: null)).Append('\n');
        builder.Append(ledger);
        return ("200 OK", builder.ToString());
    }

    // `mem pressure` (DebugMemoryPressure, docs/ui-memory.md "Memory pressure"). GET reads what is held. A cpu/gpu POST
    // runs on a dedicated worker, so touching up to 4 GiB of pages never holds the UI thread or the pool, and shares the
    // media-probe gate, so it never overlaps memprobe or a playtest. Release needs no gate: it stops an allocation in flight.
    private static async Task<(string Status, string Body)> MemoryPressureAsync(string method, IReadOnlyDictionary<string, string> query)
    {
        if (method == "GET")
            return query.Count == 0 ? ("200 OK", DebugMemoryPressure.Status()) : ("400 Bad Request", DebugMemoryPressureRequest.Usage);
        if (!DebugMemoryPressureRequest.TryParse(query, out var request))
            return ("400 Bad Request", DebugMemoryPressureRequest.Usage);
        if (request.Kind == DebugMemoryPressureKind.Release)
            return ("200 OK", DebugMemoryPressure.Release("request"));
        if (Interlocked.CompareExchange(ref _playtestBusy, 1, 0) != 0)
            return ("409 Conflict", "a probe or another pressure request is running\n");
        try
        {
            return await Task.Factory.StartNew(() => DebugMemoryPressure.Allocate(request),
                CancellationToken.None, TaskCreationOptions.LongRunning, TaskScheduler.Default);
        }
        finally { Interlocked.Exchange(ref _playtestBusy, 0); }
    }
}
#endif
