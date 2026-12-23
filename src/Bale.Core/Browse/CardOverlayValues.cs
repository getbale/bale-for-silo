using System.Globalization;
using Bale.Core.Api.Models;
using Bale.Core.Native;

namespace Bale.Core.Browse;

internal static class CardOverlayValues
{
    internal static IReadOnlyDictionary<string, CardOverlayValue> FromCatalog(CatalogItem item)
    {
        var overlay = item.OverlaySummary;
        return BaleCoreCardOverlay.ValuesFromCatalog(new CardOverlayCatalogValuesArgsDto(
            RawResolution: overlay?.Resolution,
            PrettyResolution: BrowseFeed.PrettyResolution(overlay?.Resolution),
            Hdr: overlay?.Hdr,
            Audio: overlay?.Audio,
            AudioChannels: overlay?.AudioChannels,
            VideoCodec: overlay?.VideoCodec,
            Container: overlay?.Container,
            AspectRatio: overlay?.AspectRatio,
            ReleaseType: overlay?.ReleaseType,
            Edition: overlay?.Edition,
            MultiAudio: overlay?.MultiAudio,
            MultiSub: overlay?.MultiSub,
            RatingImdb: item.RatingImdb,
            RatingTmdb: item.RatingTmdb,
            RatingRtCritic: item.RatingRtCritic,
            RatingRtAudience: item.RatingRtAudience,
            ContentRating: item.ContentRating,
            AdvisoryAge: item.AdvisoryAge,
            Year: item.Year,
            RuntimeLabel: BrowseFeed.Runtime(item.Runtime),
            OriginalLanguage: item.OriginalLanguage,
            OriginalLanguageName: LanguageName(item.OriginalLanguage),
            Studios: item.Studios?.ToArray(),
            Networks: item.Networks?.ToArray(),
            ShowStatus: item.ShowStatus,
            AvailabilityHave: item.Availability?.Have,
            AvailabilityTotal: item.Availability?.Total));
    }

    internal static string? LanguageName(string? code)
    {
        if (string.IsNullOrWhiteSpace(code)) return null;
        try { return CultureInfo.GetCultureInfo(code).DisplayName; }
        catch (CultureNotFoundException) { return code; }
    }
}
