using System.Runtime.InteropServices;
using System.Text.Json;
using System.Text.Json.Serialization;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Native;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// Rust's rules for a card's badges (native/bale-core/src/card_overlay.rs), asked one by one. The app doesn't: it hands the
/// preferences to the page that draws the cards.
/// </summary>
internal static class CardOverlayCalls
{
    private static readonly JsonSerializerOptions Json = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
        UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow,
        Converters = { new JsonStringEnumConverter(JsonNamingPolicy.SnakeCaseLower) },
    };

    /// <summary>The preferences from the server's two answers: the viewer's own choice and the server's defaults.</summary>
    public static CardOverlayPreferences Read(JsonElement effective, JsonElement config) =>
        CardOverlayPreferences.Of(BaleCoreCardOverlay.FromResponses(effective, config));

    /// <summary>The badges of a card that has these values.</summary>
    public static IReadOnlyList<CardOverlayBadge> Resolve(this CardOverlayPreferences prefs, IReadOnlyDictionary<string, CardOverlayValue> values) =>
        Ask<CardOverlayBadge[]>("card_overlay.resolve",
            new { prefs.Native.Enabled, prefs.Native.Preset, prefs.Native.Items, prefs.Native.Order, Values = values });

    /// <summary>What the badges can show of a title.</summary>
    public static IReadOnlyDictionary<string, CardOverlayValue> ValuesFromCatalog(CatalogItem item)
    {
        var overlay = item.OverlaySummary;
        return Ask<Dictionary<string, CardOverlayValue>>("card_overlay.values_from_catalog", new
        {
            RawResolution = overlay?.Resolution,
            PrettyResolution = BrowseFeedReference.PrettyResolution(overlay?.Resolution),
            overlay?.Hdr,
            overlay?.Audio,
            overlay?.AudioChannels,
            overlay?.VideoCodec,
            overlay?.Container,
            overlay?.AspectRatio,
            overlay?.ReleaseType,
            overlay?.Edition,
            overlay?.MultiAudio,
            overlay?.MultiSub,
            item.RatingImdb,
            item.RatingTmdb,
            item.RatingRtCritic,
            item.RatingRtAudience,
            item.ContentRating,
            item.AdvisoryAge,
            item.Year,
            RuntimeLabel = BrowseFeedReference.Runtime(item.Runtime),
            item.OriginalLanguage,
            item.Studios,
            item.Networks,
            item.ShowStatus,
            AvailabilityHave = item.Availability?.Have,
            AvailabilityTotal = item.Availability?.Total,
        });
    }

    public static CardOverlayColor Tint(CardOverlayColor source, CardOverlayColor accent, double share)
    {
        BaleCoreNative.EnsureLoaded();
        return bale_core_card_overlay_color_tint(NativeCardOverlayColor.From(source), NativeCardOverlayColor.From(accent), share).ToManaged();
    }

    public static double Contrast(CardOverlayColor left, CardOverlayColor right)
    {
        BaleCoreNative.EnsureLoaded();
        return bale_core_card_overlay_color_contrast(NativeCardOverlayColor.From(left), NativeCardOverlayColor.From(right));
    }

    public static CardOverlayColor ReadableText(CardOverlayColor color)
    {
        BaleCoreNative.EnsureLoaded();
        return bale_core_card_overlay_color_readable_text(NativeCardOverlayColor.From(color)).ToManaged();
    }

    [DllImport("bale_native", CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern NativeCardOverlayColor bale_core_card_overlay_color_tint(NativeCardOverlayColor source, NativeCardOverlayColor accent,
        double share);

    [DllImport("bale_native", CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern double bale_core_card_overlay_color_contrast(NativeCardOverlayColor left, NativeCardOverlayColor right);

    [DllImport("bale_native", CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern NativeCardOverlayColor bale_core_card_overlay_color_readable_text(NativeCardOverlayColor color);

    private static TAnswer Ask<TAnswer>(string name, object argument) => BaleCoreNative.Call(name,
        JsonSerializer.SerializeToElement(argument, Json), BaleCoreJson.Default.JsonElement, BaleCoreJson.Default.JsonElement)
        .Deserialize<TAnswer>(Json)!;
}
