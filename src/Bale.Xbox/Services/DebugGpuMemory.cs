#if DEBUG_SERVER
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;

namespace Bale.Xbox.Services;

/// <summary>Independent bale_gpu memory ABI 1. Missing exports are expected with an older DLL.</summary>
internal static partial class DebugGpuMemory
{
    [StructLayout(LayoutKind.Sequential)]
    private struct Entry
    {
        public uint Category;
        public int Count;
        public long Bytes;
        public long PeakBytes;
    }

    private static string MiB(double bytes) => (bytes / (1024 * 1024)).ToString("0.0", CultureInfo.InvariantCulture) + " MiB";

    internal static string Describe() => Describe(out _);

    internal static unsafe string Describe(out ulong? countedBytes)
    {
        countedBytes = null;
        try
        {
            if (bale_mem_abi_version() != 1) return "GPU ledger: unavailable\n";
            // A full-capacity snapshot avoids a size-query race with a newly used category.
            var entries = stackalloc Entry[64];
            var count = Math.Min(64u, bale_mem_snapshot(entries, 64));
            var builder = new StringBuilder("GPU ledger (Bale/fork-owned resources + player swap-chain estimate; system decoder/MF allocations remain uncounted):\n");
            ulong total = 0;
            for (var i = 0u; i < count; i++)
            {
                var entry = entries[i];
                total += (ulong)Math.Max(0, entry.Bytes);
                builder.Append("  ").Append(entry.Category.ToString(CultureInfo.InvariantCulture))
                    .Append(' ').Append(Name(entry.Category)).Append(": count ")
                    .Append(entry.Count.ToString(CultureInfo.InvariantCulture))
                    .Append(" · current ").Append(MiB(entry.Bytes)).Append(" · peak ").Append(MiB(entry.PeakBytes));
                var underflows = bale_mem_underflows(entry.Category);
                if (underflows != 0) builder.Append(" · underflows ").Append(underflows.ToString(CultureInfo.InvariantCulture));
                builder.Append('\n');
            }
            builder.Append("  counted total: ").Append(MiB(total)).Append('\n');
            countedBytes = total;
            // With hevcPlayback the app has ONE pool (3328 MiB on Series X): D3D textures count in AppMemoryUsage
            // and GetExtendedMemoryInfo's graphics partition reads 0 of 0 (measured 2026-11-20). So the rest is
            // app memory minus the ledger, not a graphics-only remainder.
            builder.Append("  rest of app memory = app memory minus counted total: ");
            try
            {
                var rest = (double)Windows.System.MemoryManager.AppMemoryUsage - total;
                builder.Append(MiB(Math.Max(0, rest)));
                if (rest < 0) builder.Append(" (counted parts exceed total; estimates/sample timing)");
            }
            catch (Exception)
            {
                builder.Append("unavailable");
            }
            builder.Append(" (CPU heaps, Media Foundation, driver, rav1g internals, padding, uninstrumented textures)\n");
            return builder.ToString();
        }
        catch (DllNotFoundException) { return "GPU ledger: unavailable\n"; }
        catch (EntryPointNotFoundException) { return "GPU ledger: unavailable\n"; }
        catch (BadImageFormatException) { return "GPU ledger: unavailable\n"; }
    }

    internal static bool ResetPeaks()
    {
        try
        {
            if (bale_mem_abi_version() != 1) return false;
            bale_mem_reset_peaks();
            return true;
        }
        catch (DllNotFoundException) { return false; }
        catch (EntryPointNotFoundException) { return false; }
        catch (BadImageFormatException) { return false; }
    }

    private static string Name(uint category) => category switch
    {
        1 => "bale_gpu tone map",
        2 => "bale_gpu film grain",
        3 => "bale_gpu subtitle overlay",
        4 => "bale_gpu engine target/staging",
        5 => "bale_gpu zero-copy resources (retired, unused)",
        16 => "d3d11va decoder texture array",
        17 => "stage output (tone map/downscale output)",
        18 => "dav1d upload pool + staging ring",
        19 => "rav1g output images",
        20 => "rav1g process device present",
        21 => "d3d11va copy pool / rav1g direct-copy textures",
        22 => "rav1g decoder buffers",
        32 => "Bale player swap chain (estimate)",
        _ => "reserved/unassigned",
    };

    /// <summary>One real player's output: MF hides the buffer count, so assume two buffers.</summary>
    internal sealed partial class PlayerSwapChain : IDisposable
    {
        private long _bytes;
        private bool _active;

        // Only the UI thread's (FilmPicture).
        internal void Set(uint width, uint height, uint target)
        {
            if (width == 0 || height == 0) return;
            // Engine target 1 is RGBA16F (8 B/px); BGRA8 and RGB10A2 are both 4 B/px.
            var bytesPerPixel = target == 1 ? 8L : 4L;
            var pixels = Math.Min((ulong)width * height, (ulong)(long.MaxValue / (bytesPerPixel * 2)));
            var bytes = (long)pixels * bytesPerPixel * 2;
            try
            {
                if (bale_mem_abi_version() != 1) return;
                bale_mem_account(32, bytes - _bytes, _active ? 0 : 2);
                _bytes = bytes;
                _active = true;
            }
            catch (DllNotFoundException) { }
            catch (EntryPointNotFoundException) { }
            catch (BadImageFormatException) { }
        }

        public void Dispose()
        {
            if (!_active) return;
            bale_mem_account(32, -_bytes, -2);
            _bytes = 0;
            _active = false;
        }
    }

    [DllImport("bale_gpu.dll", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern uint bale_mem_abi_version();
    [DllImport("bale_gpu.dll", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern void bale_mem_account(uint category, long deltaBytes, int deltaCount);
    [DllImport("bale_gpu.dll", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe uint bale_mem_snapshot(Entry* entries, uint capacity);
    [DllImport("bale_gpu.dll", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern void bale_mem_reset_peaks();
    [DllImport("bale_gpu.dll", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern ulong bale_mem_underflows(uint category);
}
#endif
