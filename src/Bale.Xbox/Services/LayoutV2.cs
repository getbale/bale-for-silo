using Bale.Core.Browse;
using Bale.Core.Layout;
using Windows.UI;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Services;

/// <summary>What is left of XAML's own drawing: the window's colour and font, and the message that nothing could be drawn.</summary>
internal static class LayoutV2
{
    internal static LayoutTokens Tokens => LayoutTokens.Xbox;

    // The feeds request artwork in 1080p device pixels; layout tokens are in 540p effective pixels.
    internal static ArtworkWidths LandingArtwork => ArtworkWidths.Tv1080 with { Backdrop = (int)Math.Ceiling(Tokens.BackdropWidth * 2) };

    internal static SolidColorBrush Surface { get; } = new(Color.FromArgb(255, 12, 13, 16));
    // XAML buttons don't inherit the page font, so every v2 button label names Inter Variable (ui-spec §2.2, Font).
    internal static FontFamily Inter { get; } = new("ms-appx:///Assets/Fonts/InterVariable.ttf#Inter Variable");

    /// <summary>B.2 item 4: an error is laid out as an empty state, its message as the heading and Retry as the action.</summary>
    internal static void CentreError(Panel panel, TextBlock message, ButtonBase retry)
    {
        var tokens = Tokens;
        message.MaxWidth = tokens.ContentWidth;
        message.FontSize = tokens.Heading.Size;
        message.Height = tokens.Heading.LineHeight;
        message.LineHeight = tokens.Heading.LineHeight;
        message.LineStackingStrategy = LineStackingStrategy.BlockLineHeight;
        message.MaxLines = 1;
        message.TextWrapping = TextWrapping.NoWrap;
        message.TextTrimming = TextTrimming.CharacterEllipsis;
        message.FontFamily = Inter;
        message.FontWeight = Windows.UI.Text.FontWeights.SemiBold;
        message.Foreground = new SolidColorBrush(Colors.White);
        message.HorizontalAlignment = HorizontalAlignment.Center;
        message.TextAlignment = TextAlignment.Center;

        // Equal space above and below the text. Reserve the lower space for the action on its own, so the button never shifts
        // the text away from the screen centre.
        var layout = new Grid();
        layout.RowDefinitions.Add(new RowDefinition());
        layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        layout.RowDefinitions.Add(new RowDefinition());
        Grid.SetRow(message, 1);
        layout.Children.Add(message);

        SizePill(retry);
        retry.HorizontalAlignment = HorizontalAlignment.Center;
        retry.VerticalAlignment = VerticalAlignment.Top;
        retry.Margin = new Thickness(0, tokens.GapMedium, 0, 0);
        Grid.SetRow(retry, 2);
        layout.Children.Add(retry);
        panel.Children.Add(layout);
    }

    private static void SizePill(ButtonBase button)
    {
        button.FontFamily = Inter;
        button.FontSize = Tokens.Body.Size;
        button.Height = Tokens.PillHeight;
        button.MinHeight = 0;
        button.CornerRadius = new CornerRadius(Tokens.TabRadius);
        button.Padding = new Thickness(Tokens.GapMedium, 0, Tokens.GapMedium, 0);
    }
}
