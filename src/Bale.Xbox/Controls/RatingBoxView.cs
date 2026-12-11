using Bale.Core.Detail;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.Foundation;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Controls;

/// <summary>
/// ui-pages.md B.1 "Ratings on the metadata line" (owner 12-08): one score in a box of its source's colours
/// (colors.rating), sized by tokens.rating_box, the outline drawn inside the box's edge, the score in bold.
/// The box is its own surface, so it takes no text-on-artwork shadow.
/// </summary>
internal static class RatingBoxView
{
    internal static Border Create(RatingBox box, LayoutTokens tokens)
    {
        var colors = box.Colors;
        TextBlock Label(string score) => new()
        {
            Text = score,
            FontFamily = LayoutV2.Inter,
            FontWeight = FontWeights.Bold,
            FontSize = tokens.Caption.Size,
            // Inside the outline: a child taller than its slot is clipped.
            LineHeight = tokens.RatingBoxHeight - 2 * tokens.RatingBoxOutline,
            LineStackingStrategy = LineStackingStrategy.BlockLineHeight,
            TextWrapping = TextWrapping.NoWrap,
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
        };
        var text = Label(box.Text);
        text.Foreground = colors.InkGradient
            ? new LinearGradientBrush
            {
                StartPoint = new Point(0, 0.5),
                EndPoint = new Point(1, 0.5),
                GradientStops =
                {
                    new GradientStop { Color = LayoutV2.FromArgb(colors.Ink), Offset = 0 },
                    new GradientStop { Color = LayoutV2.FromArgb(colors.InkTo), Offset = 1 },
                },
            }
            : new SolidColorBrush(LayoutV2.FromArgb(colors.Ink));
        var border = new Border
        {
            Height = tokens.RatingBoxHeight,
            Padding = new Thickness(tokens.RatingBoxPaddingX, 0, tokens.RatingBoxPaddingX, 0),
            CornerRadius = new CornerRadius(tokens.RatingBoxRadius),
            Background = new SolidColorBrush(LayoutV2.FromArgb(colors.Fill)),
            BorderBrush = new SolidColorBrush(LayoutV2.FromArgb(colors.Outline)) { Opacity = colors.OutlineOpacity },
            BorderThickness = new Thickness(tokens.RatingBoxOutline),
            VerticalAlignment = VerticalAlignment.Center,
            IsHitTestVisible = false,
            Child = text,
        };
        if (box.WidthSample is { } sample)
        {
            var widest = Label(sample);
            widest.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
            border.MinWidth = widest.DesiredSize.Width + 2 * (tokens.RatingBoxPaddingX + tokens.RatingBoxOutline);
        }
        // Read as "IMDb 7.6" whether or not the box shows the name (DisplayRating.swift accessibilityText).
        AutomationProperties.SetName(border, $"{box.SourceName} {box.Score}");
        return border;
    }
}
