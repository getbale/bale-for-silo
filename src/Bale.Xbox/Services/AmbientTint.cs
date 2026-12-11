using System.Numerics;
using Bale.Core.Layout;
using System.Runtime.InteropServices.WindowsRuntime;
using System.Runtime.CompilerServices;
using Windows.Graphics.Imaging;
using Windows.UI;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Services;

/// <summary>
/// The page tint behind the marquee, ported from Silo's Android TV app (AmbientBackdropTint,
/// TvRootHeroBackdrop): the backdrop's average colour with its luminance pulled to 0.22, laid as a
/// diagonal wash, strongest top-right behind the art and fading toward the bottom-left.
/// </summary>
internal static partial class AmbientTint
{
    private const double TargetLuminance = 0.22;

    // Keyed by the art's stable identity (ArtworkIdentity): a re-signed URL for the same image is the same colour.
    private static readonly Dictionary<string, Color> Cache = new();
    private static CancellationTokenSource _sampling = new();
    private static readonly ConditionalWeakTable<FrameworkElement, TintResource> Samples = new();

    internal static void Apply(FrameworkElement host, Uri? image, Action<Color?> apply)
    {
        if (Samples.TryGetValue(host, out var old)) old.Dispose();
        Samples.Remove(host);
        var sample = new TintResource(host, image, apply);
        Samples.Add(host, sample);
        UiResidency.Register(host, sample);
        sample.Restore();
    }

    private sealed partial class TintResource(FrameworkElement host, Uri? image, Action<Color?> apply) : IUiResource, IDisposable
    {
        private bool _started;
        private bool _ready;
        private Color? _color;
        private int _version;
        private CancellationTokenSource? _pending;
        public UiResourceCounts Registration => new(Samples: 1);
        public UiResourceCounts Resident => new(Samples: _started && !_ready ? 1 : 0);
        public UiResourceCounts Release()
        {
            var released = Resident;
            _version++;
            _started = false;
            _pending?.Cancel();
            _pending?.Dispose();
            _pending = null;
            return released; // keep the tiny Color value, never a bitmap/decoder/pixel array
        }
        public UiResourceCounts Restore()
        {
            if (_started || UiResidency.IsSuppressed) return default;
            _started = true;
            if (_ready) apply(_color);
            else
            {
                _pending = new();
                _ = SampleAsync(++_version, _pending.Token);
            }
            return Resident;
        }
        private async Task SampleAsync(int version, CancellationToken cancellation)
        {
            try
            {
                // Cancel this host's wait without canceling another host's shared disk read/sample.
                var color = image is null ? null : await AmbientTint.SampleAsync(image).WaitAsync(cancellation);
                if (version != _version || UiResidency.IsSuppressed) return;
                _color = color;
                _ready = true;
                apply(color);
            }
            catch (OperationCanceledException) when (cancellation.IsCancellationRequested) { }
        }
        public void Dispose()
        {
            Release();
            UiResidency.Forget(host, this);
        }
    }

    internal static void ReleaseMemory()
    {
        _sampling.Cancel();
        _sampling.Dispose();
        _sampling = new();
        Cache.Clear(); // only Color values; no decoded bitmap is kept in this cache
    }

    public static async Task<Color?> SampleAsync(Uri image)
    {
        if (UiResidency.IsSuppressed) return null;
        var cancellation = _sampling.Token;
        var key = ArtworkIdentity.Of(image);
#if DEBUG_SERVER
        // "art-reuse=off" keys by the full signed URL again, as before, for a console A/B (docs/ui-memory.md).
        if (!DebugReentry.Switches.Enabled("art-reuse")) key = image.OriginalString;
#endif
        if (Cache.TryGetValue(key, out var cached))
        {
            return cached;
        }

        try
        {
#if DEBUG_SERVER
            DebugUiMemory.State.Count(DebugUiCounter.TintSample);
#endif
            // From the artwork cache: the art box shows the same image, so it's downloaded once.
            if (await Artwork.ReadAsync(image) is not { } bytes || cancellation.IsCancellationRequested)
            {
                return null;
            }

            using var stream = bytes.AsBuffer().AsStream().AsRandomAccessStream();
            var decoder = await BitmapDecoder.CreateAsync(stream).AsTask(cancellation);

            // Average a 64x36 downsample, like the Android and tvOS samplers.
            var transform = new BitmapTransform { ScaledWidth = 64, ScaledHeight = 36, InterpolationMode = BitmapInterpolationMode.Linear };
            var pixels = (await decoder.GetPixelDataAsync(BitmapPixelFormat.Bgra8, BitmapAlphaMode.Ignore, transform,
                ExifOrientationMode.IgnoreExifOrientation, ColorManagementMode.DoNotColorManage).AsTask(cancellation)).DetachPixelData();
            if (cancellation.IsCancellationRequested) return null;

            double r = 0, g = 0, b = 0;
            var count = pixels.Length / 4;
            for (var i = 0; i < pixels.Length; i += 4)
            {
                b += pixels[i];
                g += pixels[i + 1];
                r += pixels[i + 2];
            }

            var tint = Normalize(r / count / 255, g / count / 255, b / count / 255);
            Cache[key] = tint;
            return tint;
        }
        catch (OperationCanceledException) { return null; }
        catch (Exception ex)
        {
            Log.Error("Ambient tint", ex);
            return null;
        }
    }

    /// <summary>
    /// AmbientBackdropTint.kt normalizeTint: make luminance at or below 0.001 black, dim bright art to
    /// 0.22, and cap the lift of darker art with a 0.05 luminance floor. Clamp each channel to [0, 1].
    /// </summary>
    internal static Color Normalize(double r, double g, double b)
    {
        var luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        var scale = luminance switch
        {
            <= 0.001 => 0.0,
            > TargetLuminance => TargetLuminance / luminance,
            _ => Math.Max(1.0, TargetLuminance / Math.Max(luminance, 0.05)),
        };
        byte Channel(double value) => (byte)Math.Round(Math.Clamp(value * scale, 0, 1) * 255);
        return Color.FromArgb(255, Channel(r), Channel(g), Channel(b));
    }

    /// <summary>
    /// The first bitmap snaps in; later opaque washes fade in over the outgoing wash for 500 ms.
    /// The original Composition gradient covers the first decode and any failed loads.
    /// </summary>
    internal sealed partial class WashAnimation : IDisposable
    {
        private readonly Compositor _compositor;
        private readonly SpriteVisual _fallback;
        private readonly DitheredGradient _bitmap;
        private static readonly Color PageColor = LayoutV2.FromArgb(LayoutColors.PageBackground);
        private static readonly GradientBitmap.Ramp PageWash = new(Vector2.Zero, Vector2.One, [new(0, PageColor)]);
        private bool _hasRequest;
        private Color? _tint;
        private readonly CompositionLinearGradientBrush _brush;
        private readonly CubicBezierEasingFunction _easing;
        private bool _hasTint;

        public WashAnimation(FrameworkElement host)
        {
#if DEBUG_SERVER
            DebugUiMemory.State.Count(DebugUiCounter.WashCreated);
#endif
            _compositor = ElementCompositionPreview.GetElementVisual(host).Compositor;
            _easing = _compositor.CreateCubicBezierEasingFunction(new Vector2(0.42f, 0), new Vector2(0.58f, 1));
            _brush = _compositor.CreateLinearGradientBrush();
            _brush.StartPoint = new Vector2(1, 0);
            _brush.EndPoint = new Vector2(0, 1);
            (float Offset, double Alpha)[] stops =
            [
                (0.00f, 1.0), (0.12f, Lerp(1.0, 0.5, 0.18)), (0.26f, Lerp(1.0, 0.5, 0.48)), (0.45f, 0.5),
                (0.62f, Lerp(0.5, 0.18, 0.36)), (0.80f, Lerp(0.5, 0.18, 0.68)), (1.00f, 0.18),
            ];
            foreach (var (offset, alpha) in stops)
            {
                _brush.ColorStops.Add(_compositor.CreateColorGradientStop(offset,
                    Color.FromArgb((byte)Math.Round(alpha * 255), 0, 0, 0)));
            }

            _fallback = _compositor.CreateSpriteVisual();
            _fallback.RelativeSizeAdjustment = Vector2.One;
            _fallback.Brush = _brush;
            _bitmap = new DitheredGradient(host, GradientBitmap.Mode.Opaque, _fallback, _easing);
        }

        public void Show(Color? tint)
        {
            if (_hasRequest && _tint == tint) return;
            _tint = tint;
            var snap = !_hasTint || _bitmap.HasSurface;
            var first = !_hasRequest;
            _hasRequest = true;
            if (first && tint is null) return; // The page background already supplies its colour.
            _hasTint |= tint.HasValue;
            var target = tint ?? PageColor;
            var stops = new List<GradientBitmap.Stop>(_brush.ColorStops.Count);
            foreach (var stop in _brush.ColorStops)
            {
                var color = Color.FromArgb(stop.Color.A, target.R, target.G, target.B);
                stops.Add(new GradientBitmap.Stop(stop.Offset, color));
                if (snap)
                {
                    stop.StopAnimation(nameof(CompositionColorGradientStop.Color));
                    stop.Color = color;
                    continue;
                }

                var animation = _compositor.CreateColorKeyFrameAnimation();
                animation.InsertExpressionKeyFrame(0, "this.StartingValue");
                animation.InsertKeyFrame(1, color, _easing);
                animation.Duration = TimeSpan.FromMilliseconds(500);
                stop.StartAnimation(nameof(CompositionColorGradientStop.Color), animation);
                animation.Dispose();
            }
            _bitmap.Show(new GradientBitmap.Ramp(_brush.StartPoint, _brush.EndPoint, stops.ToArray()), PageWash);
        }

        public void Dispose()
        {
            _bitmap.Dispose();
            _fallback.Brush = null;
            foreach (var stop in _brush.ColorStops)
            {
                stop.Dispose();
            }

            _brush.Dispose();
            _easing.Dispose();
#if DEBUG_SERVER
            DebugUiMemory.State.Count(DebugUiCounter.WashDisposed);
#endif
        }
    }

    private static double Lerp(double from, double to, double t) => from + (to - from) * t;
}
