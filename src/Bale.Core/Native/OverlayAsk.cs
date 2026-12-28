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

    public static byte[] Toast(string title, string? detail, bool isDone) => Json("toast", json =>
    {
        json.WriteString("title", title);
        json.WriteString("detail", detail);
        json.WriteString("kind", isDone ? "done" : "info");
    });

    public static byte[] IsShowing(long toast) => Json("is_showing", json => json.WriteNumber("toast", toast));

    public static byte[] HideToast(long toast) => Json("hide_toast", json => json.WriteNumber("toast", toast));

    /// <summary>Only for the debug server: a release build doesn't know it.</summary>
    public static byte[] FailDialogs(bool isOn) => Json("fail_dialogs", json => json.WriteBoolean("is_on", isOn));

    /// <summary>As <see cref="FailDialogs"/>: what a card's menu says when a change was refused.</summary>
    public static byte[] CardStatus(string text) => Json("card_status", json => json.WriteString("text", text));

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
