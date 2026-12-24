using System.Globalization;
using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Browse;

namespace Bale.Core.Tests.Reference;

internal enum CardOverlayPosition { TopLeft, BottomLeft, BottomRight, LeftEdge, RightEdge }

/// <summary>What one badge can show of a title.</summary>
internal sealed record CardOverlayValue(string Label, string? Key = null, string? SourceMark = null, string? Score = null,
    string? Accent = null);

internal sealed record CardOverlayBadge(string Id, CardOverlayPosition Position, string Label, string? Accent,
    bool? ShowIcon, string? IconImage, string? ReplacementImage, string? SourceMark);

internal sealed class CardOverlayPreferencesReference
{
    private sealed record Item(bool Enabled, CardOverlayPosition Position, string? Accent, bool? ShowIcon, string? Image,
        IReadOnlyDictionary<string, string> ValueImages);
    private readonly IReadOnlyDictionary<string, Item> _items;
    private readonly IReadOnlyList<string> _order;
    private static readonly IReadOnlyDictionary<string, string> EmptyImages = new Dictionary<string, string>();

    private static readonly (string Id, CardOverlayPosition Position, bool Enabled)[] Registry =
    [
        ("resolution", CardOverlayPosition.TopLeft, true),
        ("hdr", CardOverlayPosition.TopLeft, true),
        ("resolution_hdr", CardOverlayPosition.TopLeft, false),
        ("resolution_hdr_audio", CardOverlayPosition.TopLeft, false),
        ("audio", CardOverlayPosition.TopLeft, true),
        ("audio_channels", CardOverlayPosition.TopLeft, false),
        ("video_codec", CardOverlayPosition.TopLeft, false),
        ("container", CardOverlayPosition.BottomLeft, false),
        ("aspect_ratio", CardOverlayPosition.BottomRight, false),
        ("release_type", CardOverlayPosition.BottomLeft, true),
        ("edition", CardOverlayPosition.BottomLeft, false),
        ("multi_audio", CardOverlayPosition.BottomRight, false),
        ("multi_sub", CardOverlayPosition.BottomRight, false),
        ("rating_imdb", CardOverlayPosition.LeftEdge, false),
        ("rating_tmdb", CardOverlayPosition.LeftEdge, false),
        ("rating_rt", CardOverlayPosition.LeftEdge, false),
        ("rating_rt_audience", CardOverlayPosition.LeftEdge, false),
        ("content_rating", CardOverlayPosition.BottomRight, false),
        ("advisory_age", CardOverlayPosition.BottomRight, false),
        ("year", CardOverlayPosition.BottomLeft, false),
        ("runtime", CardOverlayPosition.BottomLeft, false),
        ("original_language", CardOverlayPosition.BottomLeft, false),
        ("studio", CardOverlayPosition.BottomRight, false),
        ("network", CardOverlayPosition.BottomRight, false),
        ("show_status", CardOverlayPosition.RightEdge, false),
        ("request_status", CardOverlayPosition.TopLeft, true),
        ("availability", CardOverlayPosition.TopLeft, false),
    ];

    private CardOverlayPreferencesReference(bool enabled, string source, string? sourceDocument, CardOverlayPreset preset,
        CardOverlayStyle? style, IReadOnlyDictionary<string, Item> items, IReadOnlyList<string> order,
        IReadOnlyDictionary<string, CardOverlayImage> images)
    {
        Enabled = enabled;
        Source = source;
        SourceDocument = sourceDocument;
        Preset = preset;
        Style = style;
        _items = items;
        _order = order;
        Images = images;
    }

    public bool Enabled { get; }
    public string Source { get; }
    public string? SourceDocument { get; }
    public CardOverlayPreset Preset { get; }
    public CardOverlayStyle? Style { get; }
    public IReadOnlyDictionary<string, CardOverlayImage> Images { get; }

    public static CardOverlayPreferencesReference FromResponses(JsonElement effective, JsonElement config)
    {
        var profileDocument = Setting(effective, "ui.card_overlays");
        var serverDocument = Field(config, "defaults");
        var hasProfile = IsSet(profileDocument);
        var hasServer = IsSet(serverDocument);
        var enabled = Boolean(Setting(effective, "ui.card_overlays_enabled")) ?? Boolean(Field(config, "enabled")) ?? true;
        var images = new Dictionary<string, CardOverlayImage>(StringComparer.Ordinal);
        foreach (var image in Entries(Field(config, "images")))
        {
            if (!IsImageRef(Text(Field(image, "ref"))) || Text(Field(image, "ref")) is not { } imageRef) continue;
            var width = Integer(Field(image, "width")) ?? 0;
            var height = Integer(Field(image, "height")) ?? 0;
            images[imageRef] = new(imageRef, width, height);
        }

        return Parse(hasProfile ? profileDocument : serverDocument,
            hasProfile ? "profile" : hasServer ? "server-default" : "built-in", enabled, images);
    }

    private static CardOverlayPreferencesReference Parse(JsonElement raw, string source, bool enabled, IReadOnlyDictionary<string, CardOverlayImage> images)
    {
        using var decoded = DecodeLegacy(raw);
        var doc = decoded?.RootElement ?? raw;
        var document = IsSet(raw) ? Text(raw) ?? raw.GetRawText() : null;
        var isV2 = Integer(Field(doc, "version")) == 2
            || Text(Field(doc, "preset")) is not null && Field(doc, "items").ValueKind == JsonValueKind.Object;
        var preset = isV2 ? Text(Field(doc, "preset")) switch
        {
            "minimal" => CardOverlayPreset.Minimal, "vibrant" => CardOverlayPreset.Vibrant,
            "pill" => CardOverlayPreset.Pill, "square" => CardOverlayPreset.Square,
            "plate" => CardOverlayPreset.Plate, "band" => CardOverlayPreset.Band, _ => CardOverlayPreset.Classic,
        } : CardOverlayPreset.Classic;

        var storedItems = isV2 ? Field(doc, "items") : doc;
        var items = new Dictionary<string, Item>(StringComparer.Ordinal);
        foreach (var (id, position, defaultEnabled) in Registry)
        {
            var item = Field(storedItems, id);
            var image = Text(Field(item, "image"));
            var values = Field(item, "valueImages");
            var matches = values.ValueKind == JsonValueKind.Object
                ? values.EnumerateObject().Where(entry => entry.Name.Length > 0
                    && Text(entry.Value) is { } value && images.ContainsKey(value)).Take(32)
                    .ToDictionary(entry => entry.Name, entry => entry.Value.GetString()!, StringComparer.Ordinal)
                : EmptyImages;
            items[id] = new(Boolean(Field(item, "enabled")) ?? defaultEnabled,
                ParsePosition(Text(Field(item, "position"))) ?? position, Color(Field(item, "accentColor"), 6),
                Boolean(Field(item, "showIcon")), image is not null && images.ContainsKey(image) ? image : null, matches);
        }

        var customOrder = isV2 ? Entries(Field(doc, "order")).Select(Text).OfType<string>().Where(items.ContainsKey) : [];
        var order = customOrder.Concat(Registry.Select(item => item.Id)).Distinct(StringComparer.Ordinal).ToArray();
        return new(enabled, source, document, preset, isV2 ? ParseStyle(Field(doc, "style")) : null, items, order, images);
    }

    public IReadOnlyList<CardOverlayBadge> Resolve(IReadOnlyDictionary<string, CardOverlayValue> values)
    {
        if (!Enabled || values.Count == 0) return [];
        var combined = _items["resolution_hdr"].Enabled;
        var full = _items["resolution_hdr_audio"].Enabled;
        var badges = new List<CardOverlayBadge>();
        Span<int> counts = stackalloc int[5];
        foreach (var id in _order)
        {
            var item = _items[id];
            if (!item.Enabled || (id is "resolution" or "hdr") && (combined || full)
                || full && id is ("audio" or "resolution_hdr") || !values.TryGetValue(id, out var value)) continue;
            var position = item.Position;
            var limit = position is CardOverlayPosition.LeftEdge or CardOverlayPosition.RightEdge ? 4 : 3;
            if (counts[(int)position] >= limit) continue;
            counts[(int)position]++;
            var replacement = value.Key is { } key ? item.ValueImages.GetValueOrDefault(key) : null;
            var label = value.Score is { } score && (item.Image is not null || Preset == CardOverlayPreset.Plate) ? score : value.Label;
            badges.Add(new(id, position, label, item.Accent ?? value.Accent, item.ShowIcon, item.Image, replacement, value.SourceMark));
        }
        return badges;
    }

    private static CardOverlayStyle? ParseStyle(JsonElement style)
    {
        if (style.ValueKind != JsonValueKind.Object) return null;
        var shape = Text(Field(style, "shape"));
        var weight = Text(Field(style, "fontWeight")) switch
        {
            "regular" => (int?)400, "semibold" => 600, "extrabold" => 800, _ => null,
        };
        return new(Number(Field(style, "size")) is >= 0.75 and <= 2 and var size ? size : null,
            shape is "pill" or "rounded" or "square" ? shape : null,
            Color(Field(style, "background"), 8), Color(Field(style, "textColor"), 6), Color(Field(style, "borderColor"), 8),
            Number(Field(style, "borderWidth")) is >= 0 and <= 3 and var border && border == Math.Truncate(border) ? border : null,
            weight, Boolean(Field(style, "uppercase")), Boolean(Field(style, "shadow")));
    }

    private static CardOverlayPosition? ParsePosition(string? value) => value switch
    {
        "top-left" => CardOverlayPosition.TopLeft, "bottom-left" => CardOverlayPosition.BottomLeft,
        "bottom-right" => CardOverlayPosition.BottomRight, "left-edge" => CardOverlayPosition.LeftEdge,
        "right-edge" or "top-right" => CardOverlayPosition.RightEdge, _ => null,
    };

    private static JsonDocument? DecodeLegacy(JsonElement raw)
    {
        if (Text(raw) is not { Length: > 0 } text) return null;
        try { return JsonDocument.Parse(text); }
        catch (JsonException) { return null; }
    }

    private static JsonElement Setting(JsonElement response, string key) =>
        Entries(Field(response, "items")).Where(item => Text(Field(item, "key")) == key)
            .Select(item => Field(item, "value")).FirstOrDefault();

    private static bool IsSet(JsonElement value) => value.ValueKind is not (JsonValueKind.Null or JsonValueKind.Undefined);
    private static JsonElement Field(JsonElement value, string name) =>
        value.ValueKind == JsonValueKind.Object && value.TryGetProperty(name, out var field) ? field : default;
    private static IEnumerable<JsonElement> Entries(JsonElement value) =>
        value.ValueKind == JsonValueKind.Array ? value.EnumerateArray() : [];
    private static string? Text(JsonElement value) => value.ValueKind == JsonValueKind.String ? value.GetString() : null;
    private static bool? Boolean(JsonElement value) => value.ValueKind switch { JsonValueKind.True => true, JsonValueKind.False => false, _ => null };
    private static double? Number(JsonElement value) =>
        value.ValueKind == JsonValueKind.Number && value.TryGetDouble(out var number) ? number : null;
    private static int? Integer(JsonElement value) =>
        value.ValueKind == JsonValueKind.Number && value.TryGetInt32(out var number) ? number : null;
    private static string? Color(JsonElement value, int digits) => Text(value) is { } color && color.Length == digits + 1
        && color[0] == '#' && color.AsSpan(1).IndexOfAnyExcept("0123456789abcdefABCDEF") < 0 ? color : null;
    private static bool IsImageRef(string? value) => value is { Length: 69 } && value.EndsWith(".webp", StringComparison.Ordinal)
        && value.AsSpan(0, 64).IndexOfAnyExcept("0123456789abcdef") < 0;
}

internal static class CardOverlayMetricsReference
{
    private readonly record struct Preset(double Font, double Inline, double Block, double Border, double Radius, double Gap,
        double Icon, double IconGap, int Weight, int Tracking, bool BoxShadow = false, bool TextShadow = false);

    public static CardOverlayMetrics Measure(CardOverlayPreset preset, CardOverlayStyle? style, double cardWidth,
        bool wide, double referencePosterWidth, double rasterScale)
    {
        var source = preset switch
        {
            CardOverlayPreset.Minimal => new Preset(9, 4, 0, 0, 8, 2, 10, 4, 600, 100, TextShadow: true),
            CardOverlayPreset.Vibrant => new Preset(10, 8, 2, 0, 10, 4, 12, 4, 700, 25, BoxShadow: true),
            CardOverlayPreset.Pill => new Preset(10, 10, 4, 1, 0, 4, 12, 4, 600, 25),
            CardOverlayPreset.Square => new Preset(9, 6, 2, 0, 8, 2, 10, 4, 700, 100),
            CardOverlayPreset.Plate => new Preset(12, 7, 4, 1, 6, 4, 13, 5, 800, 25, BoxShadow: true),
            CardOverlayPreset.Band => new Preset(12.5, 0, 1, 0, 0, 7, 13, 3, 800, 0, TextShadow: true),
            _ => new Preset(10, 8, 2, 1, 0, 4, 11, 4, 600, 25),
        };
        var scale = (wide ? referencePosterWidth : cardWidth) / CardOverlayMetrics.ReferenceWidth;
        var contentScale = scale * (style?.Size ?? 1);
        var font = source.Font * contentScale;
        var inline = source.Inline * contentScale;
        var block = source.Block * contentScale;
        var background = ParseColor(style?.Background);
        var border = (style?.BorderWidth ?? source.Border) * scale;
        if (background is { A: > 0 } || style?.BorderWidth is > 0)
        {
            inline = Math.Max(inline, 0.6 * font);
            block = Math.Max(block, 0.2 * font);
        }
        if (border > 0) border = Math.Max(1, Math.Floor(border * rasterScale)) / rasterScale;
        var radius = style?.Shape switch
        {
            "pill" => 0, "rounded" => 6, "square" => 2, _ => source.Radius,
        } * scale;
        if (radius == 0 && (style?.Shape == "pill"
            || style?.Shape is null && preset is CardOverlayPreset.Classic or CardOverlayPreset.Pill))
            radius = (font + 2 * (block + border)) / 2;

        return new(scale, font, inline, block, border, radius, source.Gap * contentScale, source.Icon * contentScale,
            source.IconGap * contentScale, style?.Weight ?? source.Weight, source.Tracking, style?.Uppercase ?? true,
            style?.Shadow ?? source.BoxShadow, background is not { A: >= 128 }
                && (source.TextShadow || background is not null && style?.Shadow != false));
    }

    public static CardOverlayColor? ParseColor(string? hex) =>
        hex is { Length: 7 or 9 } && uint.TryParse(hex.AsSpan(1), NumberStyles.HexNumber, CultureInfo.InvariantCulture, out var value)
            ? hex.Length == 7 ? new((byte)(value >> 16), (byte)(value >> 8), (byte)value)
                : new((byte)(value >> 24), (byte)(value >> 16), (byte)(value >> 8), (byte)value)
            : null;

    public static CardOverlayColor Tint(CardOverlayColor source, CardOverlayColor accent, double share)
    {
        var sourceAlpha = source.A;
        var alpha = (1 - share) * sourceAlpha + share * accent.A;
        if (alpha <= 0) return default;
        byte Mix(byte s, byte t) => (byte)Math.Round(((1 - share) * sourceAlpha * s + share * accent.A * t) / alpha);
        return new(Mix(source.R, accent.R), Mix(source.G, accent.G), Mix(source.B, accent.B), (byte)Math.Round(alpha));
    }

    private static double Luminance(CardOverlayColor c) => 0.2126 * Linear(c.R) + 0.7152 * Linear(c.G) + 0.0722 * Linear(c.B);
    private static double Linear(byte value)
    {
        var channel = value / 255.0;
        return channel <= 0.03928 ? channel / 12.92 : Math.Pow((channel + 0.055) / 1.055, 2.4);
    }
    public static double Contrast(CardOverlayColor a, CardOverlayColor b) =>
        (Math.Max(Luminance(a), Luminance(b)) + 0.05) / (Math.Min(Luminance(a), Luminance(b)) + 0.05);
    public static CardOverlayColor ReadableText(CardOverlayColor c) =>
        Contrast(c, new(0, 0, 0)) > Contrast(c, new(255, 255, 255)) ? new(0, 0, 0) : new(255, 255, 255);
}

internal static class CardOverlayValuesReference
{
    internal static IReadOnlyDictionary<string, CardOverlayValue> FromCatalog(CatalogItem item)
    {
        var result = new Dictionary<string, CardOverlayValue>(StringComparer.Ordinal);
        void Add(string id, string? label, string? key = null, string? accent = null)
        {
            if (!string.IsNullOrWhiteSpace(label)) result.Add(id, new(label, key, Accent: accent));
        }

        void Rating(string id, string mark, double? value, bool percent = false)
        {
            if (value is not { } rating || rating <= 0 || rating > (percent ? 100 : 10)) return;
            var score = rating.ToString(percent ? "0" : "0.0", CultureInfo.InvariantCulture) + (percent ? "%" : "");
            result.Add(id, new($"{mark} {score}", SourceMark: mark, Score: score));
        }

        var overlay = item.OverlaySummary;
        var resolution = BrowseFeedReference.PrettyResolution(overlay?.Resolution);
        var hdr = overlay?.Hdr;
        var suffix = string.IsNullOrEmpty(hdr) ? null : hdr.Contains("DV", StringComparison.Ordinal) ? "DV"
            : hdr.Contains("HDR10+", StringComparison.Ordinal) ? "HDR10+" : "HDR";
        Add("resolution", resolution, overlay?.Resolution);
        Add("hdr", hdr, hdr);
        if (resolution is not null) Add("resolution_hdr", Join(resolution, suffix), Join(overlay?.Resolution, hdr));
        Add("resolution_hdr_audio", Join(resolution, suffix, overlay?.Audio), Join(overlay?.Resolution, hdr, overlay?.Audio));
        Add("audio", overlay?.Audio, overlay?.Audio);
        Add("audio_channels", overlay?.AudioChannels, overlay?.AudioChannels);
        Add("video_codec", overlay?.VideoCodec, overlay?.VideoCodec);
        Add("container", overlay?.Container, overlay?.Container);
        Add("aspect_ratio", overlay?.AspectRatio, overlay?.AspectRatio);
        Add("release_type", overlay?.ReleaseType, overlay?.ReleaseType);
        Add("edition", overlay?.Edition, overlay?.Edition);
        if (overlay?.MultiAudio == true) Add("multi_audio", "Multi Audio");
        if (overlay?.MultiSub == true) Add("multi_sub", "Multi Subs");
        Rating("rating_imdb", "IMDb", item.RatingImdb);
        Rating("rating_tmdb", "TMDB", item.RatingTmdb);
        Rating("rating_rt", "RT", item.RatingRtCritic, percent: true);
        Rating("rating_rt_audience", "RT Audience", item.RatingRtAudience, percent: true);
        Add("content_rating", item.ContentRating, item.ContentRating);
        if (item.AdvisoryAge is > 0 and var age) Add("advisory_age", $"{age}+");
        if (item.Year is > 0 and var year) Add("year", year.ToString(CultureInfo.InvariantCulture));
        Add("runtime", BrowseFeedReference.Runtime(item.Runtime));
        Add("original_language", LanguageName(item.OriginalLanguage), item.OriginalLanguage);
        var studio = First(item.Studios);
        var network = First(item.Networks);
        Add("studio", studio, studio);
        Add("network", network, network);
        var status = item.ShowStatus?.ToLowerInvariant() switch
        {
            "returning" or "returning series" or "continuing" or "in_production" or "in production" => "Returning",
            "ended" => "Ended", "cancelled" or "canceled" => "Cancelled", "upcoming" or "planned" => "Upcoming",
            _ => item.ShowStatus,
        };
        Add("show_status", status, status);
        if (item.Availability is { Have: { } have, Total: > 0 and var total })
            Add("availability", have >= total ? "Complete" : $"{have}/{total}", accent: have >= total ? "#21c452" : "#f59e0b");

        return result;
    }

    private static string Join(params string?[] parts) => string.Join(' ', parts.Where(part => !string.IsNullOrEmpty(part)));
    private static string? First(IEnumerable<string>? values) =>
        values?.FirstOrDefault(value => !string.IsNullOrWhiteSpace(value))?.Trim();

    internal static string? LanguageName(string? code)
    {
        if (string.IsNullOrWhiteSpace(code)) return null;
        try { return CultureInfo.GetCultureInfo(code).DisplayName; }
        catch (CultureNotFoundException) { return code; }
    }
}
