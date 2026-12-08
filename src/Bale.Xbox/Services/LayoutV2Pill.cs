using System.Runtime.CompilerServices;
using Bale.Core.Layout;
using Windows.Foundation;
using Windows.UI;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Services;

/// <summary>B.4 selector pills. The template draws the inside cursor independently of selection.</summary>
internal sealed class LayoutV2Pill
{
    private const double SeasonUnwatchedOpacity = 0.45; // B.4 season tabs
    private static readonly ConditionalWeakTable<ButtonBase, LayoutV2Pill> Pills = new();
    private static readonly SolidColorBrush RestFill = Brush(LayoutColors.FillOnDark, LayoutColors.PillFillOpacity);
    private static readonly SolidColorBrush SelectedFill = Brush(LayoutColors.FillOnDark, LayoutColors.PillSelectedOpacity);
    private static readonly SolidColorBrush RestLabel = Brush(LayoutColors.TextPrimary, LayoutColors.PillLabelOpacity);
    private static readonly SolidColorBrush BrightLabel = Brush(LayoutColors.TextPrimary);
    private static readonly SolidColorBrush Cursor = Brush(LayoutColors.FocusRing);

    private readonly ButtonBase _button;
    private readonly TextBlock[] _labels;
    private readonly Action<Brush>? _drawFill;
    private bool _active;
    private double _watchedFraction;

    internal static LayoutV2Pill Attach(ButtonBase button, ControlTemplate template, params TextBlock[] labels)
    {
        return Attach(button, template, null, labels);
    }

    internal static LayoutV2Pill Attach(ButtonBase button, ControlTemplate template, Action<Brush>? drawFill, params TextBlock[] labels)
    {
        if (Pills.TryGetValue(button, out var pill)) return pill;
        pill = new LayoutV2Pill(button, template, drawFill, labels);
        Pills.Add(button, pill);
        return pill;
    }

    private LayoutV2Pill(ButtonBase button, ControlTemplate template, Action<Brush>? drawFill, TextBlock[] labels)
    {
        _button = button;
        _labels = labels;
        _drawFill = drawFill;
        var tokens = LayoutV2.Tokens;
        LayoutV2.SizePill(button);
        button.MinWidth = 0;
        button.CornerRadius = new CornerRadius(tokens.PillRadius);
        button.FontWeight = FontWeights.Normal;
        button.BorderBrush = Cursor;
        button.BorderThickness = new Thickness(tokens.FocusLine);
        button.UseSystemFocusVisuals = false;
        if (labels.Length == 0)
            button.Padding = new Thickness(tokens.GapMedium, 0, tokens.GapMedium, tokens.ButtonLabelMarginBottom);
        foreach (var label in labels)
        {
            LayoutV2.CenterButtonLabel(label);
            label.FontWeight = FontWeights.Normal;
        }

        if (button is ToggleButton toggle)
        {
            _active = toggle.IsChecked == true;
            toggle.RegisterPropertyChangedCallback(ToggleButton.IsCheckedProperty,
                (_, _) => SetActive(toggle.IsChecked == true));
        }
        button.GotFocus += (_, _) => UpdateLabel(focused: true);
        button.LostFocus += (_, _) => UpdateLabel(focused: false);
        Update();
        button.Template = template;
    }

    internal void SetActive(bool active)
    {
        if (_active == active) return;
        _active = active;
        Update();
    }

    internal void SetSeasonProgress(double watchedFraction)
    {
        if (_watchedFraction == watchedFraction) return;
        _watchedFraction = watchedFraction;
        Update();
    }

    private Brush Fill()
    {
        if (_watchedFraction <= 0) return _active ? SelectedFill : RestFill;

        // Compose black over the translucent pill before drawing the gradient. The existing
        // rounded Border clips both fills and leaves its cursor on top.
        double fill = _active ? LayoutColors.PillSelectedOpacity : LayoutColors.PillFillOpacity;
        double white = fill * (1 - SeasonUnwatchedOpacity);
        double alpha = white + SeasonUnwatchedOpacity;
        byte channel = (byte)Math.Round(255 * white / alpha);
        var normal = Color.FromArgb((byte)Math.Round(255 * fill), 255, 255, 255);
        var shade = Color.FromArgb((byte)Math.Round(255 * alpha), channel, channel, channel);
        return new LinearGradientBrush
        {
            StartPoint = new Point(0, 0),
            EndPoint = new Point(1, 0),
            GradientStops =
            {
                new GradientStop { Color = normal, Offset = 0 },
                new GradientStop { Color = normal, Offset = _watchedFraction },
                new GradientStop { Color = shade, Offset = _watchedFraction },
                new GradientStop { Color = shade, Offset = 1 },
            },
        };
    }

    private void Update()
    {
        if (_drawFill is null) _button.Background = Fill();
        else _drawFill(Fill());
        UpdateLabel(_button.FocusState != FocusState.Unfocused);
    }

    private void UpdateLabel(bool focused)
    {
        var brush = _active || focused ? BrightLabel : RestLabel;
        _button.Foreground = brush;
        foreach (var label in _labels) label.Foreground = brush;
    }

    private static SolidColorBrush Brush(uint argb, double opacity = 1) =>
        new(LayoutV2.FromArgb(argb)) { Opacity = opacity };
}
