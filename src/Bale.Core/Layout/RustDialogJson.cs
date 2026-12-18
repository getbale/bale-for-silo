using System.Text;
using System.Text.Json;
using Bale.Core.Detail;

namespace Bale.Core.Layout;

/// <summary>Dialog payloads for the Rust renderer. Geometry is in epx.</summary>
public static class RustDialogJson
{
    public static string Modal(string title, string? message, IEnumerable<(string Label, bool Destructive, bool Enabled)> buttons,
        int focus, (string Svg, string Address, double Width)? link,
        (double Width, double Inner, double ButtonWidth, double ButtonRadius) places, SynopsisReaderContent? reader = null,
        bool scrollMessage = false)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("title", title);
            json.WriteString("message", message);
            // A long message (Remove server's accounts) scrolls with Up/Down instead of stopping at what fits.
            if (scrollMessage) json.WriteBoolean("scroll", true);
            json.WriteStartArray("buttons");
            foreach (var button in buttons)
            {
                json.WriteStartObject();
                json.WriteString("label", button.Label);
                json.WriteBoolean("destructive", button.Destructive);
                json.WriteBoolean("enabled", button.Enabled);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteNumber("focus", focus);
            if (link is { } qr)
            {
                // SkylineLinkQrFrameStyle (160 square, radius 12, padding 8), the address as wide as XAML's wrapped
                // lines (320 at most, SkylineLinkQrAddressStyle), the body's 10.
                json.WriteStartObject("qr");
                json.WriteString("svg", qr.Svg);
                json.WriteString("address", qr.Address);
                json.WriteNumber("frame", 160);
                json.WriteNumber("radius", 12);
                json.WriteNumber("pad", 8);
                json.WriteNumber("address_width", qr.Width > 0 ? Math.Min(320, Math.Ceiling(qr.Width) + 1) : 320);
                json.WriteNumber("gap", 10);
                json.WriteEndObject();
            }
            if (reader is { } synopsis)
            {
                json.WriteStartObject("reader");
                json.WriteString("facts", synopsis.Facts);
                json.WriteString("tagline", synopsis.Tagline);
                json.WriteString("synopsis", synopsis.Synopsis);
                json.WriteEndObject();
            }
            json.WriteStartObject("places");
            json.WriteNumber("width", places.Width);
            json.WriteNumber("inner", places.Inner);
            json.WriteNumber("button_width", places.ButtonWidth);
            json.WriteNumber("button_radius", places.ButtonRadius);
            json.WriteEndObject();
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    /// <summary>The PIN pad: Rust lays it out from the card's width, the picture's side and the unit gap above the
    /// status (ProfilesLayout, LayoutTokens.Unit); <paramref name="writeAvatar"/> adds the picture's "avatar".</summary>
    public static string Pin(string name, string status, bool error, int digits, double width, double picture, double unit,
        (double Size, double Gap, double Stroke) dot, double keyGap, double radius, uint fill,
        Action<Utf8JsonWriter>? writeAvatar = null)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteStartArray("buttons");
            json.WriteEndArray();
            json.WriteStartObject("pin");
            json.WriteString("name", name);
            json.WriteString("status", status);
            json.WriteBoolean("error", error);
            json.WriteNumber("digits", digits);
            json.WriteNumber("width", width);
            json.WriteNumber("picture", picture);
            json.WriteNumber("unit", unit);
            json.WriteStartArray("dot");
            json.WriteNumberValue(dot.Size);
            json.WriteNumberValue(dot.Gap);
            json.WriteNumberValue(dot.Stroke);
            json.WriteEndArray();
            json.WriteNumber("key_gap", keyGap);
            json.WriteNumber("radius", radius);
            json.WriteNumber("key_fill", fill);
            writeAvatar?.Invoke(json);
            json.WriteEndObject();
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }
}
