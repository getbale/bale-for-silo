// Only the surface-free values used by BrowseViews. The real reconciliation code runs;
// no XAML layout, WinRT decode or native-memory behavior is simulated by these tests.
namespace Windows.UI.Xaml
{
    public enum Visibility { Visible, Collapsed }
    public enum TextAlignment { Center, Left, Right, Justify, DetectFromContent }
    public readonly record struct Thickness(double Left, double Top, double Right, double Bottom)
    {
        public Thickness(double all) : this(all, all, all, all) { }
        public Thickness(double horizontal, double vertical) : this(horizontal, vertical, horizontal, vertical) { }
    }
    public readonly record struct CornerRadius(double Radius);
    public class DataTemplate;
}

namespace Windows.UI.Xaml.Controls
{
    public abstract class DataTemplateSelector
    {
        protected abstract Windows.UI.Xaml.DataTemplate SelectTemplateCore(object item);
        protected abstract Windows.UI.Xaml.DataTemplate SelectTemplateCore(object item, Windows.UI.Xaml.DependencyObject container);
    }
}

namespace Windows.UI.Xaml.Media.Imaging
{
    public class BitmapImage
    {
        public Uri? Recipe { get; set; }
        public int? Width { get; init; }
    }
}

namespace Bale.Xbox.Services
{
    internal static class Artwork
    {
        public static Windows.UI.Xaml.Media.Imaging.BitmapImage Load(Uri uri, int? width = null, UiResourceOwner? owner = null, string? kind = null, string? row = null) =>
            new() { Recipe = uri, Width = width };
        internal static Windows.UI.Xaml.Media.Imaging.BitmapImage LoadMenuCard(Uri uri, int width, int height,
            double scale, string kind, string? row, bool diskOnly) => Load(uri, width);
        internal static Task CardReady(Windows.UI.Xaml.Media.Imaging.BitmapImage image) => Task.CompletedTask;
        internal static void RefreshSource(Windows.UI.Xaml.Media.Imaging.BitmapImage? image, Uri? uri)
        {
            if (image is not null) image.Recipe = uri;
        }
    }
}
