using System.Numerics;
using System.Runtime.CompilerServices;
using Bale.Core.Layout;
using Windows.UI;
using Windows.UI.Composition;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Controls;

/// <summary>Commits a row's focus widths together, then slides its ink over the final XAML slots.</summary>
internal sealed class PillRowMotion(FrameworkElement owner, Func<FrameworkElement?> basis, Func<IEnumerable<ButtonBase>> buttons,
    bool autoFlush = true)
{
    private readonly ConditionalWeakTable<FrameworkElement, Position> _positions = new();
    private readonly Dictionary<PillMotion, double> _pending = new();
    private readonly HashSet<PillMotion> _movingPills = [];
    private readonly HashSet<Position> _movingPositions = [];
    private CompositionScopedBatch? _slide;
    private bool _posted;

    internal void Resize(PillMotion pill, double width, bool animate)
    {
        if (!animate || !pill.Button.IsLoaded)
        {
            _pending.Remove(pill);
            if (pill.Button.IsLoaded && !double.IsNaN(pill.Button.Width)) Snap();
            pill.SetWidth(width);
            return;
        }
        if (pill.Button.Width == width) _pending.Remove(pill);
        else _pending[pill] = width;
        if (!autoFlush || _posted || _pending.Count == 0) return;
        _posted = true;
        // LostFocus and GotFocus can both resize a pill. Apply both widths in one layout pass.
        _ = owner.Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
        {
            _posted = false;
            Flush();
        });
    }

    internal void Flush()
    {
        if (_pending.Count == 0) return;
        var pending = _pending.ToArray();
        _pending.Clear();
        if (basis() is not { } anchor || !owner.IsLoaded)
        {
            foreach (var (pill, width) in pending) pill.SetWidth(width);
            return;
        }

        var slots = buttons()
            .Where(button => button.IsLoaded && button.Visibility == Visibility.Visible && button.Content is FrameworkElement)
            .Select(button => (Button: button, OldX: Left(button, anchor)))
            .ToArray();
        foreach (var (pill, width) in pending)
        {
            pill.Button.Width = width;
            _movingPills.Add(pill);
        }
        owner.UpdateLayout();

        var compositor = ElementCompositionPreview.GetElementVisual(owner).Compositor;
        var slide = compositor.CreateScopedBatch(CompositionBatchTypes.Animation);
        _slide = slide;
        // Retarget all shapes still moving, including a pill collapsing from an earlier move.
        // A shared clock keeps each moving edge lined up with the next pill's slot.
        foreach (var pill in _movingPills) pill.AnimateWidth();
        foreach (var (button, oldX) in slots)
        {
            var delta = Left(button, anchor) - oldX;
            if (delta == 0 || button.Content is not FrameworkElement ink) continue;
            var position = _positions.GetValue(ink, element => new Position(element));
            position.Rebase(delta);
            _movingPositions.Add(position);
        }
        foreach (var position in _movingPositions) position.Animate();
        slide.Completed += (_, _) =>
        {
            if (!ReferenceEquals(_slide, slide)) return;
            _slide = null;
            _movingPills.Clear();
            _movingPositions.Clear();
        };
        slide.End();
    }

    internal void Snap()
    {
        foreach (var (pill, width) in _pending) pill.SetWidth(width);
        _pending.Clear();
        foreach (var pill in _movingPills) pill.SnapWidth();
        foreach (var position in _movingPositions) position.Snap();
        _movingPills.Clear();
        _movingPositions.Clear();
        _slide = null;
    }

    private static float Left(ButtonBase button, FrameworkElement anchor) =>
        (float)button.TransformToVisual(anchor).TransformPoint(default).X;

    private sealed class Position
    {
        private readonly CompositionPropertySet _state;
        private float _destination;

        internal Position(FrameworkElement ink)
        {
            ElementCompositionPreview.SetIsTranslationEnabled(ink, true);
            var visual = ElementCompositionPreview.GetElementVisual(ink);
            _state = visual.Compositor.CreatePropertySet();
            _state.InsertScalar("Position", 0);
            _state.InsertScalar("Slot", 0);
            PillMotion.Bind(visual.Properties, "Translation", _state, "Vector3(p.Position - p.Slot, 0, 0)");
        }

        internal void Rebase(float delta)
        {
            // Animate the same position property across moves. Subtract the new slot origin so
            // changing XAML layout preserves the currently displayed position, even during a slide.
            _destination += delta;
            _state.InsertScalar("Slot", _destination);
        }

        internal void Animate() => PillMotion.Animate(_state, "Position", _destination, animate: true);

        internal void Snap() => PillMotion.Animate(_state, "Position", _destination, animate: false);
    }
}

/// <summary>Draws a pill with fixed corner radii and keeps its full label in a Canvas outside XAML sizing.</summary>
internal sealed class PillMotion
{
    private readonly Compositor _compositor;
    private readonly CompositionPropertySet _size;
    private readonly ShapeVisual _fill;
    private readonly CompositionSpriteShape _fillShape;
    private readonly ShapeVisual _cursor;
    private readonly Canvas _ink = new();
    private readonly CompositionRoundedRectangleGeometry? _mark;
    private readonly CompositionColorBrush? _markBrush;

    internal ButtonBase Button { get; }

    internal PillMotion(ButtonBase button, double height, double radius, double stroke, double cursorInset,
        Color cursor, bool hasMark = false)
    {
        Button = button;
        var fillHost = new Canvas();
        var cursorHost = new Canvas();
        var markHost = new Canvas();
        button.Content = new Grid
        {
            Background = new SolidColorBrush(Colors.Transparent),
            Children = { fillHost, _ink, markHost, cursorHost },
        };

        _compositor = ElementCompositionPreview.GetElementVisual(fillHost).Compositor;
        _size = _compositor.CreatePropertySet();
        _size.InsertScalar("Width", (float)height);
        _size.InsertScalar("Height", (float)height);

        _fill = _compositor.CreateShapeVisual();
        Bind(_fill, "Size", _size, "Vector2(p.Width, p.Height)");
        var fillGeometry = _compositor.CreateRoundedRectangleGeometry();
        fillGeometry.CornerRadius = new Vector2((float)radius);
        Bind(fillGeometry, "Size", _size, "Vector2(p.Width, p.Height)");
        _fillShape = _compositor.CreateSpriteShape(fillGeometry);
        _fill.Shapes.Add(_fillShape);
        ElementCompositionPreview.SetElementChildVisual(fillHost, _fill);
        if (hasMark)
        {
            _mark = _compositor.CreateRoundedRectangleGeometry();
            _markBrush = _compositor.CreateColorBrush();
            var mark = _compositor.CreateSpriteShape(_mark);
            mark.FillBrush = _markBrush;
            var markVisual = _compositor.CreateShapeVisual();
            Bind(markVisual, "Size", _size, "Vector2(p.Width, p.Height)");
            markVisual.Shapes.Add(mark);
            ElementCompositionPreview.SetElementChildVisual(markHost, markVisual);
        }

        _cursor = _compositor.CreateShapeVisual();
        _cursor.Opacity = 0;
        // The action cursor is outside the fill. Include its full stroke in the shape visual.
        var reach = (float)Math.Max(0, stroke / 2 - cursorInset);
        _cursor.Offset = new Vector3(-reach, -reach, 0);
        _size.InsertScalar("CursorReach", reach);
        _size.InsertScalar("CursorInset", (float)cursorInset);
        Bind(_cursor, "Size", _size, "Vector2(p.Width + 2 * p.CursorReach, p.Height + 2 * p.CursorReach)");
        var cursorGeometry = _compositor.CreateRoundedRectangleGeometry();
        cursorGeometry.Offset = new Vector2(reach + (float)cursorInset);
        cursorGeometry.CornerRadius = new Vector2((float)(radius - cursorInset));
        Bind(cursorGeometry, "Size", _size, "Vector2(p.Width - 2 * p.CursorInset, p.Height - 2 * p.CursorInset)");
        var cursorShape = _compositor.CreateSpriteShape(cursorGeometry);
        cursorShape.StrokeBrush = _compositor.CreateColorBrush(cursor);
        cursorShape.StrokeThickness = (float)stroke;
        _cursor.Shapes.Add(cursorShape);
        ElementCompositionPreview.SetElementChildVisual(cursorHost, _cursor);
    }

    internal void AddInk(FrameworkElement element, double x, double y)
    {
        Canvas.SetLeft(element, x);
        Canvas.SetTop(element, y);
        _ink.Children.Add(element);
    }

    internal void ClipLabel(FrameworkElement label, double left, double endPadding)
    {
        var visual = ElementCompositionPreview.GetElementVisual(label);
        var clip = _compositor.CreateInsetClip();
        clip.Properties.InsertScalar("LabelEnd", (float)(left + endPadding));
        using var expression = _compositor.CreateExpressionAnimation("Clamp(label.Size.X + clip.LabelEnd - p.Width, 0, label.Size.X)");
        expression.SetReferenceParameter("label", visual);
        expression.SetReferenceParameter("clip", clip.Properties);
        expression.SetReferenceParameter("p", _size);
        clip.StartAnimation("RightInset", expression);
        visual.Clip = clip;
    }

    internal void SetFill(Brush fill)
    {
        if (fill is SolidColorBrush solid)
        {
            _fillShape.FillBrush = _compositor.CreateColorBrush(WithOpacity(solid.Color, solid.Opacity));
        }
        else if (fill is LinearGradientBrush gradient)
        {
            var brush = _compositor.CreateLinearGradientBrush();
            brush.MappingMode = CompositionMappingMode.Relative;
            brush.StartPoint = new Vector2((float)gradient.StartPoint.X, (float)gradient.StartPoint.Y);
            brush.EndPoint = new Vector2((float)gradient.EndPoint.X, (float)gradient.EndPoint.Y);
            foreach (var stop in gradient.GradientStops)
                brush.ColorStops.Add(_compositor.CreateColorGradientStop((float)stop.Offset, WithOpacity(stop.Color, gradient.Opacity)));
            _fillShape.FillBrush = brush;
        }
    }

    private static Color WithOpacity(Color color, double opacity) =>
        Color.FromArgb((byte)Math.Round(color.A * opacity), color.R, color.G, color.B);

    internal void SetWidth(double width)
    {
        Button.Width = width;
        SnapWidth();
    }

    internal void AnimateWidth() => Animate(_size, "Width", (float)Button.Width, animate: true);

    internal void SnapWidth() => Animate(_size, "Width", (float)Button.Width, animate: false);

    internal void ShowCursor(bool focused, bool animate) =>
        Animate(_cursor, "Opacity", focused ? 1 : 0, animate);

    internal void FadeFill(double opacity, bool animate) =>
        Animate(_fill, "Opacity", (float)opacity, animate, LayoutTokens.TopBarFadeMilliseconds);

    internal static void FadeInk(FrameworkElement ink, double opacity, bool animate, int milliseconds = TopBarLayout.FocusMilliseconds) =>
        Animate(ElementCompositionPreview.GetElementVisual(ink), "Opacity", (float)opacity, animate, milliseconds);

    internal void SetMarkColor(Color color)
    {
        if (_markBrush is not null) _markBrush.Color = color;
    }

    internal void MoveMark(double x, double y, double width, double height, bool animate)
    {
        if (_mark is null) return;
        _mark.CornerRadius = new Vector2((float)(height / 2));
        AnimateVector(_mark, "Offset", new Vector2((float)x, (float)y), animate, value => _mark.Offset = value);
        AnimateVector(_mark, "Size", new Vector2((float)width, (float)height), animate, value => _mark.Size = value);
    }

    internal static void Bind(CompositionObject target, string property, CompositionPropertySet parameters, string formula)
    {
        using var animation = target.Compositor.CreateExpressionAnimation(formula);
        animation.SetReferenceParameter("p", parameters);
        target.StartAnimation(property, animation);
    }

    internal static void Animate(CompositionObject target, string property, float value, bool animate,
        int milliseconds = TopBarLayout.FocusMilliseconds)
    {
        if (!animate)
        {
            target.StopAnimation(property);
            switch (target)
            {
                case CompositionPropertySet set: set.InsertScalar(property, value); break;
                case Visual visual: visual.Opacity = value; break;
                default: throw new ArgumentException("Expected a visual or scalar property set.", nameof(target));
            }
            return;
        }

        var compositor = target.Compositor;
        using var animation = compositor.CreateScalarKeyFrameAnimation();
        using var easeIn = compositor.CreateCubicBezierEasingFunction(new Vector2(1f / 3, 0), new Vector2(2f / 3, 0));
        using var easeOut = compositor.CreateCubicBezierEasingFunction(new Vector2(1f / 3, 1), new Vector2(2f / 3, 1));
        animation.Duration = TimeSpan.FromMilliseconds(milliseconds);
        animation.SetScalarParameter("destination", value);
        animation.InsertExpressionKeyFrame(0, "this.StartingValue");
        // Two half-duration cubics reproduce XAML CubicEase.EaseInOut.
        animation.InsertExpressionKeyFrame(.5f, "(this.StartingValue + destination) * 0.5", easeIn);
        animation.InsertKeyFrame(1, value, easeOut);
        target.StartAnimation(property, animation);
    }

    private static void AnimateVector(CompositionObject target, string property, Vector2 value, bool animate, Action<Vector2> snap)
    {
        if (!animate)
        {
            target.StopAnimation(property);
            snap(value);
            return;
        }
        var compositor = target.Compositor;
        using var animation = compositor.CreateVector2KeyFrameAnimation();
        using var easeIn = compositor.CreateCubicBezierEasingFunction(new Vector2(1f / 3, 0), new Vector2(2f / 3, 0));
        using var easeOut = compositor.CreateCubicBezierEasingFunction(new Vector2(1f / 3, 1), new Vector2(2f / 3, 1));
        animation.Duration = TimeSpan.FromMilliseconds(TopBarLayout.FocusMilliseconds);
        animation.SetVector2Parameter("destination", value);
        animation.InsertExpressionKeyFrame(0, "this.StartingValue");
        animation.InsertExpressionKeyFrame(.5f, "(this.StartingValue + destination) * 0.5", easeIn);
        animation.InsertKeyFrame(1, value, easeOut);
        target.StartAnimation(property, animation);
    }
}
