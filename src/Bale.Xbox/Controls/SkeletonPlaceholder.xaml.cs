using System.Numerics;
using System.Runtime.CompilerServices;
using Bale.Core.Layout;
using Windows.UI;
using Windows.UI.Composition;
using Windows.UI.Core;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;

namespace Bale.Xbox.Controls;

public sealed partial class SkeletonPlaceholder : UserControl
{
    private static readonly ConditionalWeakTable<Compositor, SweepClock> Clocks = new();
    private SweepClock? _clock;
    private ContainerVisual? _clipHost;
    private CompositionRoundedRectangleGeometry? _clip;
    private SpriteVisual? _light;
    private CompositionPropertySet? _position;

    public SkeletonPlaceholder()
    {
        InitializeComponent();
        Loaded += Attach;
        Unloaded += Detach;
    }

    public double Radius
    {
        get => Fill.CornerRadius.TopLeft;
        set => Fill.CornerRadius = new CornerRadius(value);
    }

    private void Attach(object sender, RoutedEventArgs args)
    {
        if (_clock is not null) return;
        var compositor = ElementCompositionPreview.GetElementVisual(Fill).Compositor;
        _clock = Clocks.GetValue(compositor, static compositor => new SweepClock(compositor));
        _clock.Acquire(Dispatcher);

        _clipHost = compositor.CreateContainerVisual();
        _clip = compositor.CreateRoundedRectangleGeometry();
        _clipHost.Clip = compositor.CreateGeometricClip(_clip);
        _light = compositor.CreateSpriteVisual();
        _light.Brush = _clock.Brush;
        _clipHost.Children.InsertAtTop(_light);

        // Every tile clips the same screen-space light. Layout only updates the local origin.
        _position = compositor.CreatePropertySet();
        _position.InsertScalar("Left", 0);
        var offset = compositor.CreateExpressionAnimation("Vector3(clock.Left - tile.Left, 0, 0)");
        offset.SetReferenceParameter("clock", _clock.Position);
        offset.SetReferenceParameter("tile", _position);
        _light.StartAnimation(nameof(Visual.Offset), offset);
        var opacity = compositor.CreateExpressionAnimation("clock.Enabled");
        opacity.SetReferenceParameter("clock", _clock.Position);
        _light.StartAnimation(nameof(Visual.Opacity), opacity);
        ElementCompositionPreview.SetElementChildVisual(Fill, _clipHost);
        LayoutUpdated += AlignToScreen;
        AlignToScreen(this, null);
    }

    private void AlignToScreen(object? sender, object? args)
    {
        if (_clock is null || _clipHost is null || _clip is null || _light is null || _position is null) return;
        var size = new Vector2((float)ActualWidth, (float)ActualHeight);
        if (_clipHost.Size != size)
        {
            _clipHost.Size = size;
            _clip.Size = size;
            _light.Size = new Vector2(_clock.Width, size.Y);
        }
        var corner = new Vector2((float)Radius);
        if (_clip.CornerRadius != corner) _clip.CornerRadius = corner;
        float left = (float)Fill.TransformToVisual(null).TransformPoint(default).X;
        if (_position.TryGetScalar("Left", out float oldLeft) != CompositionGetValueStatus.Succeeded || oldLeft != left)
            _position.InsertScalar("Left", left);
    }

    private void Detach(object sender, RoutedEventArgs args)
    {
        if (_clock is null) return;
        LayoutUpdated -= AlignToScreen;
        ElementCompositionPreview.SetElementChildVisual(Fill, null);
        _light?.Dispose();
        _clip?.Dispose();
        _clipHost?.Dispose();
        _position?.Dispose();
        _light = null;
        _clip = null;
        _clipHost = null;
        _position = null;
        _clock.Release();
        _clock = null;
    }

    private sealed class SweepClock
    {
        private readonly UISettings _settings = new();
        private CoreDispatcher? _dispatcher;
        private int _users;

        public SweepClock(Compositor compositor)
        {
            Position = compositor.CreatePropertySet();
            Position.InsertScalar("Left", 0);
            Position.InsertScalar("Enabled", 0);

            Brush = compositor.CreateLinearGradientBrush();
            Brush.StartPoint = Vector2.Zero;
            Brush.EndPoint = Vector2.UnitX;
            var clear = Color.FromArgb(0, 255, 255, 255);
            byte alpha = (byte)Math.Round(255 * LayoutTokens.SkeletonSweepOpacity);
            Brush.ColorStops.Add(compositor.CreateColorGradientStop(0, clear));
            Brush.ColorStops.Add(compositor.CreateColorGradientStop(0.5f, Color.FromArgb(alpha, 255, 255, 255)));
            Brush.ColorStops.Add(compositor.CreateColorGradientStop(1, clear));
        }

        public CompositionPropertySet Position { get; }
        public CompositionLinearGradientBrush Brush { get; }
        public float Width { get; private set; }

        public void Acquire(CoreDispatcher dispatcher)
        {
            if (_users++ != 0) return;
            _dispatcher = dispatcher;
            Width = (float)Window.Current.Bounds.Width / 2;
            _settings.AnimationsEnabledChanged += AnimationsChanged;
            UpdateMotion();
        }

        public void Release()
        {
            if (--_users != 0) return;
            _settings.AnimationsEnabledChanged -= AnimationsChanged;
            _dispatcher = null;
            UpdateMotion();
        }

        private async void AnimationsChanged(UISettings sender, UISettingsAnimationsEnabledChangedEventArgs args)
        {
            if (_dispatcher is { } dispatcher)
                await dispatcher.RunAsync(CoreDispatcherPriority.Normal, UpdateMotion);
        }

        private void UpdateMotion()
        {
            Position.StopAnimation("Left");
            bool enabled = _users != 0 && _settings.AnimationsEnabled;
            Position.InsertScalar("Enabled", enabled ? 1 : 0);
            if (!enabled) return;

            var sweep = Position.Compositor.CreateScalarKeyFrameAnimation();
            var linear = Position.Compositor.CreateLinearEasingFunction();
            sweep.InsertKeyFrame(0, 2 * Width, linear);
            sweep.InsertKeyFrame(1, -Width, linear);
            sweep.Duration = TimeSpan.FromMilliseconds(LayoutTokens.SkeletonSweepMilliseconds);
            sweep.IterationBehavior = AnimationIterationBehavior.Forever;
            Position.StartAnimation("Left", sweep);
        }
    }
}
