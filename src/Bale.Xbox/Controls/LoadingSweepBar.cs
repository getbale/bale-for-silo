using Bale.Core.Layout;
using Windows.Foundation;
using Windows.UI;
using Windows.UI.Core;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Animation;

namespace Bale.Xbox.Controls;

internal sealed partial class LoadingSweepBar : UserControl
{
    private readonly UISettings _settings = new();
    private readonly Border _segment;
    private readonly RectangleGeometry _clip;
    private readonly TranslateTransform _translation = new();
    private Storyboard? _motion;
    private bool _active;

    public LoadingSweepBar(double width, double height, double segmentFraction, double trackOpacity, Brush ink)
    {
        Width = width;
        SegmentFraction = segmentFraction;
        Height = height;
        IsTabStop = false;
        IsHitTestVisible = false;
        var track = new Border
        {
            Background = new SolidColorBrush(Colors.White) { Opacity = trackOpacity },
            CornerRadius = new CornerRadius(height / 2),
        };
        _segment = new Border
        {
            Width = width * segmentFraction,
            HorizontalAlignment = HorizontalAlignment.Left,
            Background = ink,
            CornerRadius = track.CornerRadius,
            RenderTransform = _translation,
        };
        _clip = new RectangleGeometry { Rect = new Rect(0, 0, width, height) };
        var root = new Grid { Clip = _clip };
        root.Children.Add(track);
        root.Children.Add(_segment);
        Content = root;

        Loaded += (_, _) =>
        {
            _settings.AnimationsEnabledChanged += AnimationsChanged;
            UpdateMotion();
        };
        Unloaded += (_, _) =>
        {
            _settings.AnimationsEnabledChanged -= AnimationsChanged;
            _motion?.Stop();
            _motion = null;
        };
    }

    /// <summary>Follows a slot whose width is known only after layout (the player's timeline under its controls).</summary>
    public void SetWidth(double width)
    {
        if (width <= 0 || width == Width) return;
        Width = width;
        _segment.Width = width * SegmentFraction;
        _clip.Rect = new Rect(0, 0, width, Height);
        UpdateMotion();
    }

    public void SetActive(bool active)
    {
        if (_active == active) return;
        _active = active;
        UpdateMotion();
    }

    private async void AnimationsChanged(UISettings sender, UISettingsAnimationsEnabledChangedEventArgs args) =>
        await Dispatcher.RunAsync(CoreDispatcherPriority.Normal, UpdateMotion);

    private void UpdateMotion()
    {
        _motion?.Stop();
        _motion = null;
        if (!IsLoaded || !_active) return;
        bool animate = _settings.AnimationsEnabled;
        _segment.Width = Width * (animate ? SegmentFraction : LayoutTokens.PlayerStartSegmentFraction);
        if (!animate) return;
        var sweep = new DoubleAnimation
        {
            From = -_segment.Width,
            To = Width,
            Duration = TimeSpan.FromMilliseconds(LayoutTokens.LoadingBarMilliseconds),
            EasingFunction = new SineEase { EasingMode = EasingMode.EaseInOut },
        };
        Storyboard.SetTarget(sweep, _translation);
        Storyboard.SetTargetProperty(sweep, "X");
        _motion = new Storyboard { RepeatBehavior = RepeatBehavior.Forever };
        _motion.Children.Add(sweep);
        _motion.Begin();
    }

    private double SegmentFraction { get; }
}
