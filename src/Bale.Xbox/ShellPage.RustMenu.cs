using System.Text;
using System.Text.Json;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.Foundation;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

/// <summary>
/// The Rust shell (`rust-shell` stats), the profile menu as data: native/bale-ui lays out and draws the profile menu
/// (shadow, surface, avatar circle with the picture or initial, profile and server names, rows with their icons, labels
/// and the focused row's pill) from a model this sends: the names, the initial, the picture's file, the visible rows
/// (ProfileRows, Sign out red), the model's focused row and the layout tokens and colours. The slot (RustMenuHost) hangs
/// where the tokens place the menu and shows only while it is open, so the menu shows and hides at once. Sent on each
/// open, focus move, row change and resize: nothing per frame.
/// </summary>
public sealed partial class ShellPage
{
    private RustMenu? _rustMenu;
    private bool _rustMenuHooked;

    private void SyncRustMenu()
    {
        if (!_rustMenuHooked)
        {
            _rustMenuHooked = true;
            RustMenuHost.SizeChanged += (_, e) =>
            {
                _rustMenu?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, RustBarScale);
                SyncRustMenu();
            };
        }
        // Shown only with the Rust bar (no bar: no avatar to open it from).
        var shown = _profileMenuOpen && _rustBar is { IsOpen: true };
        RustMenuHost.Visibility = shown ? Visibility.Visible : Visibility.Collapsed;
        if (!shown)
        {
            // Hidden: the slot and its surfaces go; the next open draws it again (the device and fonts are shared).
            CloseRustMenu();
            return;
        }
        if (RustMenuHost.ActualWidth < 1 || RustMenuHost.ActualHeight < 1) return;
        if (_rustMenu is not { IsOpen: true })
        {
            var compositor = Window.Current.Compositor;
            var container = compositor.CreateContainerVisual();
            _rustMenu = RustMenu.Open(compositor, container, (float)RustMenuHost.ActualWidth, (float)RustMenuHost.ActualHeight, RustBarScale);
            if (_rustMenu is null)
            {
                // Logged by Open; the menu can't show, so it closes onto the avatar (the next open tries again).
                DismissProfileMenu();
                return;
            }
            ElementCompositionPreview.SetElementChildVisual(RustMenuHost, container);
        }
#if DEBUG_SERVER
        _rustMenu.Set(RustMenuJson(out var rows));
        _rustMenu.Rows = rows;
#else
        _rustMenu.Set(RustMenuJson());
#endif
    }

    private void CloseRustMenu()
    {
        if (_rustMenu is null) return;
        _rustMenu.Dispose();
        _rustMenu = null;
        ElementCompositionPreview.SetElementChildVisual(RustMenuHost, null);
    }

    private static uint Argb(Brush? brush) =>
        brush is SolidColorBrush { Color: var c } ? (uint)c.A << 24 | (uint)c.R << 16 | (uint)c.G << 8 | c.B : 0;

    /// <summary>The header's initial and profile name: the dark theme's default text colour, as the XAML header had.</summary>
    private const uint ProfileHeaderText = 0xFFFFFFFF;

    private double? _rustLabelLine;

    /// <summary>A row label's line as CenterButtonLabel sets it (Inter, body size, full line bounds), measured with
    /// those values set directly.</summary>
    private double RustLabelLine()
    {
        if (_rustLabelLine is { } known) return known;
        var probe = new TextBlock { Text = "Ag", FontFamily = LayoutV2.Inter, FontSize = LayoutV2.Tokens.Body.Size, TextLineBounds = TextLineBounds.Full };
        probe.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        if (probe.DesiredSize.Height >= 1) _rustLabelLine = probe.DesiredSize.Height;
        return probe.DesiredSize.Height;
    }

    private string RustMenuJson(
#if DEBUG_SERVER
        out string rows
#endif
        )
    {
        var tokens = LayoutV2.Tokens;
        var shadow = LayoutV2.FloatingSurfaceShadow;
        var visible = ProfileRows();
        var focus = ShellFocusedRow(menu: 2) is { } focused && focused < visible.Length ? focused : -1;
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteStartObject("style");
            json.WriteNumber("width", tokens.MenuPanelWidth);
            json.WriteNumber("padding", tokens.MenuPanelPadding);
            json.WriteNumber("radius", tokens.PanelRadius);
            json.WriteNumber("surface", LayoutColors.PanelSurface);
            json.WriteNumber("header_height", 24 * tokens.Unit);
            json.WriteNumber("header_side", tokens.GapMedium);
            json.WriteNumber("header_bottom", tokens.GapSmall);
            json.WriteNumber("avatar", tokens.TopBarHeight);
            json.WriteNumber("avatar_fill", 0x29FFFFFFu);
            json.WriteNumber("initial_color", ProfileHeaderText);
            json.WriteNumber("gap", ProfileIconGap);
            json.WriteNumber("row_height", tokens.MenuRowHeight);
            json.WriteNumber("row_radius", tokens.MenuRowRadius(tokens.MenuRowHeight));
            json.WriteNumber("row_side", tokens.GapMedium);
            json.WriteNumber("icon", 7 * tokens.Unit);
            json.WriteNumber("body_size", tokens.Body.Size);
            json.WriteNumber("body_line", tokens.Body.LineHeight);
            json.WriteNumber("caption_size", tokens.Caption.Size);
            json.WriteNumber("caption_line", tokens.Caption.LineHeight);
            json.WriteNumber("label_line", Math.Round(RustLabelLine(), 3));
            json.WriteNumber("label_bottom", tokens.ButtonLabelMarginBottom);
            json.WriteNumber("name_color", ProfileHeaderText);
            json.WriteNumber("caption_color", Argb(LayoutV2.CaptionColor));
            json.WriteNumber("text", LayoutColors.TextPrimary);
            json.WriteNumber("focused_text", LayoutColors.FocusedText);
            json.WriteNumber("destructive", LayoutColors.DestructiveOnDark);
            json.WriteNumber("destructive_focused", LayoutColors.DestructiveOnLight);
            json.WriteNumber("pill", Argb(LayoutV2.White));
            json.WriteStartArray("shadow");
            json.WriteNumberValue((uint)shadow.Color.A << 24 | (uint)shadow.Color.R << 16 | (uint)shadow.Color.G << 8 | shadow.Color.B);
            json.WriteNumberValue(shadow.Opacity);
            json.WriteNumberValue(shadow.Blur);
            json.WriteNumberValue(shadow.OffsetY);
            json.WriteEndArray();
            json.WriteEndObject();
            json.WriteString("name", _profileName);
            json.WriteString("server", _profileServer);
            json.WriteString("initial", _profileInitial);
            json.WriteString("picture", _rustAvatarFile ?? string.Empty);
            json.WriteStartArray("rows");
            foreach (var row in visible)
            {
                json.WriteStartObject();
                json.WriteString("label", row.Label);
                json.WriteString("icon", row.Icon);
                json.WriteBoolean("destructive", row.Destructive);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            if (focus >= 0) json.WriteNumber("focus", focus);
            json.WriteEndObject();
        }
#if DEBUG_SERVER
        rows = $"{visible.Length}, focused {(focus < 0 ? "none" : $"{focus} {visible[focus].Label}")}; label line {RustLabelLine():0.##}";
#endif
        return Encoding.UTF8.GetString(stream.ToArray());
    }
}
