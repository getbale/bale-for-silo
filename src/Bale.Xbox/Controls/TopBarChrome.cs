using Bale.Core.Layout;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.Foundation;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Animation;

namespace Bale.Xbox.Controls;

/// <summary>
/// A top-bar style tab drawn in XAML (BackBar's Back; its width motion also serves Detail's season tabs): the pill, the
/// icon, the label revealed when focused and the focus outline. The shell's own bar is drawn by native/bale-ui. Also the
/// wordmark's style, shared by BackBar and the shell's Rust bar.
/// </summary>
internal class TopBarChrome
{
    private readonly LayoutTokens _tokens = LayoutV2.Tokens;
    private readonly ButtonBase _tab;
    private readonly Border _fill;
    private readonly Border _cursor;
    private readonly Viewbox _icon;
    private readonly TextBlock _label;
    private readonly RectangleGeometry _labelClip = new();
    private readonly double _labelWidth;
    private readonly double _labelHeight;
    private TopBarTabState? _state;
    private bool _cursorShown = true;
    private Storyboard? _fade;
    private Storyboard? _focusMotion;

    internal TopBarChrome(ButtonBase tab, string title, string path)
    {
        _tab = tab;
        tab.Height = _tokens.TopBarHeight;
        var radius = new CornerRadius(_tokens.TabRadius);
        _fill = new Border
        {
            Background = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.TopBarPill)),
            CornerRadius = radius,
        };
        _cursor = new Border
        {
            BorderBrush = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.TopBarCursor)),
            BorderThickness = new Thickness(_tokens.TopBarCursor),
            CornerRadius = radius,
        };
        _icon = LucideIcon.Create(path, _tokens.TopBarIconSize);
        // Text on artwork shadow (owner 12-08): the icons sit over the page's backdrop; the pill is no surface for them.
        ArtworkTextShadow.Attach(_icon);
        double inset = TopBarLayout.IconInset(_tokens);
        Canvas.SetLeft(_icon, inset);
        Canvas.SetTop(_icon, inset);

        _label = new TextBlock
        {
            Text = title,
            FontFamily = LayoutV2.Inter,
            FontSize = _tokens.Body.Size,
            FontWeight = FontWeights.Normal,
            Foreground = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.TopBarLabel)),
            Clip = _labelClip,
        };
        _label.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        _labelWidth = _label.DesiredSize.Width;
        _labelHeight = _label.DesiredSize.Height;
        Canvas.SetLeft(_label, TopBarLayout.LabelLeft(_tokens));
        // Lifted like every button label, so the letters look centred (ui-spec B.4 Top bar).
        Canvas.SetTop(_label, (_tokens.TopBarHeight - _labelHeight - _tokens.ButtonLabelMarginBottom) / 2);

        var ink = new Canvas { Children = { _icon, _label } };
        ink.SizeChanged += (_, args) =>
        {
            // Reveal the label with the pill, keeping its full advance for the mark and expansion.
            double available = args.NewSize.Width - TopBarLayout.LabelLeft(_tokens) - _tokens.TopBarLabelEndPadding;
            _labelClip.Rect = new Rect(0, 0, Math.Clamp(available, 0, _labelWidth), _labelHeight);
        };
        tab.Content = new Grid { IsHitTestVisible = false, Children = { _fill, ink, _cursor } };
    }

    /// <summary><paramref name="cursor"/> false: an expanded tab without its focus outline (the tab whose menu has
    /// focus, TB-8).</summary>
    public void Update(TopBarTabState state, bool animate, bool cursor = true)
    {
        if (_cursorShown != cursor)
        {
            _cursorShown = cursor;
            if (_state == state) _cursor.Opacity = CursorOpacity(state);
        }
        if (_state == state) return;
        if (_state is not { } previous)
        {
            ApplyOpacity(state);
            ApplyFocus(state);
        }
        else
        {
            if (previous.PillOpacity != state.PillOpacity || previous.IconOpacity != state.IconOpacity)
                Fade(state, animate);
            if (previous.Expanded != state.Expanded)
                MoveFocus(state, animate);
        }
        _state = state;
    }

    private void ApplyOpacity(TopBarTabState state)
    {
        _fill.Opacity = state.PillOpacity;
        _icon.Opacity = state.IconOpacity;
    }

    private void Fade(TopBarTabState state, bool animate)
    {
        var motion = new Storyboard { FillBehavior = FillBehavior.Stop };
        AddMotion(motion, _fill, "Opacity", _fill.Opacity, state.PillOpacity, LayoutTokens.TopBarFadeMilliseconds);
        AddMotion(motion, _icon, "Opacity", _icon.Opacity, state.IconOpacity, LayoutTokens.TopBarFadeMilliseconds);
        _fade?.Stop();
        ApplyOpacity(state);
        _fade = Start(motion, animate);
    }

    private void ApplyFocus(TopBarTabState state)
    {
        _tab.Width = TopBarLayout.Width(_tokens, state.Expanded, _labelWidth);
        _label.Opacity = state.Expanded ? 1 : 0;
        _cursor.Opacity = CursorOpacity(state);
    }

    private void MoveFocus(TopBarTabState state, bool animate)
    {
        // The centered ItemsControl takes the sum of these animated widths, moving both outer
        // edges together. The label's clip tracks the actual canvas width at each layout pass.
        var motion = new Storyboard { FillBehavior = FillBehavior.Stop };
        const int duration = TopBarLayout.FocusMilliseconds;
        double opacity = state.Expanded ? 1 : 0;
        AddMotion(motion, _tab, "Width", _tab.Width, TopBarLayout.Width(_tokens, state.Expanded, _labelWidth), duration, dependent: true);
        AddMotion(motion, _cursor, "Opacity", _cursor.Opacity, CursorOpacity(state), duration);
        AddMotion(motion, _label, "Opacity", _label.Opacity, opacity, duration);
        _focusMotion?.Stop();
        ApplyFocus(state);
        _focusMotion = Start(motion, animate);
    }

    private double CursorOpacity(TopBarTabState state) => state.Expanded && _cursorShown ? 1 : 0;

    private static Storyboard? Start(Storyboard motion, bool animate)
    {
        if (!animate || motion.Children.Count == 0) return null;
        motion.Begin();
        return motion;
    }

    internal static void AddMotion(Storyboard motion, DependencyObject target,
        string property, double from, double to, int milliseconds, bool dependent = false)
    {
        if (from == to) return;
        if (dependent) UiResidency.NoteLayoutMotion(milliseconds);
        var animation = new DoubleAnimation
        {
            From = from,
            To = to,
            Duration = new Duration(TimeSpan.FromMilliseconds(milliseconds)),
            EasingFunction = new CubicEase { EasingMode = EasingMode.EaseInOut },
            EnableDependentAnimation = dependent,
        };
        Storyboard.SetTarget(animation, target);
        Storyboard.SetTargetProperty(animation, property);
        motion.Children.Add(animation);
    }

    /// <summary>The tab at its widest (focused, label shown), in epx: what a toast beside it must leave room for.</summary>
    internal double ExpandedWidth => TopBarLayout.Width(_tokens, true, _labelWidth);

    /// <summary>The wordmark's text (ui-components B.4 Top bar).</summary>
    internal const string WordmarkText = "BALE";

    /// <summary>The wordmark's text style: Inter bold at the body size, 2u of tracking.</summary>
    internal static void StyleWordmark(TextBlock wordmark)
    {
        var tokens = LayoutV2.Tokens;
        wordmark.FontFamily = LayoutV2.Inter;
        wordmark.FontSize = tokens.Body.Size;
        wordmark.FontWeight = FontWeights.Bold;
        wordmark.Foreground = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.TopBarWordmark));
        // The render uses 2u of tracking. XAML measures this as thousandths of an em.
        wordmark.CharacterSpacing = (int)Math.Round(1000 * (tokens.GapSmall / 2) / wordmark.FontSize);
    }

    internal static void ConfigureWordmark(TextBlock wordmark, Border shadow)
    {
        var tokens = LayoutV2.Tokens;
        StyleWordmark(wordmark);
        UiShadow.Attach(shadow, wordmark, new UiShadow.Settings(
            LayoutV2.FromArgb(LayoutColors.TopBarWordmarkShadow), (float)LayoutColors.TopBarWordmarkShadowOpacity,
            (float)tokens.TopBarWordmarkShadowBlur, OffsetY: 0));
    }
}
