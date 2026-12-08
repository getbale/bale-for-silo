using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.UI;
using Windows.UI.Core;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Animation;

namespace Bale.Xbox.Controls;

public sealed partial class BaleLoadingMark : UserControl
{
    public static readonly DependencyProperty IsInlineProperty = DependencyProperty.Register(
        nameof(IsInline), typeof(bool), typeof(BaleLoadingMark), new PropertyMetadata(false, Changed));
    public static readonly DependencyProperty InkProperty = DependencyProperty.Register(
        nameof(Ink), typeof(Brush), typeof(BaleLoadingMark), new PropertyMetadata(null, Changed));
    public static readonly DependencyProperty IsActiveProperty = DependencyProperty.Register(
        nameof(IsActive), typeof(bool), typeof(BaleLoadingMark), new PropertyMetadata(true, Changed));

    private readonly UISettings _settings = new();
    private readonly Border _outline = new();
    private readonly Grid _bands = new();
    private readonly Border[] _band = new Border[3];
    private Storyboard? _motion;

    public BaleLoadingMark()
    {
        IsTabStop = false;
        IsHitTestVisible = false;
        HorizontalAlignment = HorizontalAlignment.Center;
        VerticalAlignment = VerticalAlignment.Center;
        Content = _outline;
        _outline.Child = _bands;
        for (int i = 0; i < 7; i++)
            _bands.RowDefinitions.Add(new RowDefinition());
        for (int i = 0; i < _band.Length; i++)
        {
            var band = new Border { RenderTransform = new ScaleTransform() };
            Grid.SetRow(band, 2 * i + 1);
            _bands.Children.Add(band);
            _band[i] = band;
        }
        Loaded += (_, _) =>
        {
            _settings.AnimationsEnabledChanged += AnimationsChanged;
            Configure();
            UpdateMotion();
        };
        Unloaded += (_, _) =>
        {
            _settings.AnimationsEnabledChanged -= AnimationsChanged;
            _motion?.Stop();
            _motion = null;
        };
        Configure();
    }

    public bool IsInline { get => (bool)GetValue(IsInlineProperty); set => SetValue(IsInlineProperty, value); }
    public Brush? Ink { get => (Brush?)GetValue(InkProperty); set => SetValue(InkProperty, value); }
    public bool IsActive { get => (bool)GetValue(IsActiveProperty); set => SetValue(IsActiveProperty, value); }

    private static void Changed(DependencyObject sender, DependencyPropertyChangedEventArgs args)
    {
        var mark = (BaleLoadingMark)sender;
        mark.Configure();
        mark.UpdateMotion();
    }

    private void Configure()
    {
        var tokens = LayoutV2.Tokens;
        double size = IsInline ? tokens.LoadingMarkInline : tokens.LoadingMarkZone;
        double line = IsInline ? tokens.LoadingMarkInlineOutline : tokens.LoadingMarkZoneOutline;
        double height = Math.Max(tokens.Unit / 2, size * LayoutTokens.LoadingMarkBandRatio);
        double padding = size * LayoutTokens.LoadingMarkPaddingRatio;
        Width = Height = size;
        _outline.CornerRadius = new CornerRadius(size * LayoutTokens.LoadingMarkCornerRatio);
        _outline.BorderThickness = new Thickness(line);
        _bands.Margin = new Thickness(padding, 0, padding, 0);

        string? accent = Session.Client is { } client ? AppSettings.GetServerBranding(client.Server).AccentColor : null;
        var brush = Ink ?? new SolidColorBrush(LayoutV2.FromArgb(AccentMark.FromServerColor(accent)));
        var outline = Ink is SolidColorBrush ink ? ink.Color : Colors.White;
        _outline.BorderBrush = new SolidColorBrush(outline) { Opacity = Ink is null ? LayoutTokens.LoadingMarkOutlineOpacity : LayoutTokens.LoadingMarkInkOutlineOpacity };

        for (int i = 0; i < _band.Length; i++)
        {
            _bands.RowDefinitions[2 * i + 1].Height = new GridLength(height);
            _band[i].CornerRadius = new CornerRadius(height / 2);
            _band[i].Background = brush;
        }
    }

    private async void AnimationsChanged(UISettings sender, UISettingsAnimationsEnabledChangedEventArgs args) =>
        await Dispatcher.RunAsync(CoreDispatcherPriority.Normal, UpdateMotion);

    private void UpdateMotion()
    {
        _motion?.Stop();
        _motion = null;
        if (!IsLoaded || !IsActive || !_settings.AnimationsEnabled) return;

        var duration = TimeSpan.FromMilliseconds(LayoutTokens.LoadingMarkMilliseconds);
        var motion = new Storyboard { Duration = duration, RepeatBehavior = RepeatBehavior.Forever };
        for (int i = 0; i < _band.Length; i++)
        {
            double delay = i * LayoutTokens.LoadingMarkStaggerMilliseconds;
            var fill = new DoubleAnimationUsingKeyFrames { Duration = duration };
            fill.KeyFrames.Add(new DiscreteDoubleKeyFrame { KeyTime = TimeSpan.Zero, Value = 0 });
            if (delay > 0)
                fill.KeyFrames.Add(new DiscreteDoubleKeyFrame { KeyTime = TimeSpan.FromMilliseconds(delay), Value = 0 });
            fill.KeyFrames.Add(new EasingDoubleKeyFrame
            {
                KeyTime = TimeSpan.FromMilliseconds(delay + duration.TotalMilliseconds * 0.45),
                EasingFunction = new SineEase { EasingMode = EasingMode.EaseInOut },
                Value = 1,
            });
            Storyboard.SetTarget(fill, _band[i].RenderTransform);
            Storyboard.SetTargetProperty(fill, "ScaleX");
            motion.Children.Add(fill);
        }
        var fade = new DoubleAnimationUsingKeyFrames { Duration = duration };
        fade.KeyFrames.Add(new DiscreteDoubleKeyFrame { KeyTime = TimeSpan.Zero, Value = 1 });
        fade.KeyFrames.Add(new LinearDoubleKeyFrame { KeyTime = TimeSpan.FromMilliseconds(duration.TotalMilliseconds * 0.70), Value = 1 });
        fade.KeyFrames.Add(new LinearDoubleKeyFrame { KeyTime = TimeSpan.FromMilliseconds(duration.TotalMilliseconds * 0.80), Value = 0 });
        Storyboard.SetTarget(fade, _bands);
        Storyboard.SetTargetProperty(fade, "Opacity");
        motion.Children.Add(fade);
        _motion = motion;
        motion.Begin();
    }
}
