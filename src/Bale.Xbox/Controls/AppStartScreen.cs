using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Imaging;

namespace Bale.Xbox.Controls;

public sealed partial class AppStartScreen : UserControl
{
    private readonly Grid _root = new() { Background = LayoutV2.Surface };
    private LoadingSweepBar? _bar;

    public AppStartScreen()
    {
        IsTabStop = false;
        IsHitTestVisible = false;
        var wordmark = new Image
        {
            Source = new BitmapImage(new Uri("ms-appx:///Assets/StartupWordmark.png")),
            Stretch = Stretch.None,
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
            // The approved wordmark is centered exactly on the screen's center line.
            RenderTransform = new ScaleTransform { ScaleX = 0.5, ScaleY = 0.5 },
            RenderTransformOrigin = new Windows.Foundation.Point(0.5, 0.5),
        };
        _root.Children.Add(wordmark);
        Content = _root;
        Loaded += (_, _) => Update();
        RegisterPropertyChangedCallback(VisibilityProperty, (_, _) => Update());
    }

    private void Update()
    {
        if (!IsLoaded || Visibility != Visibility.Visible)
        {
            if (_bar is null) return;
            _bar.SetActive(false);
            _root.Children.Remove(_bar);
            _bar = null;
            return;
        }
        if (_bar is not null) return;
        var tokens = LayoutV2.Tokens;
        string? accent = Session.Client is { } client ? AppSettings.GetServerBranding(client.Server).AccentColor : null;
        _bar = new LoadingSweepBar(tokens.AppStartBarWidth, tokens.AppStartBarHeight, LayoutTokens.AppStartSegmentFraction,
            LayoutTokens.AppStartTrackOpacity, new SolidColorBrush(LayoutV2.FromArgb(AccentMark.FromServerColor(accent))))
        {
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
            Margin = new Thickness(0, 2 * tokens.AppStartBarOffset + tokens.AppStartBarHeight, 0, 0),
        };
        _root.Children.Add(_bar);
        _bar.SetActive(true);
    }
}
