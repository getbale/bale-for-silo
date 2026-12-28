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
