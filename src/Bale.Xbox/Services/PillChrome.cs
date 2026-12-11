using Bale.Core.Layout;
using Bale.Xbox.Views;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Services;

/// <summary>A labelled button-height pill (ui-components.md B.4): pill fill at rest; white with dark ink when focused.</summary>
internal sealed class PillButton
{
    private static readonly SolidColorBrush RestFill = PillChrome.Brush(LayoutColors.FillOnDark, LayoutColors.PillFillOpacity);
    private static readonly SolidColorBrush FocusedFill = PillChrome.Brush(LayoutColors.FocusedFill);
    private static readonly SolidColorBrush FocusedInk = PillChrome.Brush(LayoutColors.FocusedText);
    private static readonly SolidColorBrush DestructiveInk = PillChrome.Brush(LayoutColors.DestructiveOnDark);
    private static readonly SolidColorBrush FocusedDestructiveInk = PillChrome.Brush(LayoutColors.DestructiveOnLight);

    private readonly Button _button;
    private readonly Border _surface;
    private readonly TextBlock? _label;
    // A Path takes its ink when it is made, so a label's icon has one for each state.
    private readonly Viewbox? _restIcon;
    private readonly Viewbox? _focusedIcon;
    private readonly bool _destructive;
    private string? _icon;
    private bool _focused;

    /// <summary>Takes the button's label from its Content. An icon goes before the label.</summary>
    internal static PillButton Labelled(Button button, ControlTemplate template, string? icon = null, bool destructive = false)
    {
        var label = new TextBlock { FontWeight = FontWeights.SemiBold };
        LayoutV2.CenterButtonLabel(label);
        var text = button.Content as string ?? string.Empty;
        var gap = LayoutV2.Tokens.GapMedium;
        var pill = new PillButton(button, template, label, new Thickness(gap, 0, gap, 0), icon, destructive) { Text = text };
        return pill;
    }

    /// <summary>A round button holding one Lucide icon.</summary>
    internal static PillButton Round(Button button, ControlTemplate template, string icon)
    {
        button.Width = LayoutV2.Tokens.ButtonHeight;
        return new PillButton(button, template, null, new Thickness(0)) { Icon = icon };
    }

    private PillButton(Button button, ControlTemplate template, TextBlock? label, Thickness padding,
        string? labelIcon = null, bool destructive = false)
    {
        _button = button;
        _label = label;
        _destructive = destructive;
        button.Height = LayoutV2.Tokens.ButtonHeight;
        UIElement content = label ?? new TextBlock();
        if (labelIcon is not null && label is not null)
        {
            _restIcon = Glyph(destructive ? LayoutColors.DestructiveOnDark : LayoutColors.TextPrimary);
            _focusedIcon = Glyph(destructive ? LayoutColors.DestructiveOnLight : LayoutColors.FocusedText);
            var icons = new Grid { VerticalAlignment = VerticalAlignment.Center };
            icons.Children.Add(_restIcon);
            icons.Children.Add(_focusedIcon);
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = LayoutV2.Tokens.GapSmall };
            row.Children.Add(icons);
            row.Children.Add(label);
            content = row;

            Viewbox Glyph(uint ink) => LucideIcon.Create(labelIcon, SignInLayout.Xbox.IconSize, ink: PillChrome.Ink(ink));
        }
        _surface = LayoutV2.Button(button, template, content, LayoutV2.Tokens.ButtonRadius, RestFill, padding);
        button.GotFocus += (_, _) => Paint(focused: true);
        button.LostFocus += (_, _) => Paint(focused: false);
        Paint(focused: false);
    }

    internal string Text
    {
        set
        {
            _label!.Text = value;
            AutomationProperties.SetName(_button, value);
        }
    }

    internal string Icon
    {
        set
        {
            _icon = value;
            Paint(_focused);
        }
    }

    /// <summary>A button that can't act yet is dimmed. It keeps its focus and its click, which says what is missing.</summary>
    internal bool Ready { set => _surface.Opacity = value ? 1 : LayoutTokens.SettingsLockedOpacity; }

    private void Paint(bool focused)
    {
        _focused = focused;
        _surface.Background = focused ? FocusedFill : RestFill;
        if (_label is not null)
            _label.Foreground = _destructive ? focused ? FocusedDestructiveInk : DestructiveInk : focused ? FocusedInk : LayoutV2.White;
        if (_restIcon is not null) _restIcon.Opacity = focused ? 0 : 1;
        if (_focusedIcon is not null) _focusedIcon.Opacity = focused ? 1 : 0;
        if (_icon is not null)
            _surface.Child = LucideIcon.Create(_icon, SignInLayout.Xbox.IconSize, ink: PillChrome.Ink(focused ? LayoutColors.FocusedText : LayoutColors.TextPrimary));
    }
}

/// <summary>The other button-height pills: text fields and Settings-style rows.</summary>
internal static class PillChrome
{
    private const uint FocusedQuiet = 0xFF6B6F77; // ui-pages.md B.2 item 9: a focused field's placeholder and icon.
    private const uint FocusedValue = 0xFF555555; // Settings rows' focused value.
    private static readonly SolidColorBrush RowFill = Brush(LayoutColors.FillOnDark, LayoutColors.RestFillOpacity);
    private static readonly SolidColorBrush FocusedRowFill = Brush(LayoutColors.FocusedFill);

    internal static SolidColorBrush Brush(uint argb, double opacity = 1) => new(LayoutV2.FromArgb(argb)) { Opacity = opacity };

    internal static string Ink(uint argb) => $"#{argb:X8}";

    /// <summary>Sizes a field and puts its icon and focus ring around it. Its colors are the template's.</summary>
    internal static void Field(Grid host, Control field, double width, string? icon = null)
    {
        var tokens = LayoutV2.Tokens;
        var layout = SignInLayout.Xbox;
        field.Width = width;
        field.MinHeight = 0;
        field.Height = tokens.ButtonHeight;
        field.FontFamily = LayoutV2.Inter;
        field.FontSize = tokens.Body.Size;
        field.CornerRadius = new CornerRadius(tokens.ButtonRadius);
        field.Padding = new Thickness(icon is null ? tokens.GapMedium : layout.FieldTextLeft, 0, tokens.GapMedium, 0);

        var ring = new Border { Name = "ButtonFocusRing", Opacity = 0, IsHitTestVisible = false };
        LayoutV2.Ring(ring, tokens.ButtonRadius);
        host.Children.Add(ring);
        Viewbox? rest = null, focused = null;
        if (icon is not null)
        {
            rest = FieldIcon(LayoutColors.TextQuaternary);
            focused = FieldIcon(FocusedQuiet);
            focused.Opacity = 0;
        }
        field.GotFocus += (_, _) => Show(true);
        field.LostFocus += (_, _) => Show(false);

        Viewbox FieldIcon(uint ink)
        {
            var glyph = LucideIcon.Create(icon!, layout.IconSize, ink: Ink(ink));
            glyph.HorizontalAlignment = HorizontalAlignment.Left;
            glyph.VerticalAlignment = VerticalAlignment.Center;
            glyph.Margin = new Thickness(tokens.GapMedium, 0, 0, 0);
            glyph.IsHitTestVisible = false;
            host.Children.Add(glyph);
            return glyph;
        }

        void Show(bool on)
        {
            ring.Opacity = on ? 1 : 0;
            if (rest is not null) rest.Opacity = on ? 0 : 1;
            if (focused is not null) focused.Opacity = on ? 1 : 0;
        }
    }

    /// <summary>A Settings-style row: its name, then a value and, when it opens something, a chevron at the end.</summary>
    internal static (TextBlock Name, TextBlock Value) Row(Button button, ControlTemplate template, bool opens = true)
    {
        var tokens = LayoutV2.Tokens;
        var content = new Grid { ColumnSpacing = tokens.GapSmall };
        content.ColumnDefinitions.Add(new ColumnDefinition());
        content.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        if (opens) content.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var name = Text(0);
        var value = Text(1);
        var chevron = Text(2);
        if (opens) chevron.Text = "›";
        else chevron.Visibility = Visibility.Collapsed;
        button.Height = tokens.ButtonHeight;
        button.HorizontalAlignment = HorizontalAlignment.Stretch;
        var surface = LayoutV2.Button(button, template, content, tokens.ButtonRadius, RowFill,
            new Thickness(tokens.GapMedium, 0, tokens.GapMedium, 0));
        button.GotFocus += (_, _) => Paint(true);
        button.LostFocus += (_, _) => Paint(false);
        Paint(false);
        return (name, value);

        TextBlock Text(int column)
        {
            var block = new TextBlock { FontFamily = LayoutV2.Inter };
            LayoutV2.TextLine(block, tokens.Body);
            block.VerticalAlignment = VerticalAlignment.Center;
            Grid.SetColumn(block, column);
            content.Children.Add(block);
            return block;
        }

        void Paint(bool focused)
        {
            surface.Background = focused ? FocusedRowFill : RowFill;
            name.FontWeight = focused ? FontWeights.SemiBold : FontWeights.Medium;
            name.Foreground = Brush(focused ? LayoutColors.FocusedText : LayoutColors.TextPrimary);
            value.Foreground = chevron.Foreground = Brush(focused ? FocusedValue : LayoutColors.TextQuaternary);
        }
    }
}
