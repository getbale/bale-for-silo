using System.Buffers;
using System.Text.Json;

namespace Bale.Core.Native;

/// <summary>
/// What the host asks of the layer over every page, or tells it (native/bale-app/src/overlays/host.rs's <c>Ask</c>), as the
/// JSON that <c>bale_app_overlays_ask</c> takes. The same samples hold both sides to it (OverlayAskTests).
/// </summary>
public static class OverlayAsk
{
    public static byte[] Window(double width, double height, double scale) => Json("window", json =>
    {
        json.WriteNumber("width", width);
        json.WriteNumber("height", height);
        json.WriteNumber("scale", scale);
    });

    public static byte[] Accent(uint accent) => Json("accent", json => json.WriteNumber("accent", accent));

    public static byte[] Power(bool isOn) => Json("power", json => json.WriteBoolean("is_on", isOn));

    public static byte[] Toast(string title, string? detail, bool isDone) => Json("toast", json =>
    {
        json.WriteString("title", title);
        json.WriteString("detail", detail);
        json.WriteString("kind", isDone ? "done" : "info");
    });

    /// <param name="room">Null: there is no bar.</param>
    public static byte[] Room(long toast, OverlayRoom? room) => Json("room", json =>
    {
        json.WriteNumber("toast", toast);
        if (room is not { } beside)
        {
            json.WriteNull("room");
            return;
        }
        json.WriteStartObject("room");
        json.WriteString("bar", beside.IsShell ? "shell" : "back");
        json.WriteStartArray("control");
        json.WriteNumberValue(Math.Round(beside.Left, 2));
        json.WriteNumberValue(Math.Round(beside.Top, 2));
        json.WriteNumberValue(Math.Round(beside.Width, 2));
        json.WriteNumberValue(Math.Round(beside.Height, 2));
        json.WriteEndArray();
        json.WriteNumber("limit", Math.Round(beside.Limit, 2));
        json.WriteEndObject();
    });

    public static byte[] IsShowing(long toast) => Json("is_showing", json => json.WriteNumber("toast", toast));

    public static byte[] HideToast(long toast) => Json("hide_toast", json => json.WriteNumber("toast", toast));

    private static byte[] Json(string ask, Action<Utf8JsonWriter> write)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            json.WriteString("ask", ask);
            write(json);
            json.WriteEndObject();
        }
        return buffer.WrittenSpan.ToArray();
    }
}

/// <summary>
/// The room beside a bar over the page, in the window's units: the bar's rightmost control, and the leftmost x that something
/// beside it may reach.
/// </summary>
/// <param name="IsShell">The shell's bar; else the one with Back over a page that covers the shell.</param>
public readonly record struct OverlayRoom(bool IsShell, double Left, double Top, double Width, double Height, double Limit);
