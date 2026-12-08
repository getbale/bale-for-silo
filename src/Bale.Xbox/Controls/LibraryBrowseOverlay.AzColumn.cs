using System.Diagnostics;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.Foundation;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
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
    private readonly List<(Border Border, TextBlock? Label, Viewbox? GlyphBox, Path? Glyph)> _azEntries = [];
    private int _azChosen;
    private int _azHighlight;
    private AzColumnRow[]? _azFrom;
    private AzColumnRow[]? _azTo;
    private AzColumnRow[]? _azDisplayed;
    private readonly Stopwatch _azResize = new();
    private readonly Stopwatch _azFade = new();
    private double _azFadeFrom;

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

        _azSurface = new Grid { Background = scrim, Visibility = Visibility.Collapsed, Opacity = 0, IsHitTestVisible = false };
        _azColumn = new Canvas
        {
            Width = tokens.AzColumnWidth,
            Margin = new Thickness(tokens.AzColumnLeft, 0, 0, 0),
            HorizontalAlignment = HorizontalAlignment.Left,
        };
        _azSurface.Children.Add(_azColumn);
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
            var entry = new Border { Width = tokens.AzColumnWidth };
            if (letter == "All")
            {
                // Match the Browse glyph in ShellPage.xaml, including the margin in its 24-unit box.
                var geometry = new GeometryGroup();
                geometry.Children.Add(new RectangleGeometry { Rect = new Rect(3, 3, 8, 8) });
                geometry.Children.Add(new RectangleGeometry { Rect = new Rect(13, 3, 8, 8) });
                geometry.Children.Add(new RectangleGeometry { Rect = new Rect(3, 13, 8, 8) });
                geometry.Children.Add(new RectangleGeometry { Rect = new Rect(13, 13, 8, 8) });
                var glyph = new Path { Data = geometry, Stretch = Stretch.None };
                var canvas = new Canvas { Width = 24, Height = 24 };
                canvas.Children.Add(glyph);
                var glyphBox = new Viewbox
                {
                    Child = canvas,
                    Stretch = Stretch.Uniform,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                entry.Child = glyphBox;
                AutomationProperties.SetName(entry, "All");
                _azEntries.Add((entry, null, glyphBox, glyph));
            }
            else
            {
                var label = new TextBlock
                {
                    Text = letter,
                    FontFamily = LayoutV2.Inter,
                    TextAlignment = TextAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                    TextLineBounds = TextLineBounds.Tight,
                };
                entry.Child = label;
                _azEntries.Add((entry, label, null, null));
            }
            column.Children.Add(entry);
        }
        _azDisplayed = new AzColumnRow[_azEntries.Count];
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
        _azHighlight = index;
        AzFocus.Content = AzLetters[index];
        _azTo = AzColumnLayout.Rows(LayoutV2.Tokens, index);
        var accent = new SolidColorBrush(LayoutV2.FromArgb(ProfileAccent.Text));
        for (int row = 0; row < _azEntries.Count; row++)
        {
            var (entry, label, _, glyph) = _azEntries[row];
            var highlighted = row == index;
            var chosen = row == _azChosen;
            entry.Background = highlighted ? AzHighlightFill : null;
            var foreground = highlighted ? AzHighlightText : chosen ? accent : Math.Abs(row - index) switch
            {
                1 => AzPrimary,
                2 => AzSecondary,
                _ => LayoutV2.CaptionColor,
            };
            if (label is not null)
            {
                label.FontWeight = highlighted || chosen ? FontWeights.Bold : FontWeights.Medium;
                label.Foreground = foreground;
            }
            if (glyph is not null) glyph.Fill = foreground;
        }

        if (animate)
        {
            _azFrom = _azDisplayed?.ToArray();
            _azResize.Restart();
            SubscribeAzMotion();
        }
        else
        {
            _azResize.Reset();
            _azFrom = null;
            DrawAzRows(1);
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
        _azFadeFrom = _azSurface?.Opacity ?? 0;
        _azFade.Restart();
        SubscribeAzMotion();
    }

    private void SubscribeAzMotion()
    {
        CompositionTarget.Rendering -= OnAzRendering;
        CompositionTarget.Rendering += OnAzRendering;
    }

    private void OnAzRendering(object? sender, object args)
    {
        if (_azFade.IsRunning && _azSurface is { } surface)
        {
            double fraction = Math.Min(1, _azFade.Elapsed / LayoutTokens.AzFadeDuration);
            surface.Opacity = Lerp(_azFadeFrom, IsAlphabetOpen ? 1 : 0, fraction);
            if (fraction >= 1)
            {
                _azFade.Reset();
                if (!IsAlphabetOpen) surface.Visibility = Visibility.Collapsed;
            }
        }

        if (_azResize.IsRunning)
        {
            double fraction = Math.Min(1, _azResize.Elapsed / LayoutTokens.AzMagnificationDuration);
            DrawAzRows(1 - Math.Pow(1 - fraction, 3));
            if (fraction >= 1) _azResize.Reset();
        }

        if (!_azFade.IsRunning && !_azResize.IsRunning)
            CompositionTarget.Rendering -= OnAzRendering;
    }

    private void DrawAzRows(double fraction)
    {
        if (_azTo is not { } target || _azDisplayed is not { } displayed) return;
        var from = _azFrom ?? target;
        for (int index = 0; index < target.Length; index++)
        {
            var top = Lerp(from[index].Top, target[index].Top, fraction);
            var height = Lerp(from[index].Text.LineHeight, target[index].Text.LineHeight, fraction);
            var size = Lerp(from[index].Text.Size, target[index].Text.Size, fraction);
            var (entry, label, glyphBox, _) = _azEntries[index];
            Canvas.SetTop(entry, top);
            entry.Height = height;
            if (index == _azHighlight)
                entry.CornerRadius = new CornerRadius(Math.Min(height / 2, LayoutV2.Tokens.AzChipRadius));
            if (label is not null) label.FontSize = size;
            if (glyphBox is not null)
                glyphBox.Width = glyphBox.Height = size * LayoutTokens.AzGlyphBox;
            displayed[index] = new(top, new(size, height));
        }
    }

    private void ResetAzMotion()
    {
        CompositionTarget.Rendering -= OnAzRendering;
        _azFade.Reset();
        _azResize.Reset();
        if (_azSurface is not { } surface) return;
        surface.Opacity = 0;
        surface.Visibility = Visibility.Collapsed;
    }

    private static double Lerp(double from, double to, double fraction) => from + (to - from) * fraction;
}
