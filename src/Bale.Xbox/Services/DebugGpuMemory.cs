#if DEBUG_SERVER
using System.Runtime.InteropServices;

namespace Bale.Xbox.Services;

/// <summary>What the player adds to bale_gpu's count of graphics memory (its memory ABI 1), which the debug server's <c>mem</c> in Rust reads.</summary>
internal static partial class DebugGpuMemory
{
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
}
#endif
