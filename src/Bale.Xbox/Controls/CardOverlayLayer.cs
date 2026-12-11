using System.Globalization;
using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.Foundation;
using Windows.UI;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Controls;

/// <summary>Silo's badge layer over a MediaCard. The parent fixes the artwork size before this measures.</summary>
/// <remarks>
/// Not drawn yet: the web's built-in badge icons (Lucide glyphs and brand marks such as Dolby Vision, HDR10, Atmos and
/// the rating-source logos), so a badge whose item asks for its icon shows its text label; uploaded overlay images are
/// drawn. request_status has no catalog value on cards, so it never shows.
/// </remarks>
public sealed partial class CardOverlayLayer : UserControl
{
    private static readonly FontFamily BadgeFont = new("ms-appx:///Assets/Fonts/PlusJakartaSans.ttf#Plus Jakarta Sans");
    private static readonly CardOverlayColor White = new(255, 255, 255);
    private static readonly CardOverlayColor Black = new(0, 0, 0);
    private readonly Grid _layer = new();
    private CardView? _card;

    public CardOverlayLayer()
    {
        Content = _layer;
        IsHitTestVisible = false;
        IsTabStop = false;
        UseLayoutRounding = false;
        SizeChanged += (_, _) => Render();
        DataContextChanged += (_, _) =>
        {
            if (IsLoaded) BindCard();
        };
        Loaded += (_, _) =>
        {
            MenuCardOverlays.Changed -= Render;
            MenuCardOverlays.Changed += Render;
            BindCard();
        };
        Unloaded += (_, _) =>
        {
            MenuCardOverlays.Changed -= Render;
            if (_card is not null) _card.PropertyChanged -= CardChanged;
            _card = null;
            _layer.Children.Clear();
        };
    }

    private void BindCard()
    {
        if (_card is not null) _card.PropertyChanged -= CardChanged;
        _card = DataContext as CardView;
        if (_card is not null) _card.PropertyChanged += CardChanged;
        Render();
    }

    private void CardChanged(object? sender, System.ComponentModel.PropertyChangedEventArgs args)
    {
        if (string.IsNullOrEmpty(args.PropertyName) || args.PropertyName == nameof(CardView.Card)) Render();
    }

    private void Render()
    {
        _layer.Children.Clear();
        if (_card is not { Width: > 0 } card || MenuCardOverlays.Current is not { } prefs) return;
        var badges = prefs.Resolve(card.Card.OverlayValues).ToLookup(badge => badge.Position);
        if (badges.Count == 0) return;
        var wide = card.Kind == MediaCardKind.HomeLandscape;
        var width = ActualWidth > 0 ? ActualWidth : card.Width;
        var metrics = CardOverlayMetrics.Measure(prefs.Preset, prefs.Style, width, wide,
            LayoutV2.Tokens.Poster.Width, XamlRoot?.RasterizationScale ?? RailSlotLayout.PixelScaleAt1080p);

        FrameworkElement Element(CardOverlayBadge badge, double limit, CardOverlayPosition? flush = null) =>
            CreateBadge(badge, prefs, metrics, Math.Max(0, limit), flush);

        var inset = metrics.EdgeInset;
        var topRight = inset + (wide ? 0 : metrics.StatusReserve);
        var top = badges[CardOverlayPosition.TopLeft].ToArray();
        var bottomLeft = badges[CardOverlayPosition.BottomLeft].ToArray();
        var bottomRight = badges[CardOverlayPosition.BottomRight].ToArray();

        if (prefs.Preset == CardOverlayPreset.Band)
        {
            AddBand(top, width - inset - topRight, metrics, HorizontalAlignment.Left, VerticalAlignment.Top, topRight,
                badge => Element(badge, width - inset - topRight));
            AddBand([.. bottomLeft, .. bottomRight], width - inset * 2, metrics,
                HorizontalAlignment.Center, VerticalAlignment.Bottom, inset, badge => Element(badge, width - inset * 2));
        }
        else
        {
            var topStack = new StackPanel
            {
                Margin = new Thickness(inset, inset, topRight, 0),
                HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top, Spacing = metrics.StackGap,
            };
            foreach (var badge in top) topStack.Children.Add(Element(badge, width - inset - topRight));
            if (topStack.Children.Count > 0) _layer.Children.Add(topStack);
            AddBottom(bottomLeft, bottomRight, width - 2 * inset, metrics, badge => Element(badge, width - 2 * inset));
        }

        AddRail(CardOverlayPosition.LeftEdge);
        AddRail(CardOverlayPosition.RightEdge);
        void AddRail(CardOverlayPosition position)
        {
            var left = position == CardOverlayPosition.LeftEdge;
            var flush = prefs.Preset is not (CardOverlayPreset.Minimal or CardOverlayPreset.Band);
            var margin = flush ? 0 : inset;
            var rail = new StackPanel
            {
                Margin = new Thickness(left ? margin : 0, 0, left ? 0 : margin, 0),
                HorizontalAlignment = left ? HorizontalAlignment.Left : HorizontalAlignment.Right,
                VerticalAlignment = VerticalAlignment.Center,
                Spacing = metrics.StackGap,
            };
            foreach (var badge in badges[position])
            {
                var element = Element(badge, width * 0.6, flush ? position : null);
                if (!left) element.HorizontalAlignment = HorizontalAlignment.Right;
                rail.Children.Add(element);
            }
            if (rail.Children.Count > 0) _layer.Children.Add(rail);
        }
    }

    private void AddBottom(CardOverlayBadge[] left, CardOverlayBadge[] right, double available, CardOverlayMetrics metrics,
        Func<CardOverlayBadge, FrameworkElement> element)
    {
        var levels = Math.Max(left.Length, right.Length);
        if (levels == 0) return;
        var bottom = new StackPanel
        {
            Margin = new Thickness(metrics.EdgeInset, 0, metrics.EdgeInset, metrics.EdgeInset),
            VerticalAlignment = VerticalAlignment.Bottom, Spacing = metrics.StackGap,
        };
        for (var i = 0; i < levels; i++)
        {
            var start = i >= levels - left.Length ? element(left[i + left.Length - levels]) : null;
            var end = i >= levels - right.Length ? element(right[i + right.Length - levels]) : null;
            if (start is not null && end is not null)
            {
                start.Measure(new Size(available, double.PositiveInfinity));
                end.Measure(new Size(available, double.PositiveInfinity));
                if (start.DesiredSize.Width + end.DesiredSize.Width + metrics.EdgeInset <= available)
                {
                    end.HorizontalAlignment = HorizontalAlignment.Right;
                    var pair = new Grid();
                    pair.Children.Add(start);
                    pair.Children.Add(end);
                    bottom.Children.Add(pair);
                    continue;
                }
            }
            if (start is not null) bottom.Children.Add(start);
            if (end is not null)
            {
                end.HorizontalAlignment = HorizontalAlignment.Right;
                bottom.Children.Add(end);
            }
        }
        _layer.Children.Add(bottom);
    }

    private void AddBand(CardOverlayBadge[] badges, double available, CardOverlayMetrics metrics, HorizontalAlignment horizontal,
        VerticalAlignment vertical, double right, Func<CardOverlayBadge, FrameworkElement> element)
    {
        var marks = new StackPanel { Orientation = Orientation.Horizontal, Spacing = metrics.StackGap, HorizontalAlignment = horizontal };
        var occupied = 0d;
        foreach (var badge in badges)
        {
            var mark = element(badge);
            mark.Measure(new Size(available, double.PositiveInfinity));
            var extra = mark.DesiredSize.Width + (marks.Children.Count > 0 ? 2 * metrics.StackGap + metrics.Scale : 0);
            if (marks.Children.Count > 0)
            {
                if (occupied + extra > available) break;
                marks.Children.Add(new Border
                {
                    Width = metrics.Scale, Height = metrics.FontSize, VerticalAlignment = VerticalAlignment.Center,
                    Background = Brush(new(255, 255, 255, 64)),
                });
            }
            marks.Children.Add(mark);
            occupied += extra;
        }
        if (marks.Children.Count == 0) return;
        var inset = metrics.EdgeInset;
        var top = vertical == VerticalAlignment.Top;
        var scrim = new LinearGradientBrush
        {
            StartPoint = new Point(0, top ? 0 : 1),
            EndPoint = new Point(0, top ? 1 : 0),
        };
        scrim.GradientStops.Add(new GradientStop { Offset = 0, Color = Color.FromArgb(191, 0, 0, 0) });
        scrim.GradientStops.Add(new GradientStop { Offset = 1, Color = Color.FromArgb(0, 0, 0, 0) });
        _layer.Children.Add(new Border
        {
            Child = marks, VerticalAlignment = vertical, Background = scrim,
            Padding = new Thickness(inset, top ? inset : 3 * inset, right, top ? 3 * inset : inset),
        });
    }

    private static FrameworkElement CreateBadge(CardOverlayBadge badge, CardOverlayPreferences prefs, CardOverlayMetrics m,
        double limit, CardOverlayPosition? flush)
    {
        var (fill, ink, outline) = ColorsFor(prefs, badge);
        var radius = m.Radius;
        var corners = flush switch
        {
            CardOverlayPosition.LeftEdge => new CornerRadius(0, radius, radius, 0),
            CardOverlayPosition.RightEdge => new CornerRadius(radius, 0, 0, radius),
            _ => new CornerRadius(radius),
        };
        var border = prefs.Preset == CardOverlayPreset.Square && prefs.Style?.BorderWidth is null && badge.Accent is not null
            ? new Thickness(2 * m.Scale, 0, 0, 0) : new Thickness(m.Border);

        var label = badge.IconImage is not null && badge.SourceMark is not null && prefs.Preset != CardOverlayPreset.Plate
            ? badge.SourceMark + " " + badge.Label : badge.Label;
        var text = Text(m, ink, label);
        var textHost = new Grid { MinHeight = m.FontSize, VerticalAlignment = VerticalAlignment.Center };
        textHost.Children.Add(text);
        if (m.TextShadow)
            UiShadow.Attach(textHost, text, new UiShadow.Settings(Colors.Black, 0.85f, (float)(2 * m.Scale), (float)m.Scale));

        FrameworkElement content = textHost;
        if (badge.SourceMark is { } source && prefs.Preset == CardOverlayPreset.Plate)
        {
            var chip = new Border
            {
                Child = Text(m, Black, source), Background = Brush(new(245, 197, 24)), CornerRadius = new CornerRadius(m.Scale),
                Padding = new Thickness(3 * m.Scale, 0, 3 * m.Scale, 0), VerticalAlignment = VerticalAlignment.Center,
            };
            var split = new StackPanel { Orientation = Orientation.Horizontal, Spacing = m.IconGap };
            split.Children.Add(chip);
            split.Children.Add(textHost);
            content = split;
        }

        if (ImageFor(prefs, badge.IconImage, m.IconSize, limit) is { } icon)
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = m.IconGap };
            row.Children.Add(icon);
            row.Children.Add(content);
            icon.ImageOpened += (_, _) => { if (!ReferenceEquals(label, badge.Label) && prefs.Preset != CardOverlayPreset.Plate)
                text.Text = m.Uppercase ? badge.Label.ToUpperInvariant() : badge.Label; };
            content = row;
        }

        var frame = new Border
        {
            Child = content, Background = Brush(fill), BorderBrush = Brush(outline), BorderThickness = border, CornerRadius = corners,
            Padding = new Thickness(m.PaddingInline, m.PaddingBlock, m.PaddingInline, m.PaddingBlock),
            MinHeight = m.Height, MaxWidth = limit, HorizontalAlignment = HorizontalAlignment.Left,
        };
        if (m.BoxShadow && fill.A != 0)
        {
            var shadow = new Windows.UI.Xaml.Shapes.Rectangle { RadiusX = radius, RadiusY = radius, Fill = Brush(fill) };
            frame.Background = null;
            var host = new Grid { HorizontalAlignment = HorizontalAlignment.Left, MaxWidth = limit };
            host.Children.Add(shadow);
            host.Children.Add(frame);
            UiShadow.Attach(host, shadow, new UiShadow.Settings(Colors.Black, 0.35f, (float)(6 * m.Scale), (float)(2 * m.Scale)));
            if (badge.ReplacementImage is null) return host;
            return ReplaceWhenLoaded(host, badge.ReplacementImage, prefs, m, limit);
        }
        return ReplaceWhenLoaded(frame, badge.ReplacementImage, prefs, m, limit);
    }

    private static FrameworkElement ReplaceWhenLoaded(FrameworkElement fallback, string? reference, CardOverlayPreferences prefs,
        CardOverlayMetrics metrics, double limit)
    {
        if (ImageFor(prefs, reference, (metrics.FontSize + 2 * metrics.PaddingBlock) * 1.6, limit) is not { } replacement)
            return fallback;
        var host = new Grid { HorizontalAlignment = HorizontalAlignment.Left, MaxWidth = limit };
        host.Children.Add(fallback);
        host.Children.Add(replacement);
        replacement.ImageOpened += (_, _) => fallback.Visibility = Visibility.Collapsed;
        replacement.ImageFailed += (_, _) => fallback.Visibility = Visibility.Visible;
        return host;
    }

    private static Image? ImageFor(CardOverlayPreferences prefs, string? reference, double height, double limit)
    {
        if (reference is null || !prefs.Images.TryGetValue(reference, out var recipe) || Session.Client is not { } client)
            return null;
        var aspect = recipe is { Width: > 0, Height: > 0 } ? (double)recipe.Width / recipe.Height : 1;
        var width = Math.Min(limit, height * aspect);
        if (!(width > 0)) return null;
        var art = new Image
        {
            Width = width, Height = height, Stretch = Stretch.Uniform,
            VerticalAlignment = VerticalAlignment.Center, Visibility = Visibility.Collapsed,
        };
        art.ImageOpened += (_, _) => art.Visibility = Visibility.Visible;
        art.ImageFailed += (_, _) => art.Visibility = Visibility.Collapsed;
        art.Source = Artwork.Load(new Uri(client.Server.AbsoluteUri.TrimEnd('/') + "/api/v2/overlay-images/" + reference),
            (int)Math.Ceiling(width), (int)Math.Ceiling(height), kind: "overlay");
        return art;
    }

    private static TextBlock Text(CardOverlayMetrics m, CardOverlayColor ink, string label) => new()
    {
        Text = m.Uppercase ? label.ToUpperInvariant() : label,
        FontFamily = BadgeFont,
        FontWeight = new FontWeight { Weight = (ushort)m.Weight },
        FontSize = m.FontSize, CharacterSpacing = m.Tracking,
        // Caps centred (ui-spec §2.3 rule 5): the normal line box, pulled into a FontSize-tall box by the font's metrics.
        // BlockLineHeight with Tight bounds left the capitals about 1 px low at 1080p.
        TextLineBounds = TextLineBounds.Full, Margin = new Thickness(0, m.TextMarginTop, 0, m.TextMarginBottom),
        IsTextScaleFactorEnabled = false, VerticalAlignment = VerticalAlignment.Top,
        TextTrimming = TextTrimming.CharacterEllipsis, Foreground = Brush(ink),
    };

    internal static (CardOverlayColor Fill, CardOverlayColor Text, CardOverlayColor Border) ColorsFor(
        CardOverlayPreferences prefs, CardOverlayBadge badge)
    {
        var accent = CardOverlayColor.Parse(badge.Accent);
        var tintFill = prefs.Preset is CardOverlayPreset.Classic or CardOverlayPreset.Pill or CardOverlayPreset.Vibrant;
        var tintBorder = prefs.Preset is CardOverlayPreset.Square or CardOverlayPreset.Plate;
        var tintText = prefs.Preset is CardOverlayPreset.Minimal or CardOverlayPreset.Square or CardOverlayPreset.Band;
        var fill = prefs.Preset switch
        {
            CardOverlayPreset.Minimal or CardOverlayPreset.Band => default,
            CardOverlayPreset.Vibrant => accent ?? new(220, 220, 220, 242),
            CardOverlayPreset.Pill => accent is { } pill ? new CardOverlayColor(20, 20, 30, 179).Tint(pill, 0.20) : new(20, 20, 30, 179),
            CardOverlayPreset.Square => new(0, 0, 0, 204),
            CardOverlayPreset.Plate => new(0, 0, 0, 184),
            _ => accent is { } classic ? new CardOverlayColor(0, 0, 0, 153).Tint(classic, 0.28) : new(0, 0, 0, 153),
        };
        var text = tintText && accent is { } type ? type : prefs.Preset == CardOverlayPreset.Vibrant ? fill.ReadableText
            : prefs.Preset == CardOverlayPreset.Minimal ? new(255, 255, 255, 217) : White;
        var outline = tintBorder && accent is { } edge
            ? prefs.Preset == CardOverlayPreset.Plate ? default(CardOverlayColor).Tint(edge, 0.45) : edge
            : new CardOverlayColor(255, 255, 255, prefs.Preset == CardOverlayPreset.Plate ? (byte)26 : (byte)38);

        var customFill = CardOverlayColor.Parse(prefs.Style?.Background);
        var solid = customFill is { A: >= 128 };
        var accentText = accent is { } color && prefs.Preset is CardOverlayPreset.Minimal or CardOverlayPreset.Band
            && (!solid || color.Contrast(customFill!.Value) >= 3);
        if (customFill is { } background)
        {
            fill = accent is { } tint && (tintFill || tintText && !accentText && !tintBorder)
                ? background.Tint(tint, 0.30) : background;
        }
        if (!accentText)
            text = CardOverlayColor.Parse(prefs.Style?.TextColor) ?? (solid ? customFill!.Value.ReadableText
                : tintFill && customFill is not null ? White : text);
        if (!(tintBorder && accent is not null))
            outline = CardOverlayColor.Parse(prefs.Style?.BorderColor) ?? outline;
        return (fill, text, outline);
    }

    private static SolidColorBrush Brush(CardOverlayColor color) =>
        new(Color.FromArgb(color.A, color.R, color.G, color.B));

#if DEBUG_SERVER
    internal static string Describe()
    {
        var prefs = MenuCardOverlays.Current;
        if (prefs is null) return "overlays source=pending\n";
        var output = $"overlays source={prefs.Source} enabled={prefs.Enabled} preset={prefs.Preset.ToString().ToLowerInvariant()}\n"
            + $"document={prefs.SourceDocument ?? "null"}\n";
        var focused = Windows.UI.Xaml.Input.FocusManager.GetFocusedElement() as DependencyObject;
        CardOverlayLayer? layer = null;
        for (var node = focused; node is not null; node = VisualTreeHelper.GetParent(node))
        {
            if (node is not ContentControl { Content: CardView }) continue;
            layer = Rail.FindChild<CardOverlayLayer>(node);
            if (layer is not null) break;
        }
        if (layer is null && Window.Current.Content is { } root) layer = Rail.FindChild<CardOverlayLayer>(root);
        var poster = LayoutV2.Tokens.Poster.Width;
        var raster = layer?.XamlRoot?.RasterizationScale ?? RailSlotLayout.PixelScaleAt1080p;
        output += Sizes("poster", poster, false) + Sizes("wide", LayoutV2.Tokens.Wide.Width, true);
        if (layer?._card is not { } card) return output;
        output += Sizes("displayed", layer.ActualWidth > 0 ? layer.ActualWidth : card.Width, card.Kind == MediaCardKind.HomeLandscape);
        var badges = prefs.Resolve(card.Card.OverlayValues).ToLookup(badge => badge.Position);
        foreach (var position in Enum.GetValues<CardOverlayPosition>())
            output += $"{position}: {string.Join(", ", badges[position].Select(badge => $"{badge.Id}={badge.Label}"))}\n";
        return output;

        string Sizes(string shape, double width, bool wide)
        {
            var m = CardOverlayMetrics.Measure(prefs.Preset, prefs.Style, width, wide, poster, raster);
            return string.Create(CultureInfo.InvariantCulture, $"{shape} width={width:0.##} scale={m.Scale:0.####} font={m.FontSize:0.##} weight={m.Weight} tracking={m.Tracking / 1000d:0.###} line={m.FontSize:0.##} height={m.Height:0.##} pad={m.PaddingInline:0.##}x{m.PaddingBlock:0.##} border={m.Border:0.##} gap={m.StackGap:0.##} inset={m.EdgeInset:0.##} radius={m.Radius:0.##}\n");
        }
    }
#endif
}
