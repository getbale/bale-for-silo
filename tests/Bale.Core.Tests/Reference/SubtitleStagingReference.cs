using System.Text;
using System.Text.Json;

namespace Bale.Core.Tests.Reference;

// Unmodified C# originals of PlaybackSubtitleText and SubtitleFontBundle before the Rust port
// (docs/rust-port.md), kept for differential testing.

internal sealed record SubtitleFont(string Name, byte[] Data);

internal static class PlaybackSubtitleTextReference
{
    public static byte[] ToUtf8(byte[] data)
    {
        if (data.Length >= 3 && data[0] == 0xEF && data[1] == 0xBB && data[2] == 0xBF) return data[3..];
        if (data.Length >= 2 && data[0] == 0xFF && data[1] == 0xFE)
            return Encoding.UTF8.GetBytes(Encoding.Unicode.GetString(data, 2, data.Length - 2));
        if (data.Length >= 2 && data[0] == 0xFE && data[1] == 0xFF)
            return Encoding.UTF8.GetBytes(Encoding.BigEndianUnicode.GetString(data, 2, data.Length - 2));
        return data;
    }
}

internal static class SubtitleFontBundleReference
{
    public const int MaxFonts = 32;
    public const int MaxTotalBytes = 32 * 1024 * 1024;

    public static IReadOnlyList<SubtitleFont> Parse(ReadOnlySpan<byte> json)
    {
        var fonts = new List<SubtitleFont>();
        long total = 0;
        try
        {
            var reader = new Utf8JsonReader(json);
            if (!reader.Read()) return fonts;
            if (reader.TokenType == JsonTokenType.StartObject)
            {
                var found = false;
                while (reader.Read() && reader.TokenType == JsonTokenType.PropertyName)
                {
                    var items = reader.ValueTextEquals("items"u8);
                    reader.Read();
                    if (items && !found && reader.TokenType == JsonTokenType.StartArray)
                    {
                        found = true;
                        ReadItems(ref reader, fonts, ref total);
                    }
                    else reader.Skip();
                }
            }
            else if (reader.TokenType == JsonTokenType.StartArray) ReadItems(ref reader, fonts, ref total);
        }
        catch (JsonException)
        {
            throw new InvalidDataException("The subtitle font bundle is not valid JSON.");
        }
        return fonts;
    }

    private static void ReadItems(ref Utf8JsonReader reader, List<SubtitleFont> fonts, ref long total)
    {
        while (reader.Read() && reader.TokenType != JsonTokenType.EndArray)
        {
            if (reader.TokenType != JsonTokenType.StartObject)
            {
                reader.Skip();
                continue;
            }
            string? name = null;
            byte[]? data = null;
            while (reader.Read() && reader.TokenType == JsonTokenType.PropertyName)
            {
                var isName = reader.ValueTextEquals("name"u8);
                var isData = !isName && reader.ValueTextEquals("data"u8);
                reader.Read();
                if (isName && reader.TokenType == JsonTokenType.String) name = reader.GetString();
                else if (isData && reader.TokenType == JsonTokenType.String && fonts.Count < MaxFonts
                    && reader.TryGetBytesFromBase64(out var decoded)) data = decoded;
                else reader.Skip();
            }
            if (data is not { Length: > 0 } || fonts.Count >= MaxFonts || total + data.Length > MaxTotalBytes) continue;
            total += data.Length;
            fonts.Add(new(name ?? string.Empty, data));
        }
    }
}
