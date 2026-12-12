using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.UI;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Imaging;

namespace Bale.Xbox;

public sealed partial class SettingsPage
{
    private Control? _accentOriginV2;
    private StackPanel? _accentPanelV2;
    private Button[] _swatchesV2 = [];
    private Button[] _customSwatchesV2 = [];
    private int _swatchIndexV2;
    private int _customSwatchIndexV2;

    private void ShowAccentV2()
    {
#if DEBUG_SERVER
        if (OpenRustAccent()) return;
#endif
        if (_contentV2 is not { } host || _scrollV2 is not { } scroll || _returnTarget is not { } origin) return;
        var panel = new StackPanel { Spacing = Metrics.GapMedium };
        panel.Children.Add(TextV2(SettingsTextV2.Accent, Metrics.Body, LayoutColors.TextSecondary));
        // rail-layout: non-card — the swatch chooser is a short, fixed horizontal focus strip.
        var strip = new StackPanel { Orientation = Orientation.Horizontal, Spacing = Metrics.GapMedium };
        panel.Children.Add(strip);
        var name = TextV2(string.Empty, Metrics.Caption, LayoutColors.TextTertiary);
        panel.Children.Add(name);
        var stored = ProfileAccent.Override;
        int selected = SettingsAccent.SelectedSwatch(stored);
        var wheel = new ImageBrush
        {
            ImageSource = new BitmapImage(new Uri("ms-appx:///Assets/SettingsAccentWheel.png")),
            Stretch = Stretch.UniformToFill,
        };

        string[] labels = [SettingsTextV2.ServerAccentHint, .. SettingsAccent.Presets, SettingsTextV2.Custom];
        _swatchesV2 = new Button[labels.Length];
        for (int index = 0; index < labels.Length; index++)
        {
            int item = index;
            string label = labels[index];
            bool server = index == 0;
            bool custom = index == labels.Length - 1;
            string? hex = server || custom ? null : SettingsAccent.Presets[index - 1];
            Brush fill = custom ? wheel : server ? NeutralAccentBrushV2() : AccentBrushV2(hex!);
            var button = SwatchV2(label, fill, selected == index, server);
            button.GotFocus += (_, _) =>
            {
                _swatchIndexV2 = item;
                name.Text = label;
            };
            button.Click += (_, _) =>
            {
                if (custom) ShowCustomAccentV2(button);
                else SaveAccentV2(hex);
            };
            _swatchesV2[index] = button;
            strip.Children.Add(button);
        }

        name.Text = labels[selected];
        _swatchIndexV2 = selected;
        // Keep the opening row attached and its scroll position intact while the chooser owns focus.
        _accentOriginV2 = origin;
        _accentPanelV2 = panel;
        host.Children.Add(panel);
        FocusTarget(_swatchesV2[selected]);
        scroll.Opacity = 0;
        scroll.IsHitTestVisible = false;
    }

    private void ShowCustomAccentV2(Button opener)
    {
        int shades = SettingsAccent.ShadeCount;
        int hues = SettingsAccent.Custom.Count / shades;
        var panel = PanelV2.Open(opener, SettingsTextV2.CustomAccent, SettingsTextV2.CustomAccentHint,
            hues * Metrics.TabHeight + (hues - 1) * Metrics.GapSmall + 2 * Metrics.DialogPadding);
        var grid = new Grid();
        panel.Children.Add(grid);
        var hex = TextV2(string.Empty, Metrics.Caption, LayoutColors.TextTertiary);
        hex.Margin = LayoutV2.TopGap(Metrics.GapMedium);
        panel.Children.Add(hex);
        for (int hue = 0; hue < hues; hue++)
        {
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(Metrics.TabHeight) });
            if (hue < hues - 1) grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(Metrics.GapSmall) });
        }
        for (int shade = 0; shade < shades; shade++)
        {
            grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(Metrics.TabHeight) });
            if (shade < shades - 1) grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(Metrics.GapSmall) });
        }

        var stored = SettingsAccent.Normalize(ProfileAccent.Override);
        _customSwatchesV2 = new Button[SettingsAccent.Custom.Count];
        for (int index = 0; index < _customSwatchesV2.Length; index++)
        {
            int item = index;
            string color = SettingsAccent.Custom[index];
            var button = SwatchV2(color, AccentBrushV2(color), color == stored);
            Grid.SetColumn(button, 2 * (index / shades));
            Grid.SetRow(button, 2 * (index % shades));
            button.GotFocus += (_, _) =>
            {
                PanelV2.Focused(button);
                _customSwatchIndexV2 = item;
                hex.Text = color;
            };
            button.Click += (_, _) =>
            {
                CloseCustomAccentV2();
                SaveAccentV2(color);
            };
            _customSwatchesV2[index] = button;
            grid.Children.Add(button);
        }

        _customSwatchIndexV2 = SettingsAccent.CustomFocus(stored);
        PanelV2.Focus(_customSwatchesV2[_customSwatchIndexV2]);
    }

    private void MoveCustomAccentV2(int horizontal, int vertical)
    {
        int index = SettingsAccent.MoveCustom(_customSwatchIndexV2, horizontal, vertical);
        PanelV2.Focus(_customSwatchesV2[index]);
    }

    private bool CloseCustomAccentV2(bool restore = true)
    {
        if (_customSwatchesV2.Length == 0) return false;
        _customSwatchesV2 = [];
        return PanelV2.Close(restore);
    }

    private bool CloseAccentV2(bool restore = true)
    {
        if (_accentOriginV2 is not { } origin) return false;
        _accentOriginV2 = null;
        _swatchesV2 = [];
        var panel = _accentPanelV2;
        _accentPanelV2 = null;
        if (_scrollV2 is { } scroll)
        {
            scroll.Opacity = 1;
            scroll.IsHitTestVisible = true;
        }
        if (restore) FocusTarget(origin);
        if (panel is not null) _contentV2?.Children.Remove(panel);
        return true;
    }

    private void SaveAccentV2(string? value)
    {
        try
        {
            ProfileAccent.Save(value);
            SettingsError.Visibility = Visibility.Collapsed;
        }
        catch (Exception error)
        {
            Log.Error("Save Settings accent", error);
            SettingsError.Text = SettingsTextV2.AccentSaveError;
            SettingsError.Visibility = Visibility.Visible;
        }
        CloseAccentV2();
        RefreshRowsV2();
    }

    private Button SwatchV2(string name, Brush fill, bool selected, bool reset = false)
    {
        var icon = new FontIcon
        {
            Glyph = selected ? "\uE73E" : "\uE777",
            FontSize = Metrics.TopBarIconSize,
            Foreground = BrushV2(LayoutColors.TextPrimary),
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
            Visibility = Shown(selected || reset),
        };
        var button = new Button { Width = Metrics.TabHeight, Height = Metrics.TabHeight, FontFamily = LayoutV2.Inter };
        LayoutV2.Button(button, V2ButtonTemplateSource.Template, icon, Metrics.TabRadius, fill, new Thickness(0));
        AutomationProperties.SetName(button, name);
        return button;
    }

    private static Brush AccentBrushV2(string hex) =>
        BrushV2(0xFF000000 | Convert.ToUInt32(hex[1..], 16));

    private static Brush NeutralAccentBrushV2()
    {
        var brush = new LinearGradientBrush { StartPoint = new(0, 0), EndPoint = new(1, 1) };
        brush.GradientStops.Add(new GradientStop { Color = LayoutV2.FromArgb(0xFF4B4F57), Offset = 0 });
        brush.GradientStops.Add(new GradientStop { Color = LayoutV2.FromArgb(LayoutColors.TextQuaternary), Offset = 0.5 });
        brush.GradientStops.Add(new GradientStop { Color = LayoutV2.FromArgb(0xFF4B4F57), Offset = 1 });
        return brush;
    }
}
