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
    private const string Library = "bale_native";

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
}
