using System.Runtime.InteropServices.WindowsRuntime;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.Graphics.Imaging;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Imaging;

namespace Bale.Xbox.Controls;

/// <summary>Calendar's portrait fallback, realized only for cards displaying a poster.</summary>
public sealed partial class CalendarPosterArt : UserControl
{
    public static readonly DependencyProperty PosterUrlProperty = DependencyProperty.RegisterAttached(
        "PosterUrl", typeof(Uri), typeof(CalendarPosterArt), new PropertyMetadata(null, OnPosterUrlChanged));

    public static Uri? GetPosterUrl(Grid surface) => (Uri?)surface.GetValue(PosterUrlProperty);
    public static void SetPosterUrl(Grid surface, Uri? value) => surface.SetValue(PosterUrlProperty, value);

    private static void OnPosterUrlChanged(DependencyObject sender, DependencyPropertyChangedEventArgs args)
    {
        if (sender is not Grid surface) return;
        var view = surface.Children.OfType<CalendarPosterArt>().FirstOrDefault();
        if (args.NewValue is not Uri url)
        {
            if (view is not null) surface.Children.Remove(view);
            return;
        }

        if (view is null)
        {
            // Draw below the existing card overlays. The shared template's bitmap is empty for a poster.
            surface.Children.Insert(0, new CalendarPosterArt { _url = url });
        }
        else
        {
            view._url = url;
            view.Refresh();
        }
    }

    // Limit concurrent decodes on Xbox's four shared cores. Only realized cards hold decoded images.
    private static readonly SemaphoreSlim DecodeSlots = new(2);
    private readonly ColumnDefinition _center = new();
    private readonly Image _left = new() { Stretch = Stretch.Fill };
    private readonly Image _poster = new() { Stretch = Stretch.Uniform };
    private readonly Image _right = new() { Stretch = Stretch.Fill };
    private Uri? _url;
    private CancellationTokenSource? _request;
    private bool _loaded;

    public CalendarPosterArt()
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
        Content = grid;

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
        ClearSource(_left);
        ClearSource(_poster);
        ClearSource(_right);
        if (!_loaded || _url is not { } url || ActualWidth <= 0 || ActualHeight <= 0) return;

        var request = new CancellationTokenSource();
        _request = request;
        _ = LoadAsync(url, ActualWidth, ActualHeight, XamlRoot?.RasterizationScale ?? 1, request);
    }

    private static void ClearSource(Image image)
    {
        var source = image.Source as SoftwareBitmapSource;
        image.Source = null;
        source?.Dispose();
    }

    private async Task LoadAsync(Uri url, double width, double height, double scale, CancellationTokenSource request)
    {
        var cancellation = request.Token;
        SoftwareBitmapSource? posterSource = null;
        SoftwareBitmapSource? leftSource = null;
        SoftwareBitmapSource? rightSource = null;
        try
        {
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
            Log.Info($"Calendar poster decode hr=0x{unchecked((uint)ex.HResult):X8}");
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
            using var stream = bytes.AsBuffer().AsStream().AsRandomAccessStream();
            var decoder = await BitmapDecoder.CreateAsync(stream).AsTask(cancellation).ConfigureAwait(false);
            var ratio = (double)decoder.OrientedPixelWidth / decoder.OrientedPixelHeight;
            var fitHeight = Math.Min(height, width / ratio);
            int pixelWidth = Math.Max(1, (int)Math.Round(fitHeight * ratio * scale));
            int pixelHeight = Math.Max(1, (int)Math.Round(fitHeight * scale));
            // BitmapTransform scales in source orientation, then applies the EXIF transform.
            bool swapsAxes = decoder.PixelWidth != decoder.OrientedPixelWidth
                || decoder.PixelHeight != decoder.OrientedPixelHeight;
            var transform = new BitmapTransform
            {
                ScaledWidth = (uint)(swapsAxes ? pixelHeight : pixelWidth),
                ScaledHeight = (uint)(swapsAxes ? pixelWidth : pixelHeight),
                InterpolationMode = BitmapInterpolationMode.Linear,
            };
            var data = await decoder.GetPixelDataAsync(BitmapPixelFormat.Bgra8, BitmapAlphaMode.Premultiplied, transform,
                ExifOrientationMode.RespectExifOrientation, ColorManagementMode.ColorManageToSRgb)
                .AsTask(cancellation).ConfigureAwait(false);
            var pixels = data.DetachPixelData();
            double sigma = LayoutTokens.CalendarPosterEdgeBlur * pixelHeight / fitHeight;
            poster = Bitmap(pixels, pixelWidth, pixelHeight);
            left = Edge(pixels, pixelWidth, pixelHeight, 0, sigma);
            right = Edge(pixels, pixelWidth, pixelHeight, pixelWidth - 1, sigma);
            var result = new DecodedPoster(poster, left, right, Math.Min(width, height * ratio));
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
