using System.Numerics;
using System.Runtime.InteropServices.WindowsRuntime;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.Graphics.Imaging;
using Windows.UI;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Imaging;

namespace Bale.Xbox.Controls;

/// <summary>Logo and portrait artwork fallbacks, realized only for cards that use them.</summary>
public sealed partial class WideCardArt : UserControl
{
    public static readonly DependencyProperty PosterUrlProperty = DependencyProperty.RegisterAttached(
        "PosterUrl", typeof(Uri), typeof(WideCardArt), new PropertyMetadata(null, OnArtworkChanged));
    public static readonly DependencyProperty LogoUrlProperty = DependencyProperty.RegisterAttached(
        "LogoUrl", typeof(Uri), typeof(WideCardArt), new PropertyMetadata(null, OnArtworkChanged));

    public static readonly DependencyProperty WideUrlProperty = DependencyProperty.RegisterAttached(
        "WideUrl", typeof(Uri), typeof(WideCardArt), new PropertyMetadata(null, OnArtworkChanged));

    public static readonly DependencyProperty LogoOnlyProperty = DependencyProperty.RegisterAttached(
        "LogoOnly", typeof(bool), typeof(WideCardArt), new PropertyMetadata(false, OnArtworkChanged));

    public static bool GetLogoOnly(Grid surface) => (bool)surface.GetValue(LogoOnlyProperty);
    public static void SetLogoOnly(Grid surface, bool value) => surface.SetValue(LogoOnlyProperty, value);
    public static Uri? GetWideUrl(Grid surface) => (Uri?)surface.GetValue(WideUrlProperty);
    public static void SetWideUrl(Grid surface, Uri? value) => surface.SetValue(WideUrlProperty, value);
    public static Uri? GetPosterUrl(Grid surface) => (Uri?)surface.GetValue(PosterUrlProperty);
    public static void SetPosterUrl(Grid surface, Uri? value) => surface.SetValue(PosterUrlProperty, value);
    public static Uri? GetLogoUrl(Grid surface) => (Uri?)surface.GetValue(LogoUrlProperty);
    public static void SetLogoUrl(Grid surface, Uri? value) => surface.SetValue(LogoUrlProperty, value);

    private static void OnArtworkChanged(DependencyObject sender, DependencyPropertyChangedEventArgs args)
    {
        if (sender is not Grid surface) return;
        var view = surface.Children.OfType<WideCardArt>().FirstOrDefault();
        var poster = GetPosterUrl(surface);
        var logo = GetLogoUrl(surface);
        var wide = GetWideUrl(surface);
        var logoOnly = GetLogoOnly(surface);
        // A logo-only card with wide art and no logo: the wide art alone, blurred and dimmed (title art off).
        if (logo is null && (poster is null || logoOnly) && !(logoOnly && wide is not null))
        {
            if (view is not null) surface.Children.Remove(view);
            return;
        }

        if (view is null)
        {
            // Draw below the existing card overlays. The shared template's bitmap is empty.
            surface.Children.Insert(0, new WideCardArt { _url = poster, _logoUrl = logo, _wideUrl = wide, _logoOnly = logoOnly });
        }
        else
        {
            view._url = poster;
            view._logoUrl = logo;
            view._wideUrl = wide;
            view._logoOnly = logoOnly;
            view.Refresh();
        }
    }

    // Limit concurrent decodes on Xbox's four shared cores. Only realized cards hold decoded images.
    private static readonly SemaphoreSlim DecodeSlots = new(2);
    private readonly ColumnDefinition _center = new();
    private readonly Image _left = new() { Stretch = Stretch.Fill };
    private readonly Image _poster = new() { Stretch = Stretch.Uniform };
    private readonly Image _right = new() { Stretch = Stretch.Fill };
    private readonly Image _cover = new() { Stretch = Stretch.Fill };
    private readonly Image _logo = new() { Stretch = Stretch.Uniform };
    private readonly Grid _logoShadowHost = new();
    private readonly Grid _logoBox = new()
    {
        HorizontalAlignment = HorizontalAlignment.Center,
        VerticalAlignment = VerticalAlignment.Center,
    };
    private SpriteVisual? _shadowVisual;
    private DropShadow? _shadow;
    private Uri? _url;
    private Uri? _logoUrl;
    private Uri? _wideUrl;
    private CancellationTokenSource? _request;
    private bool _loaded;
    private bool _logoOnly;

    public WideCardArt()
    {
        HorizontalContentAlignment = HorizontalAlignment.Stretch;
        VerticalContentAlignment = VerticalAlignment.Stretch;
        IsHitTestVisible = false;
        IsTabStop = false;
        var grid = new Grid();
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(_center);
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        Grid.SetColumn(_poster, 1);
        Grid.SetColumn(_right, 2);
        grid.Children.Add(_left);
        grid.Children.Add(_poster);
        grid.Children.Add(_right);
        _logoBox.Children.Add(_logoShadowHost);
        _logoBox.Children.Add(_logo);
        var surface = new Grid();
        surface.Children.Add(grid);
        surface.Children.Add(_cover);
        surface.Children.Add(_logoBox);
        Content = surface;

        Loaded += (_, _) =>
        {
            _loaded = true;
            Refresh();
        };
        Unloaded += (_, _) =>
        {
            _loaded = false;
            Refresh();
        };
        SizeChanged += (_, _) => Refresh();
    }

    private void Refresh()
    {
        _request?.Cancel();
        _request = null;
        ClearShadow();
        ClearSource(_left);
        ClearSource(_poster);
        ClearSource(_right);
        ClearSource(_cover);
        ClearSource(_logo);
        if (!_loaded || (_url is null && _logoUrl is null && !(_logoOnly && _wideUrl is not null)) || ActualWidth <= 0 || ActualHeight <= 0) return;

        var request = new CancellationTokenSource();
        _request = request;
        _ = LoadAsync(_url, _logoUrl, _wideUrl, _logoOnly, ActualWidth, ActualHeight, XamlRoot?.RasterizationScale ?? 1, request);
    }

    private void AttachShadow()
    {
        var mask = _logo.GetAlphaMask();
        if (mask is null) return;
        var compositor = ElementCompositionPreview.GetElementVisual(_logoShadowHost).Compositor;
        _shadow = compositor.CreateDropShadow();
        _shadow.Color = Colors.Black;
        _shadow.Opacity = (float)LayoutTokens.CalendarLogoShadowOpacity;
        _shadow.BlurRadius = (float)LayoutV2.Tokens.CalendarLogoShadowBlur;
        _shadow.Mask = mask;
        _shadowVisual = compositor.CreateSpriteVisual();
        _shadowVisual.RelativeSizeAdjustment = Vector2.One;
        _shadowVisual.Shadow = _shadow;
        ElementCompositionPreview.SetElementChildVisual(_logoShadowHost, _shadowVisual);
    }

    private void ClearShadow()
    {
        if (_shadowVisual is null || _shadow is null) return;
        ElementCompositionPreview.SetElementChildVisual(_logoShadowHost, null);
        _shadowVisual.Shadow = null;
        _shadow.Mask = null;
        _shadow.Dispose();
        _shadow = null;
        _shadowVisual = null;
    }

    internal static void ClearSource(Image image)
    {
        var source = image.Source as SoftwareBitmapSource;
        image.Source = null;
        source?.Dispose();
    }

    private async Task LoadAsync(Uri? url, Uri? logo, Uri? wide, bool logoOnly, double width, double height, double scale, CancellationTokenSource request)
    {
        var cancellation = request.Token;
        SoftwareBitmapSource? posterSource = null;
        SoftwareBitmapSource? leftSource = null;
        SoftwareBitmapSource? rightSource = null;
        try
        {
            if (logo is not null && await LoadLogoAsync(logo, width, height, scale, cancellation))
            {
                if (wide is not null && await LoadCoverAsync(wide, width, height, scale, cancellation)) return;
                if (url is not null) await LoadCoverAsync(url, width, height, scale, cancellation);
                return;
            }

            if (logo is null && logoOnly && wide is not null)
            {
                await LoadCoverAsync(wide, width, height, scale, cancellation);
                return;
            }
            if (logoOnly || url is null || cancellation.IsCancellationRequested) return;
            var art = await Task.Run(() => DecodeAsync(url, width, height, scale, cancellation), cancellation);
            if (art is null) return;

            using var poster = art.Value.Poster;
            using var leftEdge = art.Value.Left;
            using var rightEdge = art.Value.Right;
            if (cancellation.IsCancellationRequested) return;
            posterSource = new SoftwareBitmapSource();
            leftSource = new SoftwareBitmapSource();
            rightSource = new SoftwareBitmapSource();
            await Task.WhenAll(posterSource.SetBitmapAsync(poster).AsTask(),
                leftSource.SetBitmapAsync(leftEdge).AsTask(), rightSource.SetBitmapAsync(rightEdge).AsTask());
            if (cancellation.IsCancellationRequested) return;

            _center.Width = new GridLength(art.Value.Width);
            _poster.Source = posterSource;
            _left.Source = leftSource;
            _right.Source = rightSource;
            posterSource = leftSource = rightSource = null;
        }
        catch (OperationCanceledException) { }
        catch (Exception ex)
        {
            Log.Info($"Wide card artwork decode hr=0x{unchecked((uint)ex.HResult):X8}");
        }
        finally
        {
            if (ReferenceEquals(_request, request)) _request = null;
            request.Dispose();
            posterSource?.Dispose();
            leftSource?.Dispose();
            rightSource?.Dispose();
        }
    }

    private static SoftwareBitmap Bitmap(byte[] pixels, int width, int height) =>
        SoftwareBitmap.CreateCopyFromBuffer(pixels.AsBuffer(), BitmapPixelFormat.Bgra8, width, height, BitmapAlphaMode.Premultiplied);

    private readonly record struct DecodedPoster(SoftwareBitmap Poster, SoftwareBitmap Left, SoftwareBitmap Right, double Width);

    private static async Task<DecodedPoster?> DecodeAsync(Uri url, double width, double height, double scale,
        CancellationToken cancellation)
    {
        if (await Artwork.ReadAsync(url).WaitAsync(cancellation).ConfigureAwait(false) is not { } bytes) return null;
        await DecodeSlots.WaitAsync(cancellation).ConfigureAwait(false);
        SoftwareBitmap? poster = null;
        SoftwareBitmap? left = null;
        SoftwareBitmap? right = null;
        try
        {
            var (pixels, pixelWidth, pixelHeight, fitWidth, fitHeight) = await DecodePixelsAsync(bytes, width, height, scale,
                cover: false, cancellation).ConfigureAwait(false);
            double sigma = LayoutTokens.CalendarPosterEdgeBlur * pixelHeight / fitHeight;
            poster = Bitmap(pixels, pixelWidth, pixelHeight);
            left = Edge(pixels, pixelWidth, pixelHeight, 0, sigma);
            right = Edge(pixels, pixelWidth, pixelHeight, pixelWidth - 1, sigma);
            var result = new DecodedPoster(poster, left, right, fitWidth);
            poster = left = right = null;
            return result;
        }
        finally
        {
            poster?.Dispose();
            left?.Dispose();
            right?.Dispose();
            DecodeSlots.Release();
        }
    }

    private async Task<bool> LoadLogoAsync(Uri url, double width, double height, double scale, CancellationToken cancellation)
    {
        _logoBox.Width = width * LayoutTokens.CalendarLogoWidth;
        _logoBox.Height = height * LayoutTokens.CalendarLogoHeight;
        try
        {
            if (!await LoadImageAsync(_logo, url, _logoBox.Width, _logoBox.Height, scale, cover: false, cancellation))
                return false;
        }
        catch (Exception ex) when (ex is not OperationCanceledException)
        {
            Log.Info($"Wide card logo decode hr=0x{unchecked((uint)ex.HResult):X8}");
            return false;
        }

        cancellation.ThrowIfCancellationRequested();
        AttachShadow();
        return true;
    }

    private async Task<bool> LoadCoverAsync(Uri url, double width, double height, double scale, CancellationToken cancellation)
    {
        try
        {
            return await LoadImageAsync(_cover, url, width, height, scale, cover: true, cancellation);
        }
        catch (Exception ex) when (ex is not OperationCanceledException)
        {
            Log.Info($"Wide card background decode hr=0x{unchecked((uint)ex.HResult):X8}");
            return false;
        }
    }

    internal static Task<bool> LoadStartupBackdropAsync(Image image, Uri url, double width, double height,
        double blur, CancellationToken cancellation) =>
        LoadImageAsync(image, url, width, height, 1, cover: true, cancellation, blur);

    private static async Task<bool> LoadImageAsync(Image image, Uri url, double width, double height, double scale,
        bool cover, CancellationToken cancellation, double? blur = null)
    {
        using var bitmap = await Task.Run(async () =>
        {
            if (await Artwork.ReadAsync(url).WaitAsync(cancellation).ConfigureAwait(false) is not { } bytes) return null;
            await DecodeSlots.WaitAsync(cancellation).ConfigureAwait(false);
            try
            {
                // The wide blur removes fine detail, so the cover needs only one sample per two effective pixels.
                if (cover) scale = Math.Min(scale, 0.5);
                var (pixels, pixelWidth, pixelHeight, _, _) = await DecodePixelsAsync(bytes, width, height, scale, cover,
                    cancellation).ConfigureAwait(false);
                if (cover) BlurCover(pixels, pixelWidth, pixelHeight, (blur ?? LayoutTokens.CalendarLogoPosterBlur) * scale,
                    blur.HasValue ? 1 : LayoutTokens.CalendarLogoPosterBrightness);
                return Bitmap(pixels, pixelWidth, pixelHeight);
            }
            finally
            {
                DecodeSlots.Release();
            }
        }, cancellation);
        if (bitmap is null) return false;
        cancellation.ThrowIfCancellationRequested();

        var source = new SoftwareBitmapSource();
        try
        {
            await source.SetBitmapAsync(bitmap);
            cancellation.ThrowIfCancellationRequested();
            image.Source = source;
            return true;
        }
        finally
        {
            if (image.Source != source) source.Dispose();
        }
    }

    private static async Task<(byte[] Pixels, int Width, int Height, double FitWidth, double FitHeight)> DecodePixelsAsync(
        byte[] bytes, double width, double height, double scale, bool cover, CancellationToken cancellation)
    {
        using var stream = bytes.AsBuffer().AsStream().AsRandomAccessStream();
        var decoder = await BitmapDecoder.CreateAsync(stream).AsTask(cancellation).ConfigureAwait(false);
        var ratio = (double)decoder.OrientedPixelWidth / decoder.OrientedPixelHeight;
        var fitHeight = cover ? Math.Max(height, width / ratio) : Math.Min(height, width / ratio);
        int scaledWidth = Math.Max(1, (int)Math.Round(fitHeight * ratio * scale));
        int scaledHeight = Math.Max(1, (int)Math.Round(fitHeight * scale));
        bool swapsAxes = decoder.PixelWidth != decoder.OrientedPixelWidth
            || decoder.PixelHeight != decoder.OrientedPixelHeight;
        var transform = new BitmapTransform
        {
            ScaledWidth = (uint)(swapsAxes ? scaledHeight : scaledWidth),
            ScaledHeight = (uint)(swapsAxes ? scaledWidth : scaledHeight),
            InterpolationMode = BitmapInterpolationMode.Linear,
        };
        int pixelWidth = scaledWidth, pixelHeight = scaledHeight;
        if (cover)
        {
            pixelWidth = Math.Max(1, (int)Math.Round(width * scale));
            pixelHeight = Math.Max(1, (int)Math.Round(height * scale));
            // BitmapTransform crops after scaling and EXIF orientation, in the output coordinate space.
            transform.Bounds = new BitmapBounds
            {
                X = (uint)((scaledWidth - pixelWidth) / 2),
                Y = (uint)((scaledHeight - pixelHeight) / 2),
                Width = (uint)pixelWidth,
                Height = (uint)pixelHeight,
            };
        }

        var data = await decoder.GetPixelDataAsync(BitmapPixelFormat.Bgra8, BitmapAlphaMode.Premultiplied, transform,
            ExifOrientationMode.RespectExifOrientation, ColorManagementMode.ColorManageToSRgb)
            .AsTask(cancellation).ConfigureAwait(false);
        return (data.DetachPixelData(), pixelWidth, pixelHeight, Math.Min(width, height * ratio), fitHeight);
    }

    private static void BlurCover(byte[] pixels, int width, int height, double sigma, double brightness)
    {
        int radius = (int)Math.Ceiling(3 * sigma);
        var weights = new double[2 * radius + 1];
        for (int offset = -radius; offset <= radius; offset++)
        {
            double distance = offset / sigma;
            weights[offset + radius] = Math.Exp(-0.5 * distance * distance);
        }
        double total = weights.Sum();
        for (int index = 0; index < weights.Length; index++) weights[index] /= total;

        var horizontal = new double[pixels.Length];
        for (int y = 0; y < height; y++)
        for (int x = 0; x < width; x++)
        {
            int target = (y * width + x) * 4;
            for (int offset = -radius; offset <= radius; offset++)
            {
                int source = (y * width + Math.Clamp(x + offset, 0, width - 1)) * 4;
                double weight = weights[offset + radius];
                for (int channel = 0; channel < 3; channel++)
                    horizontal[target + channel] += pixels[source + channel] * weight;
            }
        }

        for (int y = 0; y < height; y++)
        for (int x = 0; x < width; x++)
        {
            int target = (y * width + x) * 4;
            for (int channel = 0; channel < 3; channel++)
            {
                double color = 0;
                for (int offset = -radius; offset <= radius; offset++)
                {
                    int source = (Math.Clamp(y + offset, 0, height - 1) * width + x) * 4;
                    color += horizontal[source + channel] * weights[offset + radius];
                }
                pixels[target + channel] = (byte)Math.Round(color * brightness);
            }
            pixels[target + 3] = 255;
        }
    }

    private static SoftwareBitmap Edge(byte[] pixels, int width, int height, int column, double sigma)
    {
        const int samples = 32;
        var edge = new byte[samples * 4];
        int radius = Math.Min(height - 1, (int)Math.Ceiling(3 * sigma));
        for (int i = 0; i < samples; i++)
        {
            double center = (i + 0.5) * height / samples - 0.5;
            double total = 0, blue = 0, green = 0, red = 0;
            for (int row = (int)Math.Floor(center) - radius; row <= (int)Math.Ceiling(center) + radius; row++)
            {
                double distance = (row - center) / sigma;
                double weight = Math.Exp(-0.5 * distance * distance);
                int offset = (Math.Clamp(row, 0, height - 1) * width + column) * 4;
                total += weight;
                blue += pixels[offset] * weight;
                green += pixels[offset + 1] * weight;
                red += pixels[offset + 2] * weight;
            }
            double brightness = LayoutTokens.CalendarPosterEdgeBrightness / total;
            edge[i * 4] = (byte)Math.Round(blue * brightness);
            edge[i * 4 + 1] = (byte)Math.Round(green * brightness);
            edge[i * 4 + 2] = (byte)Math.Round(red * brightness);
            edge[i * 4 + 3] = 255;
        }
        return Bitmap(edge, 1, samples);
    }
}
