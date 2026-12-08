using System.Runtime.InteropServices;
using System.Text.Json;
using Bale.Core.Browse;

namespace Bale.Core.Native;

internal sealed record CardOverlayStyleDto(
    double? Size,
    string? Shape,
    string? Background,
    string? TextColor,
    string? BorderColor,
    double? BorderWidth,
    int? Weight,
    bool? Uppercase,
    bool? Shadow)
{
    public CardOverlayStyle ToManaged() =>
        new(Size, Shape, Background, TextColor, BorderColor, BorderWidth, Weight, Uppercase, Shadow);
}

internal sealed record CardOverlayImageDto(string Ref, int Width, int Height)
{
    public CardOverlayImage ToManaged() => new(Ref, Width, Height);
}

internal sealed record CardOverlayItemConfigDto(
    bool Enabled,
    string Position,
    string? Accent,
    bool? ShowIcon,
    string? Image,
    Dictionary<string, string> ValueImages);

internal sealed record CardOverlayPreferencesDto(
    bool Enabled,
    string Source,
    string? SourceDocument,
    string Preset,
    CardOverlayStyleDto? Style,
    Dictionary<string, CardOverlayItemConfigDto> Items,
    string[] Order,
    Dictionary<string, CardOverlayImageDto> Images);

internal sealed record CardOverlayValueDto(
    string Label,
    string? Key,
    string? SourceMark,
    string? Score,
    string? Accent)
{
    public static CardOverlayValueDto FromManaged(CardOverlayValue value) =>
        new(value.Label, value.Key, value.SourceMark, value.Score, value.Accent);

    public CardOverlayValue ToManaged() =>
        new(Label, Key, SourceMark, Score, Accent);
}

internal sealed record CardOverlayBadgeDto(
    string Id,
    string Position,
    string Label,
    string? Accent,
    bool? ShowIcon,
    string? IconImage,
    string? ReplacementImage,
    string? SourceMark)
{
    public CardOverlayBadge ToManaged() => new(
        Id,
        BaleCoreCardOverlay.ParsePosition(Position),
        Label,
        Accent,
        ShowIcon,
        IconImage,
        ReplacementImage,
        SourceMark);
}

internal sealed record CardOverlayResolveArgsDto(
    bool Enabled,
    string Preset,
    Dictionary<string, CardOverlayItemConfigDto> Items,
    string[] Order,
    Dictionary<string, CardOverlayValueDto> Values);

internal sealed record CardOverlayCatalogValuesArgsDto(
    string? RawResolution,
    string? PrettyResolution,
    string? Hdr,
    string? Audio,
    string? AudioChannels,
    string? VideoCodec,
    string? Container,
    string? AspectRatio,
    string? ReleaseType,
    string? Edition,
    bool? MultiAudio,
    bool? MultiSub,
    double? RatingImdb,
    double? RatingTmdb,
    double? RatingRtCritic,
    double? RatingRtAudience,
    string? ContentRating,
    long? AdvisoryAge,
    long? Year,
    string? RuntimeLabel,
    string? OriginalLanguage,
    string? OriginalLanguageName,
    string[]? Studios,
    string[]? Networks,
    string? ShowStatus,
    long? AvailabilityHave,
    long? AvailabilityTotal);

[StructLayout(LayoutKind.Sequential)]
internal struct NativeCardOverlayColor
{
    public byte R;
    public byte G;
    public byte B;
    public byte A;

    public static NativeCardOverlayColor From(CardOverlayColor color) => new()
    {
        R = color.R,
        G = color.G,
        B = color.B,
        A = color.A,
    };

    public readonly CardOverlayColor ToManaged() => new(R, G, B, A);
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeCardOverlayStyle
{
    public double Size;
    public double BorderWidth;
    public int Weight;
    public int Shape;
    public NativeCardOverlayColor Background;
    public byte HasSize;
    public byte HasBackground;
    public byte HasBorderWidth;
    public byte HasWeight;
    public byte HasUppercase;
    public byte Uppercase;
    public byte HasShadow;
    public byte Shadow;
    private byte _pad0;
    private byte _pad1;
    private byte _pad2;
    private byte _pad3;

    public static NativeCardOverlayStyle From(CardOverlayStyle style)
    {
        var bg = CardOverlayColor.Parse(style.Background);
        return new NativeCardOverlayStyle
        {
            Size = style.Size ?? 0,
            BorderWidth = style.BorderWidth ?? 0,
            Weight = style.Weight ?? 0,
            Shape = style.Shape switch
            {
                null => 0,
                "pill" => 1,
                "rounded" => 2,
                "square" => 3,
                _ => 4,
            },
            Background = bg is { } c ? NativeCardOverlayColor.From(c) : default,
            HasSize = Convert.ToByte(style.Size.HasValue),
            HasBackground = Convert.ToByte(bg.HasValue),
            HasBorderWidth = Convert.ToByte(style.BorderWidth.HasValue),
            HasWeight = Convert.ToByte(style.Weight.HasValue),
            HasUppercase = Convert.ToByte(style.Uppercase.HasValue),
            Uppercase = Convert.ToByte(style.Uppercase == true),
            HasShadow = Convert.ToByte(style.Shadow.HasValue),
            Shadow = Convert.ToByte(style.Shadow == true),
        };
    }
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeCardOverlayMetrics
{
    public double Scale;
    public double FontSize;
    public double PaddingInline;
    public double PaddingBlock;
    public double Border;
    public double Radius;
    public double StackGap;
    public double IconSize;
    public double IconGap;
    public int Weight;
    public int Tracking;
    public byte Uppercase;
    public byte BoxShadow;
    public byte TextShadow;
    private byte _pad0;
    private byte _pad1;
    private byte _pad2;
    private byte _pad3;
    private byte _pad4;

    public readonly CardOverlayMetrics ToManaged() => new(
        Scale,
        FontSize,
        PaddingInline,
        PaddingBlock,
        Border,
        Radius,
        StackGap,
        IconSize,
        IconGap,
        Weight,
        Tracking,
        Uppercase != 0,
        BoxShadow != 0,
        TextShadow != 0);
}

internal static unsafe class BaleCoreCardOverlay
{
    private const string Library = "bale_core";

    internal static CardOverlayPreferencesDto FromResponses(JsonElement effective, JsonElement config) =>
        BaleCoreNative.Call(
            "card_overlay.from_responses",
            writer =>
            {
                writer.WritePropertyName("effective");
                if (effective.ValueKind == JsonValueKind.Undefined)
                    writer.WriteNullValue();
                else
                    writer.WriteRawValue(effective.GetRawText(), skipInputValidation: true);

                writer.WritePropertyName("config");
                if (config.ValueKind == JsonValueKind.Undefined)
                    writer.WriteNullValue();
                else
                    writer.WriteRawValue(config.GetRawText(), skipInputValidation: true);
            },
            BaleCoreJson.Default.CardOverlayPreferencesDto);

    internal static CardOverlayBadge[] Resolve(
        bool enabled,
        CardOverlayPreset preset,
        Dictionary<string, CardOverlayItemConfigDto> items,
        string[] order,
        IReadOnlyDictionary<string, CardOverlayValue> values)
    {
        var dtoValues = new Dictionary<string, CardOverlayValueDto>(values.Count, StringComparer.Ordinal);
        foreach (var (key, value) in values)
            dtoValues[key] = CardOverlayValueDto.FromManaged(value);

        var arg = new CardOverlayResolveArgsDto(enabled, FormatPreset(preset), items, order, dtoValues);
        var result = BaleCoreNative.Call(
            "card_overlay.resolve",
            arg,
            BaleCoreJson.Default.CardOverlayResolveArgsDto,
            BaleCoreJson.Default.CardOverlayBadgeDtoArray);

        if (result.Length == 0) return [];
        var badges = new CardOverlayBadge[result.Length];
        for (int i = 0; i < result.Length; i++)
            badges[i] = result[i].ToManaged();
        return badges;
    }

    internal static Dictionary<string, CardOverlayValue> ValuesFromCatalog(CardOverlayCatalogValuesArgsDto arg)
    {
        var raw = BaleCoreNative.Call(
            "card_overlay.values_from_catalog",
            arg,
            BaleCoreJson.Default.CardOverlayCatalogValuesArgsDto,
            BaleCoreJson.Default.DictionaryStringCardOverlayValueDto);

        var result = new Dictionary<string, CardOverlayValue>(raw.Count, StringComparer.Ordinal);
        foreach (var (key, value) in raw)
            result[key] = value.ToManaged();
        return result;
    }

    internal static CardOverlayMetrics MeasureMetrics(
        CardOverlayPreset preset,
        CardOverlayStyle? style,
        double cardWidth,
        bool wide,
        double referencePosterWidth,
        double rasterScale)
    {
        BaleCoreNative.EnsureLoaded();
        if (style is null)
        {
            return bale_core_card_overlay_metrics_measure(
                (int)preset, null, cardWidth, Convert.ToByte(wide), referencePosterWidth, rasterScale).ToManaged();
        }
        var nativeStyle = NativeCardOverlayStyle.From(style);
        return bale_core_card_overlay_metrics_measure(
            (int)preset, &nativeStyle, cardWidth, Convert.ToByte(wide), referencePosterWidth, rasterScale).ToManaged();
    }

    internal static CardOverlayColor? ParseColor(string? hex)
    {
        if (hex is null) return null;
        BaleCoreNative.EnsureLoaded();
        NativeCardOverlayColor color = default;
        fixed (char* ptr = hex)
        {
            return bale_core_card_overlay_color_parse(ptr, hex.Length, &color) != 0
                ? color.ToManaged()
                : null;
        }
    }

    internal static CardOverlayColor TintColor(CardOverlayColor source, CardOverlayColor accent, double share)
    {
        BaleCoreNative.EnsureLoaded();
        return bale_core_card_overlay_color_tint(
            NativeCardOverlayColor.From(source),
            NativeCardOverlayColor.From(accent),
            share).ToManaged();
    }

    internal static double ColorContrast(CardOverlayColor left, CardOverlayColor right)
    {
        BaleCoreNative.EnsureLoaded();
        return bale_core_card_overlay_color_contrast(
            NativeCardOverlayColor.From(left),
            NativeCardOverlayColor.From(right));
    }

    internal static CardOverlayColor ReadableTextColor(CardOverlayColor color)
    {
        BaleCoreNative.EnsureLoaded();
        return bale_core_card_overlay_color_readable_text(NativeCardOverlayColor.From(color)).ToManaged();
    }

    internal static CardOverlayPreset ParsePreset(string value) => value switch
    {
        "minimal" => CardOverlayPreset.Minimal,
        "vibrant" => CardOverlayPreset.Vibrant,
        "pill" => CardOverlayPreset.Pill,
        "square" => CardOverlayPreset.Square,
        "plate" => CardOverlayPreset.Plate,
        "band" => CardOverlayPreset.Band,
        _ => CardOverlayPreset.Classic,
    };

    internal static string FormatPreset(CardOverlayPreset preset) => preset switch
    {
        CardOverlayPreset.Minimal => "minimal",
        CardOverlayPreset.Vibrant => "vibrant",
        CardOverlayPreset.Pill => "pill",
        CardOverlayPreset.Square => "square",
        CardOverlayPreset.Plate => "plate",
        CardOverlayPreset.Band => "band",
        _ => "classic",
    };

    internal static CardOverlayPosition ParsePosition(string value) => value switch
    {
        "top_left" => CardOverlayPosition.TopLeft,
        "bottom_left" => CardOverlayPosition.BottomLeft,
        "bottom_right" => CardOverlayPosition.BottomRight,
        "left_edge" => CardOverlayPosition.LeftEdge,
        "right_edge" => CardOverlayPosition.RightEdge,
        _ => throw new InvalidOperationException($"Unknown CardOverlayPosition: {value}"),
    };

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern NativeCardOverlayMetrics bale_core_card_overlay_metrics_measure(
        int preset,
        NativeCardOverlayStyle* style,
        double cardWidth,
        byte wide,
        double referencePosterWidth,
        double rasterScale);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern byte bale_core_card_overlay_color_parse(
        char* chars,
        int length,
        NativeCardOverlayColor* outColor);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern NativeCardOverlayColor bale_core_card_overlay_color_tint(
        NativeCardOverlayColor source,
        NativeCardOverlayColor accent,
        double share);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern double bale_core_card_overlay_color_contrast(
        NativeCardOverlayColor left,
        NativeCardOverlayColor right);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern NativeCardOverlayColor bale_core_card_overlay_color_readable_text(
        NativeCardOverlayColor color);
}
