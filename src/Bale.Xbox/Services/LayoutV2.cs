using Bale.Core.Browse;
using Bale.Core.Layout;
using Windows.UI;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Shapes;

namespace Bale.Xbox.Services;

internal static class LayoutV2
{
    internal static LayoutTokens Tokens => LayoutTokens.Xbox;

    internal static UiShadow.Settings FloatingSurfaceShadow
    {
        get
        {
            uint argb = LayoutColors.FloatingSurfaceShadow;
            return new(FromArgb(argb), (float)LayoutColors.FloatingSurfaceShadowOpacity,
                (float)Tokens.FloatingSurfaceShadowBlur, (float)Tokens.FloatingSurfaceShadowOffsetY);
        }
    }

    // The feeds request artwork in 1080p device pixels; layout tokens are in 540p effective pixels.
    internal static ArtworkWidths LandingArtwork => ArtworkWidths.Tv1080 with { Backdrop = (int)Math.Ceiling(Tokens.BackdropWidth * 2) };

    internal static RailSlotLayout Poster { get; } = RailSlotLayout.FromTokens(Tokens, Tokens.Poster);
    internal static RailSlotLayout Wide { get; } = RailSlotLayout.FromTokens(Tokens, Tokens.Wide);
    internal static RailSlotLayout Cast { get; } = RailSlotLayout.FromTokens(Tokens, Tokens.Cast);

    internal static SolidColorBrush Surface { get; } = new(Color.FromArgb(255, 12, 13, 16));
    internal static SolidColorBrush White { get; } = new(Colors.White);
    // XAML buttons don't inherit the page font, so every v2 button label names Inter Variable (ui-spec §2.2, Font).
    internal static FontFamily Inter { get; } = new("ms-appx:///Assets/Fonts/InterVariable.ttf#Inter Variable");
    private static readonly SolidColorBrush CaptionForeground = new(FromArgb(LayoutColors.CardCaption(focused: false)));
    private static readonly SolidColorBrush FocusedCaptionForeground = new(FromArgb(LayoutColors.CardCaption(focused: true)));
    private static readonly string[] CardCaptionNames = ["CaptionTitle", "CastName", "TrailerTitle"];
    private static readonly SolidColorBrush WatchedFill = new(Color.FromArgb(153, 0, 0, 0));

    internal static RailSlotLayout LandingSlots(CardShape shape) => shape == CardShape.Landscape ? Wide : Poster;

    internal static SolidColorBrush CaptionColor { get; } = new(FromArgb(LayoutColors.TextQuaternary));

    internal static void SizePill(ButtonBase button)
    {
        button.FontFamily = Inter;
        button.FontSize = Tokens.Body.Size;
        button.Height = Tokens.PillHeight;
        button.MinHeight = 0;
        button.CornerRadius = new CornerRadius(Tokens.TabRadius);
        button.Padding = new Thickness(Tokens.GapMedium, 0, Tokens.GapMedium, 0);
    }

    internal static Color FromArgb(uint argb) =>
        Color.FromArgb((byte)(argb >> 24), (byte)(argb >> 16), (byte)(argb >> 8), (byte)argb);

    internal static void SetLandingCaptionFocus(FrameworkElement root, bool focused)
    {
        if (root.FindName("CaptionTitle") is TextBlock title)
            title.Foreground = focused ? FocusedCaptionForeground : CaptionForeground;
    }

    internal static void TextLine(TextBlock text, LayoutText type, LayoutV2Setup? setup = null)
    {
        setup?.Remember(text, TextBlock.FontSizeProperty, FrameworkElement.HeightProperty, TextBlock.LineHeightProperty,
            TextBlock.LineStackingStrategyProperty, TextBlock.MaxLinesProperty, TextBlock.TextWrappingProperty,
            TextBlock.TextTrimmingProperty);
        text.FontSize = type.Size;
        text.Height = type.LineHeight;
        text.LineHeight = type.LineHeight;
        text.LineStackingStrategy = LineStackingStrategy.BlockLineHeight;
        text.MaxLines = 1;
        text.TextWrapping = TextWrapping.NoWrap;
        text.TextTrimming = TextTrimming.CharacterEllipsis;
    }

    internal static TextBlock ConfigureSynopsisButton(Button button, ControlTemplate template, Brush foreground)
    {
        var tokens = Tokens;
        button.Width = tokens.InfoBox.SynopsisWidth;
        button.Height = tokens.InfoBox.Synopsis.Height;
        button.HorizontalAlignment = HorizontalAlignment.Left;
        var synopsis = new TextBlock
        {
            Width = tokens.InfoBox.SynopsisWidth,
            HorizontalAlignment = HorizontalAlignment.Left,
            FontFamily = Inter,
            FontSize = tokens.Body.Size,
            LineHeight = tokens.Body.LineHeight,
            LineStackingStrategy = LineStackingStrategy.BlockLineHeight,
            Foreground = foreground,
            TextWrapping = TextWrapping.Wrap,
            MaxLines = LayoutTokens.SynopsisLines,
            TextTrimming = TextTrimming.WordEllipsis,
        };
        Button(button, template, synopsis, tokens.PosterRadius, fill: null, new Thickness(0));
        return synopsis;
    }

    internal static Grid ScreenCentredMessage(TextBlock heading, TextBlock hint, ButtonBase action, out StackPanel message)
    {
        var tokens = Tokens;
        message = new StackPanel { MaxWidth = tokens.ContentWidth, HorizontalAlignment = HorizontalAlignment.Center };
        TextLine(heading, tokens.Heading);
        heading.FontFamily = Inter;
        heading.FontWeight = Windows.UI.Text.FontWeights.SemiBold;
        heading.Foreground = White;
        heading.TextAlignment = TextAlignment.Center;
        heading.Margin = new Thickness(0);
        TextLine(hint, tokens.Caption);
        hint.FontFamily = Inter;
        hint.Foreground = CaptionColor;
        hint.TextAlignment = TextAlignment.Center;
        hint.Margin = TopGap(tokens.GapSmall);
        message.Children.Add(heading);
        message.Children.Add(hint);

        // Equal space above and below the text. Reserve the lower space for the action on its own,
        // so a button appearing or disappearing never shifts the text away from the screen centre.
        var layout = new Grid();
        layout.RowDefinitions.Add(new RowDefinition());
        layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        layout.RowDefinitions.Add(new RowDefinition());
        Grid.SetRow(message, 1);
        layout.Children.Add(message);

        SizePill(action);
        action.HorizontalAlignment = HorizontalAlignment.Center;
        action.VerticalAlignment = VerticalAlignment.Top;
        action.Margin = TopGap(tokens.GapMedium);
        Grid.SetRow(action, 2);
        layout.Children.Add(action);
        return layout;
    }

    // B.2 item 4: an error is laid out as an empty state, its message as the heading and Retry as the action. A second
    // action goes one S under the first.
    internal static void CentreError(Panel panel, TextBlock message, ButtonBase retry, ButtonBase? second = null)
    {
        panel.Children.Clear();
        var layout = ScreenCentredMessage(message, new TextBlock { Visibility = Visibility.Collapsed }, retry, out _);
        if (second is not null)
        {
            SizePill(second);
            second.HorizontalAlignment = HorizontalAlignment.Center;
            second.VerticalAlignment = VerticalAlignment.Top;
            second.Margin = TopGap(Tokens.GapMedium + Tokens.PillHeight + Tokens.GapSmall);
            Grid.SetRow(second, 2);
            layout.Children.Add(second);
        }
        panel.Children.Add(layout);
    }

    internal static Thickness TopGap(double gap) => new(0, gap, 0, 0);

    // Mixed-case labels sit on their optical centre (ui-spec §B.1): the normal line box, raised by the Inter metrics offset
    // through its bottom margin (LayoutTokens.ButtonLabelMarginBottom). TextLineBounds.Tight's cap-height box is not used.
    internal static void CenterButtonLabel(TextBlock label)
    {
        label.FontFamily = Inter;
        label.FontSize = Tokens.Body.Size;
        label.TextLineBounds = TextLineBounds.Full;
        label.Margin = new Thickness(0, 0, 0, Tokens.ButtonLabelMarginBottom);
        label.VerticalAlignment = VerticalAlignment.Center;
        label.TextWrapping = TextWrapping.NoWrap;
    }

    // The icon box is the body text size (6u), so its centre is the box centre, on the button's centre line.
    internal static StackPanel IconButtonContent(string glyph, TextBlock? label, Brush foreground)
    {
        var panel = new StackPanel
        {
            Orientation = Orientation.Horizontal,
            Spacing = Tokens.GapSmall,
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
        };
        panel.Children.Add(new FontIcon
        {
            Glyph = glyph, FontSize = Tokens.ButtonIconSize, Height = Tokens.ButtonIconSize, Foreground = foreground,
            VerticalAlignment = VerticalAlignment.Center,
        });
        if (label is not null)
        {
            CenterButtonLabel(label);
            label.Foreground = foreground;
            label.FontWeight = Windows.UI.Text.FontWeights.SemiBold;
            panel.Children.Add(label);
        }
        return panel;
    }

    internal static void Ring(Border ring, double corner)
    {
        ring.Margin = new Thickness(-Tokens.FocusReach);
        ring.BorderThickness = new Thickness(Tokens.FocusLine);
        ring.CornerRadius = new CornerRadius(corner + Tokens.FocusReach);
        ring.BorderBrush = White;
    }

    internal static Border Button(ButtonBase button, ControlTemplate template, UIElement content, double radius,
        Brush? fill, Thickness padding, LayoutV2Setup? setup = null)
    {
        setup?.Remember(button, FrameworkElement.MinWidthProperty, FrameworkElement.MinHeightProperty,
            Control.PaddingProperty, Control.UseSystemFocusVisualsProperty, Control.HorizontalContentAlignmentProperty,
            Control.VerticalContentAlignmentProperty, Control.TemplateProperty, ContentControl.ContentProperty);
        button.MinWidth = button.MinHeight = 0;
        button.Padding = new Thickness(0);
        button.UseSystemFocusVisuals = false;
        button.HorizontalContentAlignment = HorizontalAlignment.Stretch;
        button.VerticalContentAlignment = VerticalAlignment.Stretch;
        button.Template = template;
        var chrome = new Border { Background = fill, CornerRadius = new CornerRadius(radius), Child = content, Padding = padding };
        // Named for bale-debug.sh layout-check, which measures the visible ring; card templates own the name FocusRing.
        var ring = new Border { Name = "ButtonFocusRing", Opacity = 0, IsHitTestVisible = false };
        Ring(ring, radius);
        var layout = new Grid { Background = new SolidColorBrush(Colors.Transparent) };
        layout.Children.Add(chrome);
        layout.Children.Add(ring);
        button.Content = layout;
        void Focused(object sender, RoutedEventArgs args) => ring.Opacity = 1;
        void Blurred(object sender, RoutedEventArgs args) => ring.Opacity = 0;
        setup?.OnRollback(() =>
        {
            button.GotFocus -= Focused;
            button.LostFocus -= Blurred;
        });
        button.GotFocus += Focused;
        button.LostFocus += Blurred;
        return chrome;
    }

    internal static void PrepareCard(FrameworkElement root, RailSlotLayout slots)
    {
        var tokens = Tokens;
        var radius = slots == Poster ? tokens.PosterRadius : tokens.CardRadius;
        if (root.FindName("CardSurface") is Grid surface)
            surface.CornerRadius = new CornerRadius(radius);
        // The Explore all end card takes its row's card corners, like the title cards around it.
        if (root.FindName("ExploreAll") is Control explore)
            explore.CornerRadius = new CornerRadius(radius);
        if (root.FindName("FocusRing") is Border ring)
            Ring(ring, radius);
        if (root.FindName("EpisodeFocusRing") is Border episodeRing)
            Ring(episodeRing, radius);
        if (root.FindName("TrailerFocusRing") is Border trailerRing)
            Ring(trailerRing, radius);
        if (root.FindName("FocusRing") is Ellipse roundRing)
        {
            roundRing.Margin = new Thickness(-tokens.FocusReach);
            roundRing.StrokeThickness = tokens.FocusLine;
            roundRing.Stroke = White;
        }
        if (root.FindName("Art") is Grid art && slots == Cast)
        {
            art.Width = art.Height = tokens.Cast.ArtworkWidth;
            art.HorizontalAlignment = HorizontalAlignment.Left;
            art.Margin = new Thickness(tokens.Cast.ArtworkLeftOffset, 0, 0, 0);
        }
        if (root.FindName("ProgressTrack") is Grid progress)
        {
            progress.Margin = new Thickness(tokens.ProgressInset, 0, tokens.ProgressInset, tokens.ProgressInset - tokens.ProgressHeight);
            progress.Height = tokens.ProgressHeight;
            progress.Children[0].Visibility = progress.Children[1].Visibility = Visibility.Collapsed;
        }
        if (root.FindName("EpisodeWatched") is Border watched)
        {
            watched.Margin = new Thickness(tokens.GapMedium);
            watched.Width = watched.Height = tokens.WatchBadgeSize;
            watched.CornerRadius = new CornerRadius(tokens.WatchBadgeSize / 2);
            watched.Background = WatchedFill;
            watched.BorderThickness = new Thickness(0);
            if (watched.Child is FontIcon icon) icon.FontSize = tokens.WatchCheckSize;
        }
        if (root.FindName("FocusGlow") is UIElement glow)
            glow.Visibility = Visibility.Collapsed;

        foreach (var name in CardCaptionNames)
        {
            if (root.FindName(name) is TextBlock caption)
            {
                TextLine(caption, tokens.Body);
                caption.Foreground = CaptionForeground;
                caption.Opacity = 1;
            }
        }
        if (root.FindName("CastRole") is TextBlock role)
        {
            TextLine(role, tokens.Caption);
            role.Margin = new Thickness(0);
            role.TextAlignment = TextAlignment.Center;
        }
        if (root.FindName("CastName") is TextBlock castName)
        {
            castName.Margin = TopGap(tokens.GapSmall);
            castName.TextAlignment = TextAlignment.Center;
        }
        if (root.FindName("SecondaryCaption") is UIElement secondary)
            secondary.Visibility = Visibility.Collapsed;
        if (root.FindName("TrailerBody") is StackPanel trailer)
            trailer.Spacing = tokens.GapSmall;
        if (root is StackPanel stack && root.FindName("CaptionBlock") is StackPanel captionBlock)
        {
            stack.Spacing = tokens.GapSmall;
            captionBlock.Spacing = 0;
        }
    }
}
