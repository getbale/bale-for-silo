using System.Text;
using System.Text.Json;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.Foundation;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

/// <summary>
/// The debug switch `rust-shell`, step 3 part 2 (the profile menu as data): native/bale-ui lays out and draws the
/// profile menu (shadow, surface, avatar circle and initial, profile and server names, rows with their icons, labels and
/// the focused row's pill) from a model this sends: the names, the initial, the visible rows (Sign out red), the model's
/// focused row and the layout tokens and colours BuildProfileMenu uses. Nothing reads the panel's layout: the XAML panel
/// stays laid out (its invisible rows keep the actions) and positions the slot, so its visibility applies, as XAML's
/// shows and hides at once. The profile picture is Rust's too, from the file ShellPage resolved. Sent on each open, focus move and
/// resize: nothing per frame.
/// </summary>
public sealed partial class ShellPage
{
    private Border? _rustMenuHost;
    private RustMenu? _rustMenu;

    private (Button Row, string Icon, bool Destructive)[] RustMenuRows =>
    [
        (HistoryRow, "history", false), (RequestsRow, "inbox", false), (SettingsRow, "settings", false),
        (SwitchProfileRow, "users", false), (AddProfileRow, "user-plus", false),
        (ChangeAccountRow, "arrow-left-right", false), (SignOutRow, "log-out", true),
    ];

    /// <summary>InitializeProfileMenu: every row's focus change sends the menu again (after the row's own Paint).</summary>
    private void InitializeRustMenu()
    {
        foreach (var (row, _, _) in RustMenuRows)
        {
            row.GotFocus += (_, _) => SyncRustMenu();
            row.LostFocus += (_, _) => SyncRustMenu();
        }
        // Requests shows once the server answers: the rows move.
        ProfileSurface.SizeChanged += (_, _) => SyncRustMenu();
    }

    private void SyncRustMenu()
    {
        if (!RustShellSwitch.Enabled)
        {
            CloseRustMenu();
            return;
        }
        if (_rustMenuHost is null)
        {
            _rustMenuHost = new Border { IsHitTestVisible = false };
            _rustMenuHost.SizeChanged += (_, e) =>
            {
                _rustMenu?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, RustBarScale);
                SyncRustMenu();
            };
            // Under the XAML shadow and surface (both hidden), so the avatar's picture shows over the Rust menu.
            ProfilePanel.Children.Insert(0, _rustMenuHost);
        }
        SetXamlMenuShown(false);
        if (ProfilePanel.Visibility != Visibility.Visible)
        {
            // Hidden: the slot and its surfaces go; the next open draws it again (the device and fonts are shared).
            if (_rustMenu is not null)
            {
                _rustMenu.Dispose();
                _rustMenu = null;
                ElementCompositionPreview.SetElementChildVisual(_rustMenuHost, null);
            }
            return;
        }
        if (_rustMenuHost.ActualWidth < 1 || _rustMenuHost.ActualHeight < 1) return;
        if (_rustMenu is not { IsOpen: true })
        {
            var compositor = Window.Current.Compositor;
            var container = compositor.CreateContainerVisual();
            _rustMenu = RustMenu.Open(compositor, container, (float)_rustMenuHost.ActualWidth, (float)_rustMenuHost.ActualHeight, RustBarScale);
            if (_rustMenu is null)
            {
                SetXamlMenuShown(true);
                return;
            }
            ElementCompositionPreview.SetElementChildVisual(_rustMenuHost, container);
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
        if (_rustMenu is null && _rustMenuHost is null) return;
        _rustMenu?.Dispose();
        _rustMenu = null;
        if (_rustMenuHost is not null)
        {
            ElementCompositionPreview.SetElementChildVisual(_rustMenuHost, null);
            ProfilePanel.Children.Remove(_rustMenuHost);
            _rustMenuHost = null;
        }
        SetXamlMenuShown(true);
    }

    private void SetXamlMenuShown(bool shown)
    {
        ProfileSurface.Background = shown ? ProfileBrush(LayoutColors.PanelSurface) : ProfileRowRest;
        ProfileShadow.Opacity = shown ? 1 : 0;
        PanelAvatar.Background = shown ? ProfileBrush(0x29FFFFFF) : ProfileRowRest;
        PanelInitial.Opacity = PanelPicture.Opacity = PanelProfileName.Opacity = PanelServer.Opacity = shown ? 1 : 0;
        foreach (var (row, _, _) in RustMenuRows)
            if (row.Content is UIElement content) content.Opacity = shown ? 1 : 0;
    }

    private static uint Argb(Brush? brush) =>
        brush is SolidColorBrush { Color: var c } ? (uint)c.A << 24 | (uint)c.R << 16 | (uint)c.G << 8 | c.B : 0;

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
        var visible = RustMenuRows.Where(r => r.Row.Visibility == Visibility.Visible).ToArray();
        var focus = Array.FindIndex(visible, r => ShellRowFocused(r.Row));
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
            json.WriteNumber("initial_color", Argb(PanelInitial.Foreground));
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
            json.WriteNumber("name_color", Argb(PanelProfileName.Foreground));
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
            json.WriteString("name", PanelProfileName.Text);
            json.WriteString("server", PanelServer.Text);
            json.WriteString("initial", PanelInitial.Text);
            json.WriteString("picture", _rustAvatarFile ?? string.Empty);
            json.WriteStartArray("rows");
            foreach (var (row, icon, destructive) in visible)
            {
                json.WriteStartObject();
                json.WriteString("label", AutomationProperties.GetName(row));
                json.WriteString("icon", icon);
                json.WriteBoolean("destructive", destructive);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            if (focus >= 0) json.WriteNumber("focus", focus);
            json.WriteEndObject();
        }
#if DEBUG_SERVER
        rows = $"{visible.Length}, focused {(focus < 0 ? "none" : $"{focus} {AutomationProperties.GetName(visible[focus].Row)}")}; label line {RustLabelLine():0.##}";
#endif
        return Encoding.UTF8.GetString(stream.ToArray());
    }
}
