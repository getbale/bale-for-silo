using System.Numerics;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.Foundation;
using Windows.UI.Composition;
using Windows.UI.ViewManagement;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Media;
using Path = Windows.UI.Xaml.Shapes.Path;

namespace Bale.Xbox.Controls;

public sealed partial class LibraryBrowseOverlay
{
    private static readonly SolidColorBrush AzPrimary = new(LayoutV2.FromArgb(LayoutColors.TextPrimary));
    private static readonly SolidColorBrush AzSecondary = new(LayoutV2.FromArgb(LayoutColors.TextSecondary));
    private static readonly SolidColorBrush AzHighlightText = new(LayoutV2.FromArgb(LayoutColors.FocusedText));
    private static readonly SolidColorBrush AzHighlightFill = new(LayoutV2.FromArgb(LayoutColors.FocusedFill));

    private static readonly string[] AzLetters =
        ["All", "#", .. Enumerable.Range('A', 26).Select(letter => ((char)letter).ToString())];

    private Grid? _azSurface;
    private Canvas? _azColumn;
    private sealed record AzEntry(Visual Position, Border Chip, Visual ChipSize, Visual TextSize, TextBlock? Label, Path? Glyph);

    private readonly List<AzEntry> _azEntries = [];
    private readonly UISettings _azSettings = new();
    private int _azChosen;
    private int _azHighlight;
    private AzColumnRow[]? _azRows;
    private CompositionScopedBatch? _azFade;

    internal event Action? AlphabetClosed;
    internal event Action<LibraryBrowseFilter>? AlphabetPicked;
    internal bool IsAlphabetOpen => AzFocus.Visibility == Visibility.Visible;

    internal Grid CreateAzSurface()
    {
        var tokens = LayoutV2.Tokens;
        var black = LayoutV2.FromArgb(LayoutColors.Scrim);
        var clear = black;
        clear.A = 0;
        black.A = (byte)Math.Round(byte.MaxValue * LayoutColors.AzScrimOpacity);
        var scrim = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(1, 0) };
        scrim.GradientStops.Add(new GradientStop { Color = clear, Offset = tokens.AzScrimStart / tokens.Platform.Width });
        scrim.GradientStops.Add(new GradientStop { Color = black, Offset = tokens.AzColumnLeft / tokens.Platform.Width });
        scrim.GradientStops.Add(new GradientStop { Color = black, Offset = 1 });

        _azSurface = new Grid { Background = scrim, Visibility = Visibility.Collapsed, IsHitTestVisible = false };
        _azColumn = new Canvas
        {
            Width = tokens.AzColumnWidth,
            Margin = new Thickness(tokens.AzColumnLeft, 0, 0, 0),
            HorizontalAlignment = HorizontalAlignment.Left,
        };
        _azSurface.Children.Add(_azColumn);
        ElementCompositionPreview.GetElementVisual(_azSurface).Opacity = 0;
        return _azSurface;
    }

    internal bool OpenAlphabet()
    {
        if (!CanChooseLetter || _azSurface is null || _source is not { } source || IsOpen) return false;

        EnsureAzEntries();
        // Roku AlphabetRail.bs enters on the chosen letter, otherwise All.
        // No prefix means All, the default: it is the chosen entry then (ui-spec B.2.3).
        var prefix = source.Query.Filter.NamePrefix switch { null => "All", "0-9" => "#", var chosen => chosen };
        _azChosen = Array.IndexOf(AzLetters, prefix);
        SetAzHighlight(Math.Max(0, _azChosen), animate: false);
        AzFocus.Visibility = Visibility.Visible;
        AzFocus.Focus(FocusState.Programmatic);
        OpenChanged?.Invoke(true);
        FocusRetry.Until(AzFocus, () => !IsAlphabetOpen || AzFocus.Focus(FocusState.Programmatic));
        _azSurface.Visibility = Visibility.Visible;
        FadeAzSurface();
        return true;
    }

    private void EnsureAzEntries()
    {
        if (_azColumn is not { } column || _azEntries.Count > 0) return;
        var tokens = LayoutV2.Tokens;
        foreach (var letter in AzLetters)
        {
            var entry = new Grid { Width = tokens.AzColumnWidth, Height = tokens.AzHighlightText.LineHeight };
            var chip = new Border { CornerRadius = new CornerRadius(tokens.AzChipRadius), Background = AzHighlightFill };
            var text = new Grid();
            entry.Children.Add(chip);
            entry.Children.Add(text);
            TextBlock? label = null;
            Path? glyph = null;
            if (letter == "All")
            {
                // Match the Browse glyph in ShellPage.xaml, including the margin in its 24-unit box.
                var geometry = new GeometryGroup();
                geometry.Children.Add(new RectangleGeometry { Rect = new Rect(3, 3, 8, 8) });
                geometry.Children.Add(new RectangleGeometry { Rect = new Rect(13, 3, 8, 8) });
                geometry.Children.Add(new RectangleGeometry { Rect = new Rect(3, 13, 8, 8) });
                geometry.Children.Add(new RectangleGeometry { Rect = new Rect(13, 13, 8, 8) });
                glyph = new Path { Data = geometry, Stretch = Stretch.None };
                var canvas = new Canvas { Width = 24, Height = 24 };
                canvas.Children.Add(glyph);
                var glyphBox = new Viewbox
                {
                    Child = canvas,
                    Width = tokens.AzHighlightText.Size * LayoutTokens.AzGlyphBox,
                    Height = tokens.AzHighlightText.Size * LayoutTokens.AzGlyphBox,
                    Stretch = Stretch.Uniform,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                text.Children.Add(glyphBox);
                AutomationProperties.SetName(entry, "All");
            }
            else
            {
                label = new TextBlock
                {
                    Text = letter,
                    FontFamily = LayoutV2.Inter,
                    FontSize = tokens.AzHighlightText.Size,
                    TextAlignment = TextAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                    TextLineBounds = TextLineBounds.Tight,
                };
                text.Children.Add(label);
            }
            column.Children.Add(entry);
            ElementCompositionPreview.SetIsTranslationEnabled(entry, true);
            var position = ElementCompositionPreview.GetElementVisual(entry);
            var chipSize = ElementCompositionPreview.GetElementVisual(chip);
            var textSize = ElementCompositionPreview.GetElementVisual(text);
            chipSize.CenterPoint = textSize.CenterPoint =
                new Vector3((float)(entry.Width / 2), (float)(entry.Height / 2), 0);
            _azEntries.Add(new AzEntry(position, chip, chipSize, textSize, label, glyph));
        }
    }

    private XamlFocusRouter.Binding RouterAzColumn() =>
        new(new FocusZone(FocusMap.GridAlphabet, AzColumnLayout.EntryCount, Layout: FocusZoneLayout.Vertical)
            {
                Left = FocusEdge.Named(AlphabetBack),
                EntryRule = FocusEntryRule.Named,
                NamedItem = _azHighlight,
            },
            source => XamlFocusRouter.Within(source, AzFocus) ? _azHighlight : null,
            (index, _, _) => SetAzHighlight(index, animate: true));

    private void SetAzHighlight(int index, bool animate)
    {
        var tokens = LayoutV2.Tokens;
        var previous = _azHighlight;
        var oldRows = _azRows;
        _azHighlight = index;
        AutomationProperties.SetName(AzFocus, AzLetters[index]);
        var rows = _azRows = AzColumnLayout.Rows(tokens, index);
        var accent = new SolidColorBrush(LayoutV2.FromArgb(ProfileAccent.Text));
        var compositor = _azEntries[0].Position.Compositor;
        using var easing = compositor.CreateCubicBezierEasingFunction(new Vector2(1f / 3, 1), new Vector2(2f / 3, 1));
        using var motion = compositor.CreateVector3KeyFrameAnimation();
        motion.Duration = LayoutTokens.AzMagnificationDuration;
        motion.InsertExpressionKeyFrame(0, "this.StartingValue");
        animate &= _azSettings.AnimationsEnabled;

        for (int row = 0; row < rows.Length; row++)
        {
            var entry = _azEntries[row];
            var target = rows[row];
            var size = target.Text;
            var translation = new Vector3(0, (float)(target.Top + (size.LineHeight - tokens.AzHighlightText.LineHeight) / 2), 0);
            if (!animate || oldRows is null || oldRows[row] != target)
            {
                // The XAML tree stays at one size. Composition interpolates from the displayed values
                // if another key arrives during the 100 ms magnification.
                if (animate)
                {
                    motion.InsertKeyFrame(1, translation, easing);
                    entry.Position.Properties.StartAnimation("Translation", motion);
                }
                else
                {
                    entry.Position.Properties.StopAnimation("Translation");
                    entry.Position.Properties.InsertVector3("Translation", translation);
                }
            }

            if (animate && oldRows is not null && oldRows[row].Text == size && row != previous && row != index) continue;
            var highlighted = row == index;
            var chosen = row == _azChosen;
            entry.Chip.Opacity = highlighted ? 1 : 0;
            var foreground = highlighted ? AzHighlightText : chosen ? accent : Math.Abs(row - index) switch
            {
                1 => AzPrimary,
                2 => AzSecondary,
                _ => LayoutV2.CaptionColor,
            };
            if (entry.Label is { } label)
            {
                label.FontWeight = highlighted || chosen ? FontWeights.Bold : FontWeights.Medium;
                label.Foreground = foreground;
            }
            if (entry.Glyph is { } glyph) glyph.Fill = foreground;

            var textScale = (float)(size.Size / tokens.AzHighlightText.Size);
            var chipScale = (float)(size.LineHeight / tokens.AzHighlightText.LineHeight);
            SetAzScale(entry.TextSize, new Vector3(textScale, textScale, 1), animate, motion, easing);
            SetAzScale(entry.ChipSize, new Vector3(1, chipScale, 1), animate, motion, easing);
        }
    }

    private static void SetAzScale(Visual visual, Vector3 scale, bool animate, Vector3KeyFrameAnimation motion,
        CompositionEasingFunction easing)
    {
        if (animate)
        {
            motion.InsertKeyFrame(1, scale, easing);
            visual.StartAnimation(nameof(Visual.Scale), motion);
        }
        else
        {
            visual.StopAnimation(nameof(Visual.Scale));
            visual.Scale = scale;
        }
    }

    private void OnAzSelect(object sender, RoutedEventArgs e)
    {
        if (!IsAlphabetOpen || _source is not { } source) return;
        var filter = source.Query.Filter.SelectPrefix(AzLetters[_azHighlight]);
        CloseAlphabet(restore: false);
        AlphabetPicked?.Invoke(filter);
    }

    internal void CloseAlphabet(bool restore = true, bool animate = true)
    {
        if (!IsAlphabetOpen) return;
        AzFocus.Visibility = Visibility.Collapsed;
        OpenChanged?.Invoke(false);
        if (animate) FadeAzSurface();
        else ResetAzMotion();
        if (restore) AlphabetClosed?.Invoke();
    }

    private void FadeAzSurface()
    {
        if (_azSurface is not { } surface) return;
        _azFade?.Dispose();
        _azFade = null;
        var visual = ElementCompositionPreview.GetElementVisual(surface);
        var isOpen = IsAlphabetOpen;
        if (!_azSettings.AnimationsEnabled)
        {
            visual.StopAnimation(nameof(Visual.Opacity));
            visual.Opacity = isOpen ? 1 : 0;
            if (!isOpen) surface.Visibility = Visibility.Collapsed;
            return;
        }

        var compositor = visual.Compositor;
        using var fade = compositor.CreateScalarKeyFrameAnimation();
        fade.InsertExpressionKeyFrame(0, "this.StartingValue");
        fade.InsertKeyFrame(1, isOpen ? 1 : 0);
        fade.Duration = LayoutTokens.AzFadeDuration;
        var batch = _azFade = compositor.CreateScopedBatch(CompositionBatchTypes.Animation);
        batch.Completed += (_, _) =>
        {
            if (!ReferenceEquals(_azFade, batch)) return;
            _azFade = null;
            batch.Dispose();
            if (!isOpen) surface.Visibility = Visibility.Collapsed;
        };
        visual.StartAnimation(nameof(Visual.Opacity), fade);
        batch.End();
    }

    private void ResetAzMotion()
    {
        _azFade?.Dispose();
        _azFade = null;
        if (_azSurface is not { } surface) return;
        var visual = ElementCompositionPreview.GetElementVisual(surface);
        visual.StopAnimation(nameof(Visual.Opacity));
        visual.Opacity = 0;
        surface.Visibility = Visibility.Collapsed;
    }
}
