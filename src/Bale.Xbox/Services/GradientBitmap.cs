using System.Numerics;
using System.Runtime.InteropServices;
using Windows.Graphics.Imaging;
using Windows.Storage.Streams;
using Windows.UI;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Services;

internal static partial class GradientBitmap
{
    internal enum Mode : uint { Gradient, Opaque, Mask, RadialMask, Radial }

    [StructLayout(LayoutKind.Sequential)]
    internal readonly struct Stop(float offset, Color color)
    {
        public readonly float Offset = offset;
        public readonly float B = color.B;
        public readonly float G = color.G;
        public readonly float R = color.R;
        public readonly float A = color.A;
    }

    internal sealed record Ramp(Vector2 Start, Vector2 End, Stop[] Stops);

    /// <summary>The latest bitmap of several hosts that draw the same ramp at the same size. UI thread only.</summary>
    internal sealed class Shared
    {
        private (int Width, int Height, Ramp Ramp, LoadedImageSurface Surface)? _latest;

        internal LoadedImageSurface? Find(int width, int height, Ramp ramp) =>
            _latest is { } latest && latest.Width == width && latest.Height == height && ReferenceEquals(latest.Ramp, ramp)
                ? latest.Surface : null;

        // A host may still show the one it replaces, which then goes with that host's brush.
        internal void Keep(int width, int height, Ramp ramp, LoadedImageSurface surface) => _latest = (width, height, ramp, surface);

        /// <summary>Once every host has dropped its brush (UiResidency).</summary>
        internal void Release()
        {
            _latest?.Surface.Dispose();
            _latest = null;
        }
    }

    internal static (int Width, int Height) PixelSize(FrameworkElement host)
    {
        if (!host.IsLoaded || host.ActualWidth <= 0 || host.ActualHeight <= 0) return default;
        // Half the XAML raster in each dimension. Bound working memory even if the display
        // advertises a larger scale than the console's 1080p UI raster.
        var width = host.ActualWidth;
        var height = host.ActualHeight;
        var scale = Math.Min((host.XamlRoot?.RasterizationScale ?? 1) / 2, Math.Min(960 / width, 540 / height));
        return (Math.Min(960, (int)Math.Ceiling(width * scale)), Math.Min(540, (int)Math.Ceiling(height * scale)));
    }

    internal static async Task<LoadedImageSurface?> LoadAsync(
        int width, int height, Mode mode, Ramp top, Ramp? under, CancellationToken cancellation)
    {
        using var stream = await Task.Run(() => EncodeAsync(width, height, mode, top, under, cancellation), cancellation);
        cancellation.ThrowIfCancellationRequested();
        // Natural-size load preserves the R2 samples, independent of DPI.
        var surface = LoadedImageSurface.StartLoadFromStream(stream);
        var completion = new TaskCompletionSource<LoadedImageSourceLoadStatus>(TaskCreationOptions.RunContinuationsAsynchronously);
        void Complete(LoadedImageSurface sender, LoadedImageSourceLoadCompletedEventArgs args) => completion.TrySetResult(args.Status);
        surface.LoadCompleted += Complete;
        var ready = false;
        try
        {
            var status = await completion.Task.WaitAsync(cancellation);
            cancellation.ThrowIfCancellationRequested();
            ready = status == LoadedImageSourceLoadStatus.Success;
            if (!ready) Log.Info($"Gradient bitmap load failed ({status})");
            return ready ? surface : null;
        }
        finally
        {
            surface.LoadCompleted -= Complete;
            if (!ready) surface.Dispose();
        }
    }

    private static async Task<InMemoryRandomAccessStream> EncodeAsync(
        int width, int height, Mode mode, Ramp top, Ramp? under, CancellationToken cancellation)
    {
        var pixels = new byte[checked(width * height * 4)];
        var rendered = mode == Mode.Radial
            ? RenderRadial(width, height, top, pixels)
            : Render(width, height, mode, top, under, pixels);
        if (!rendered)
            throw new InvalidOperationException("Invalid gradient bitmap recipe.");
        cancellation.ThrowIfCancellationRequested();

        // Composition's LoadedImageSurface accepts encoded streams. The lossless PNG and its
        // scratch pixels are local to one job and are released once Composition has decoded it.
        var stream = new InMemoryRandomAccessStream();
        try
        {
            var encoder = await BitmapEncoder.CreateAsync(BitmapEncoder.PngEncoderId, stream);
            encoder.SetPixelData(BitmapPixelFormat.Bgra8, BitmapAlphaMode.Straight, (uint)width, (uint)height, 96, 96, pixels);
            await encoder.FlushAsync();
            stream.Seek(0);
            return stream;
        }
        catch
        {
            stream.Dispose();
            throw;
        }
    }

    /// <summary>
    /// An opaque elliptical gradient (Start = centre, End = radii). The native renderer draws ellipses only as alpha
    /// masks, so each colour channel is drawn as a mask and copied over: its levels are dithered like any gradient's.
    /// </summary>
    private static bool RenderRadial(int width, int height, Ramp ramp, byte[] pixels)
    {
        var mask = new byte[pixels.Length];
        for (var channel = 0; channel < 3; channel++)
        {
            var stops = Array.ConvertAll(ramp.Stops, stop => new Stop(stop.Offset, Color.FromArgb(
                (byte)(channel == 0 ? stop.B : channel == 1 ? stop.G : stop.R), 0, 0, 0)));
            if (!Render(width, height, Mode.RadialMask, ramp with { Stops = stops }, null, mask)) return false;
            for (var i = 0; i < pixels.Length; i += 4) pixels[i + channel] = mask[i + 3];
        }
        for (var i = 3; i < pixels.Length; i += 4) pixels[i] = 255;
        return true;
    }

    [StructLayout(LayoutKind.Sequential)]
    private readonly unsafe struct NativeRamp(Vector2 start, Vector2 end, Stop* stops, nuint count)
    {
        public readonly Vector2 Start = start;
        public readonly Vector2 End = end;
        public readonly Stop* Stops = stops;
        public readonly nuint Count = count;
    }

    private static unsafe bool Render(int width, int height, Mode mode, Ramp top, Ramp? under, byte[] pixels)
    {
        fixed (Stop* topStops = top.Stops, underStops = under?.Stops)
        fixed (byte* output = pixels)
        {
            var nativeTop = new NativeRamp(top.Start, top.End, topStops, (nuint)top.Stops.Length);
            var nativeUnder = under is null ? default : new NativeRamp(under.Start, under.End, underStops, (nuint)under.Stops.Length);
            return bale_ui_gradient_render((uint)width, (uint)height, mode, &nativeTop,
                under is null ? null : &nativeUnder, output, (nuint)pixels.Length) == 1;
        }
    }

    [DllImport("bale_gpu.dll", ExactSpelling = true)]
    private static extern unsafe uint bale_ui_gradient_render(uint width, uint height, Mode mode,
        NativeRamp* top, NativeRamp* under, byte* destination, nuint length);
}
