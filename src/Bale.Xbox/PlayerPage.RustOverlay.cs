#if DEBUG_SERVER
using System.Text;
using System.Text.Json;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Windows.Foundation;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

/// <summary>
/// The debug switch `rust-player`, second part: native/bale-ui draws the skip pill, the buffering pill and the Up Next
/// card in the controls' host. The XAML elements stay laid out, invisible, and keep focus, keys and actions; each tick
/// (and each focus change on them) reads their places, colours and text into pieces, sent only when they changed.
/// The Up Next still stays a XAML Image over the drawn card.
/// Countdown fills run as one composition animation each: a fill is sent again only when its timer starts, freezes or
/// resumes (the skip pill's grows over IntroSkipPrompt.PromptMs, the buffering pill's shrinks over the controller's
/// 15 s; both freeze while paused, as in XAML), never per tick.
/// </summary>
public sealed partial class PlayerPage
{
    private string? _rustOverlaySent;
    private bool _rustOverlayShown;
    private bool _rustOverlayHooked;
    // The Up Next card's own background and border while Rust draws them.
    private (Brush? Background, Brush? Border)? _upNextChrome;
    // The skip fill as sent: its pill run, progress and whether it ran; re-sent when the run or running changes.
    private (int Run, double Progress, bool Running, double SeenProgress)? _skipFill;
    // The buffering fill as sent: the pill's deadline and remaining time it was computed from, and the result.
    private (long? Deadline, long Remaining, double From, double Ms)? _bufferingFill;

    /// <summary>OnTick's last step, and a focus change on a pill or the card: the overlay as XAML has it now.</summary>
    private void UpdateRustOverlay()
    {
        var wanted = DebugRustPlayer.Enabled && _active && !_leaving && (SkipPillVisible || BufferingPillVisible || UpNextVisible);
        if (!wanted)
        {
            if (_rustOverlayShown) HideRustOverlay();
            return;
        }
        if (!EnsureRustPlayer() || _rustControls is not { } rust || _rustControlsHost is not { } host) return;
        HookRustOverlayFocus();
        var parts = new[]
        {
            SkipPillVisible ? SkipPieces(host) : null,
            BufferingPillVisible ? BufferingPieces(host) : null,
            UpNextVisible ? UpNextPieces(host) : null,
        };
        if (!SkipPillVisible) _skipFill = null;
        if (!BufferingPillVisible) _bufferingFill = null;
        var json = OverlayJson(parts);
        _rustOverlayShown = true;
        host.Visibility = Visibility.Visible;
        SetXamlOverlayShown(false);
        if (json == _rustOverlaySent) return;
        _rustOverlaySent = json;
        rust.PlayerOverlay(json);
    }

    private void HideRustOverlay()
    {
        _rustOverlayShown = false;
        _skipFill = null;
        _bufferingFill = null;
        if (_rustControls is { IsOpen: true } rust && _rustOverlaySent is not null) rust.PlayerOverlay("""{"parts":[[],[],[]]}""");
        _rustOverlaySent = null;
        SetXamlOverlayShown(true);
        if (_rustControlsHost is { } host && !_controls.Visible) host.Visibility = Visibility.Collapsed;
    }

    /// <summary>CloseRustPlayer: the XAML overlay shows again.</summary>
    private void RustOverlayClosed()
    {
        _rustOverlayShown = false;
        _rustOverlaySent = null;
        _skipFill = null;
        _bufferingFill = null;
        SetXamlOverlayShown(true);
    }

    private void SetXamlOverlayShown(bool shown)
    {
        SkipPillHost.Opacity = shown ? 1 : 0;
        BufferingPill.Opacity = shown ? 1 : 0;
        if (UpNextCard.Child is Panel card)
            foreach (var child in card.Children)
                if (!ReferenceEquals(child, UpNextStill.Parent)) child.Opacity = shown ? 1 : 0;
        if (!shown && _upNextChrome is null)
        {
            _upNextChrome = (UpNextCard.Background, UpNextCard.BorderBrush);
            UpNextCard.Background = null;
            UpNextCard.BorderBrush = null;
        }
        else if (shown && _upNextChrome is { } chrome)
        {
            UpNextCard.Background = chrome.Background;
            UpNextCard.BorderBrush = chrome.Border;
            _upNextChrome = null;
        }
    }

    private void HookRustOverlayFocus()
    {
        if (_rustOverlayHooked) return;
        _rustOverlayHooked = true;
        foreach (var control in new Control[] { SkipPillButton, BufferingPrimaryButton, BufferingSecondaryButton, UpNextPlayButton, UpNextHideButton })
        {
            control.GotFocus += (_, _) => UpdateRustOverlay();
            control.LostFocus += (_, _) => UpdateRustOverlay();
        }
    }

    private List<Piece> SkipPieces(UIElement host)
    {
        var pieces = new List<Piece>();
        Fill? fill = null;
        if (_skipMarkers.Pill is { Timed: true } pill)
        {
            // The model gives the progress only; a change since the last tick means it runs.
            var running = _skipFill is not { } last || last.Run != pill.Run ? pill.Progress < 1
                : pill.Progress != last.SeenProgress;
            if (_skipFill is not { } sent || sent.Run != pill.Run || sent.Running != running)
                _skipFill = (pill.Run, pill.Progress, running, pill.Progress);
            else
                _skipFill = sent with { SeenProgress = pill.Progress };
            var (_, from, run, _) = _skipFill.Value;
            fill = new Fill(from, 1, run ? (1 - from) * IntroSkipPrompt.PromptMs : 0, Grow: false);
        }
        else _skipFill = null;
        Snapshot(SkipPillHost, host, pieces, SkipPillHost, fills: fill is { } f ? new() { [SkipPillFill] = f } : null);
        return pieces;
    }

    private List<Piece> BufferingPieces(UIElement host)
    {
        var pieces = new List<Piece>();
        if (_bufferingController?.Pill is not { } pill) return pieces;
        if (_bufferingFill is not { } sent || sent.Deadline != pill.DeadlineMs || sent.Remaining != pill.RemainingMs)
        {
            var left = pill.DeadlineMs is { } deadline ? Math.Max(0, deadline - Environment.TickCount64) : pill.RemainingMs;
            var from = Math.Clamp(left / (double)BufferingQualityController.PromptMs, 0, 1);
            _bufferingFill = (pill.DeadlineMs, pill.RemainingMs, from, pill.DeadlineMs is null ? 0 : left);
        }
        var (_, _, start, ms) = _bufferingFill.Value;
        // As UpdateBufferingPill: the fill's width is the pill's times the time left.
        var fill = new Fill(start, 0, ms, Grow: true, Width: BufferingPill.ActualWidth);
        Snapshot(BufferingPill, host, pieces, BufferingPill, fills: new() { [BufferingPillFill] = fill });
        return pieces;
    }

    private List<Piece> UpNextPieces(UIElement host)
    {
        var pieces = new List<Piece>();
        // The card's own chrome, as it was before Rust took it.
        if (_upNextChrome is { } chrome)
            pieces.Add(BoxPiece(Bounds(UpNextCard, host), UpNextCard.CornerRadius.TopLeft * DrawnScale(UpNextCard, host),
                chrome.Background, chrome.Border, UpNextCard.BorderThickness.Left * DrawnScale(UpNextCard, host), 1));
        if (UpNextCard.Child is Panel card)
            foreach (var child in card.Children.OfType<FrameworkElement>())
            {
                // The still's frame and Image stay XAML, over the drawn card.
                if (ReferenceEquals(child, UpNextStill.Parent)) continue;
                Snapshot(child, host, pieces, child, fills: null);
            }
        return pieces;
    }

    private sealed record Fill(double From, double To, double Ms, bool Grow, double Width = 0);

    private abstract record Piece;
    private sealed record BoxP(Rect Rect, double Radius, uint Fill, uint Border, double BorderWidth) : Piece;
    private sealed record TextP(Rect Rect, string Text, int Weight, double Size, double Line, uint Color, int Lines, bool Centered,
        bool Right = false, string? SystemFont = null, double Spacing = 0, bool FitsInXaml = false) : Piece;
    private sealed record FillP(Rect Rect, double Radius, uint Color, Fill Fill) : Piece;

    /// <summary>
    /// Reads <paramref name="element"/> and what it holds, in drawing order, into pieces: a Border's or Panel's background and
    /// border, a TextBlock's text, and a countdown fill in a fill element's place. <paramref name="hidden"/> is the element
    /// Rust hid (its own opacity counts as 1).
    /// </summary>
    private static void Snapshot(FrameworkElement element, UIElement host, List<Piece> into, UIElement hidden,
        Dictionary<FrameworkElement, Fill>? fills, double opacity = 1, bool options = false, UIElement? excluded = null)
    {
        if (element.Visibility != Visibility.Visible || ReferenceEquals(element, excluded)) return;
        opacity *= ReferenceEquals(element, hidden) ? 1 : element.Opacity;
        if (opacity <= 0) return;
        // Before the size check: a fill XAML has at 0 wide still has its place.
        if (fills is not null && fills.TryGetValue(element, out var fill) && element is Border fillBorder)
        {
            var rect = Bounds(element, host);
            var scale = DrawnScale(element, host);
            if (fill.Width > 0) rect.Width = fill.Width * scale;
            into.Add(new FillP(rect, fillBorder.CornerRadius.TopLeft * scale, Argb(fillBorder.Background, opacity), fill));
            return;
        }
        if (element.ActualWidth <= 0 || element.ActualHeight <= 0) return;
        switch (element)
        {
            case Border border:
                into.Add(BoxPiece(Bounds(border, host), border.CornerRadius.TopLeft * DrawnScale(border, host), border.Background,
                    border.BorderBrush, border.BorderThickness.Left * DrawnScale(border, host), opacity));
                break;
            case Panel { Background: not null } panel:
                into.Add(BoxPiece(Bounds(panel, host), 0, panel.Background, null, 0, opacity));
                break;
            case TextBlock text:
                if (string.IsNullOrEmpty(text.Text)) return;
                var scale = DrawnScale(text, host);
                var size = text.FontSize * scale;
                // Inter's own line (ascent and descent) where the style sets none.
                var line = (text.LineHeight > 0 ? text.LineHeight : text.FontSize * 1.21) * scale;
                var bounds = Bounds(text, host);
                if (options)
                {
                    var lines = text.TextWrapping == TextWrapping.NoWrap ? 1 : Math.Max(1, text.MaxLines);
                    into.Add(new TextP(bounds, text.Text, text.FontWeight.Weight, size, line, Argb(text.Foreground, opacity),
                        lines, text.TextAlignment == TextAlignment.Center, text.TextAlignment == TextAlignment.Right,
                        SystemFont(text.FontFamily), text.CharacterSpacing * size / 1000,
                        FitsInXaml: lines == 1 && text.CharacterSpacing != 0 && !text.IsTextTrimmed));
                    return;
                }
                // Its box is from the last layout, which may be older than its text (a countdown that changed this
                // tick): left-aligned text may run to its parent's right edge.
                if (text.TextAlignment != TextAlignment.Center && VisualTreeHelper.GetParent(text) is FrameworkElement parent
                    && parent.ActualWidth > 0)
                {
                    var room = Bounds(parent, host);
                    bounds.Width = Math.Max(bounds.Width, room.Right - bounds.X);
                }
                into.Add(new TextP(bounds, text.Text, text.FontWeight.Weight, size, line, Argb(text.Foreground, opacity),
                    Math.Max(1, (int)Math.Round(bounds.Height / line)), text.TextAlignment == TextAlignment.Center));
                return;
            case ContentPresenter { Content: string label } presenter
                when options && VisualTreeHelper.GetChildrenCount(presenter) == 0:
                var labelRect = Bounds(presenter, host);
                var labelScale = DrawnScale(presenter, host);
                var labelSize = presenter.FontSize * labelScale;
                var labelLine = labelSize * 1.21;
                labelRect.Y += (labelRect.Height - labelLine) / 2;
                labelRect.X += presenter.Padding.Left * labelScale;
                labelRect.Width -= (presenter.Padding.Left + presenter.Padding.Right) * labelScale;
                into.Add(new TextP(labelRect, label, presenter.FontWeight.Weight, labelSize, labelLine,
                    Argb(presenter.Foreground, opacity), 1, false, SystemFont: SystemFont(presenter.FontFamily)));
                return;
            case FontIcon icon when options:
                var iconRect = Bounds(icon, host);
                into.Add(new TextP(iconRect, icon.Glyph, icon.FontWeight.Weight, icon.FontSize * DrawnScale(icon, host),
                    iconRect.Height, Argb(icon.Foreground, opacity), 1, true, SystemFont: SystemFont(icon.FontFamily)));
                return;
        }
        var count = VisualTreeHelper.GetChildrenCount(element);
        for (var i = 0; i < count; i++)
            if (VisualTreeHelper.GetChild(element, i) is FrameworkElement child)
                Snapshot(child, host, into, hidden, fills, opacity, options, excluded);
    }

    private static string? SystemFont(FontFamily? font)
    {
        var family = font?.Source;
        if (family?.Contains("InterVariable.ttf", StringComparison.OrdinalIgnoreCase) == true) return null;
        return family;
    }

    private static BoxP BoxPiece(Rect rect, double radius, Brush? fill, Brush? border, double borderWidth, double opacity) =>
        new(rect, radius, Argb(fill, opacity), Argb(border, opacity), borderWidth);

    private static Rect Bounds(FrameworkElement element, UIElement host) =>
        element.TransformToVisual(host).TransformBounds(new Rect(0, 0, element.ActualWidth, element.ActualHeight));

    /// <summary>How much bigger than its own size the element is drawn (a focus scale).</summary>
    private static double DrawnScale(FrameworkElement element, UIElement host) =>
        element.ActualWidth > 0 ? Bounds(element, host).Width / element.ActualWidth : 1;

    private static uint Argb(Brush? brush, double opacity)
    {
        if (brush is not SolidColorBrush solid) return 0;
        var c = solid.Color;
        var alpha = (uint)Math.Clamp(Math.Round(c.A * solid.Opacity * opacity), 0, 255);
        return alpha << 24 | (uint)c.R << 16 | (uint)c.G << 8 | c.B;
    }

    private static string OverlayJson(IReadOnlyList<List<Piece>?> parts)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteStartArray("parts");
            foreach (var part in parts)
                WritePieces(json, part);
            json.WriteEndArray();
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    private static void WritePieces(Utf8JsonWriter json, List<Piece>? pieces, string? name = null)
    {
        if (name is null) json.WriteStartArray();
        else json.WriteStartArray(name);
        foreach (var piece in pieces ?? [])
        {
            json.WriteStartObject();
            switch (piece)
            {
                case BoxP box:
                    json.WriteString("kind", "box");
                    WriteRect(json, box.Rect);
                    json.WriteNumber("radius", Math.Round(box.Radius, 2));
                    json.WriteNumber("fill", box.Fill);
                    json.WriteNumber("border", box.Border);
                    json.WriteNumber("border_width", Math.Round(box.BorderWidth, 2));
                    break;
                case TextP text:
                    json.WriteString("kind", "text");
                    WriteRect(json, text.Rect);
                    json.WriteString("text", text.Text);
                    json.WriteNumber("weight", text.Weight);
                    json.WriteNumber("size", Math.Round(text.Size, 2));
                    json.WriteNumber("line", Math.Round(text.Line, 2));
                    json.WriteNumber("color", text.Color);
                    json.WriteNumber("lines", text.Lines);
                    json.WriteBoolean("centered", text.Centered);
                    if (text.Right) json.WriteBoolean("right", true);
                    if (text.SystemFont is not null) json.WriteString("system_font", text.SystemFont);
                    if (text.Spacing != 0) json.WriteNumber("spacing", Math.Round(text.Spacing, 2));
                    if (text.FitsInXaml) json.WriteBoolean("fits_in_xaml", true);
                    break;
                case FillP fill:
                    json.WriteString("kind", "fill");
                    WriteRect(json, fill.Rect);
                    json.WriteNumber("radius", Math.Round(fill.Radius, 2));
                    json.WriteNumber("color", fill.Color);
                    json.WriteBoolean("grow", fill.Fill.Grow);
                    json.WriteNumber("from", Math.Round(fill.Fill.From, 4));
                    json.WriteNumber("to", fill.Fill.To);
                    json.WriteNumber("ms", Math.Round(fill.Fill.Ms));
                    break;
            }
            json.WriteEndObject();
        }
        json.WriteEndArray();
    }

    private static void WriteRect(Utf8JsonWriter json, Rect rect)
    {
        json.WriteStartArray("rect");
        json.WriteNumberValue(Math.Round(rect.X, 2));
        json.WriteNumberValue(Math.Round(rect.Y, 2));
        json.WriteNumberValue(Math.Round(rect.Width, 2));
        json.WriteNumberValue(Math.Round(rect.Height, 2));
        json.WriteEndArray();
    }
}
#endif
