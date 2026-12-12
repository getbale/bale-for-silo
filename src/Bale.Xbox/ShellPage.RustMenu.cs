#if DEBUG_SERVER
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
/// The debug switch `rust-shell`, round B: native/bale-ui draws the profile menu (the panel's surface, the header's
/// profile and server names, the rows' icons and labels and the focused row's white pill) in a host inside
/// ProfilePanel, so the panel's visibility applies. Every place, colour and weight is read from the XAML as laid out
/// and painted, which stays invisible and keeps focus, keys, the dwell and the actions; the header's avatar and the
/// panel's shadow stay XAML. Sent on each open, focus move and resize: nothing per frame.
/// </summary>
public sealed partial class ShellPage
{
    private Border? _rustMenuHost;
    private DebugRustMenu? _rustMenu;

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
        if (!DebugRustShell.Enabled)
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
            // Over the XAML shadow (whose black mask the surface covers), under the surface and its avatar.
            ProfilePanel.Children.Insert(1, _rustMenuHost);
        }
        SetXamlMenuShown(false);
        if (ProfilePanel.Visibility != Visibility.Visible || _rustMenuHost.ActualWidth < 1 || _rustMenuHost.ActualHeight < 1) return;
        if (_rustMenu is not { IsOpen: true })
        {
            var compositor = Window.Current.Compositor;
            var container = compositor.CreateContainerVisual();
            _rustMenu = DebugRustMenu.Open(compositor, container, (float)_rustMenuHost.ActualWidth, (float)_rustMenuHost.ActualHeight, RustBarScale);
            if (_rustMenu is null)
            {
                SetXamlMenuShown(true);
                return;
            }
            ElementCompositionPreview.SetElementChildVisual(_rustMenuHost, container);
        }
        _rustMenu.Set(RustMenuJson(_rustMenuHost, out var rows));
        _rustMenu.Rows = rows;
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
        PanelProfileName.Opacity = PanelServer.Opacity = shown ? 1 : 0;
        foreach (var (row, _, _) in RustMenuRows)
            if (row.Content is UIElement content) content.Opacity = shown ? 1 : 0;
    }

    private static uint Argb(Brush? brush) =>
        brush is SolidColorBrush { Color: var c } ? (uint)c.A << 24 | (uint)c.R << 16 | (uint)c.G << 8 | c.B : 0;

    private static void WriteRect(Utf8JsonWriter json, string name, FrameworkElement element, UIElement host)
    {
        var r = element.TransformToVisual(host).TransformBounds(new Rect(0, 0, element.ActualWidth, element.ActualHeight));
        json.WriteStartArray(name);
        foreach (var v in new[] { r.X, r.Y, r.Width, r.Height }) json.WriteNumberValue(Math.Round(v, 2));
        json.WriteEndArray();
    }

    private static void WriteLabel(Utf8JsonWriter json, string name, TextBlock text, UIElement host, FrameworkElement bound)
    {
        json.WriteStartObject(name);
        json.WriteString("text", text.Text);
        WriteRect(json, "rect", text, host);
        json.WriteNumber("size", text.FontSize);
        json.WriteNumber("color", Argb(text.Foreground));
        json.WriteBoolean("semibold", text.FontWeight.Weight >= FontWeights.SemiBold.Weight);
        // The box XAML measured may predate the focused (semibold, wider) paint: the text may run to its container's
        // right edge instead, less the container's own padding.
        var padding = bound is Border b ? b.Padding.Right : 0;
        json.WriteNumber("right", Math.Round(bound.TransformToVisual(host).TransformPoint(new Point(bound.ActualWidth - padding, 0)).X, 2));
        json.WriteEndObject();
    }

    private string RustMenuJson(UIElement host, out string rows)
    {
        var count = 0;
        var focusedRow = "none";
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            WriteRect(json, "surface", ProfileSurface, host);
            json.WriteNumber("radius", ProfileSurface.CornerRadius.TopLeft);
            json.WriteNumber("color", LayoutColors.PanelSurface);
            WriteLabel(json, "name", PanelProfileName, host, ProfileSurface);
            WriteLabel(json, "server", PanelServer, host, ProfileSurface);
            json.WriteStartArray("rows");
            foreach (var (row, icon, destructive) in RustMenuRows)
            {
                // ProfileRow's tree: the pill's Border > Grid [rest icon, focused icon, label].
                if (row.Visibility != Visibility.Visible || row.Content is not Border { Child: Grid content } pill) continue;
                if (content.Children.Count < 3 || content.Children[0] is not FrameworkElement glyph || content.Children[2] is not TextBlock label) continue;
                var focused = row.FocusState != FocusState.Unfocused;
                if (focused) focusedRow = $"{count} {label.Text}";
                count++;
                json.WriteStartObject();
                json.WriteString("icon", icon);
                WriteRect(json, "icon_rect", glyph, host);
                json.WriteNumber("icon_color", focused
                    ? destructive ? LayoutColors.DestructiveOnLight : LayoutColors.FocusedText
                    : destructive ? LayoutColors.DestructiveOnDark : LayoutColors.TextPrimary);
                WriteRect(json, "pill_rect", pill, host);
                json.WriteNumber("pill_radius", pill.CornerRadius.TopLeft);
                json.WriteNumber("pill", Argb(pill.Background));
                json.WriteBoolean("focused", focused);
                WriteLabel(json, "label", label, host, pill);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteEndObject();
        }
        rows = $"{count}, focused {focusedRow}";
        return Encoding.UTF8.GetString(stream.ToArray());
    }
}
#endif
