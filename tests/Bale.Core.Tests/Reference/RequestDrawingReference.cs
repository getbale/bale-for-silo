// How the Requests pages were drawn before that moved to Rust (docs/rust-port.md, "Page data"), for differential tests only:
// RustRequestDetailItems.cs, HeroMetadata.FromRequest, and what RequestDetailPage.RustV2.cs made of them in ShowRust and
// OpenRustReader.
using System.Globalization;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Detail;

namespace Bale.Core.Tests.Reference.Requests;

internal static class RequestDrawingReference
{
    public const string RailTitle = "More like this";

    /// <summary>Request Detail (ui-pages.md B.2 item 11): year, runtime or seasons, rating, type and genres, the TMDB score.</summary>
    public static HeroMetadata Metadata(RequestMediaDetail detail) => new(
        string.IsNullOrWhiteSpace(detail.ContentRating) ? null : detail.ContentRating.Trim().ToUpperInvariant(),
        HeroMetadataReference.Facts(detail.MediaType, detail.Year, detail.Runtime, detail.NumberOfSeasons),
        new[] { HeroMetadataReference.OutOfTen("tmdb", "TMDB", detail.VoteAverage) }.OfType<DisplayRating>().ToList(),
        HeroMetadata.SourceTokens(detail.MediaType, detail.Genres));

    /// <summary>The hero: text title, metadata line, synopsis and the details line (credit, then the request facts);
    /// <paramref name="alert"/>: a failed action's message, last on the details line.</summary>
    public static RustLandingHero Hero(RequestDetailState state, string? alert = null)
    {
        var detail = state.Detail;
        var (title, subtitle) = DetailTitle.Split(detail.Title ?? string.Empty);
        var metadata = Metadata(detail);
        return new(title.ToUpperInvariant(), null, RequestPresentation.Image(detail.BackdropPath, backdrop: true)?.ToString(),
            RustLandingItems.MetadataTexts(metadata), RustLandingItems.Ratings(metadata), detail.Overview ?? string.Empty,
            state.DetailsLine, subtitle?.ToUpperInvariant() ?? string.Empty, RustLandingItems.CreditPart(state.Credit))
        {
            Alert = alert ?? string.Empty,
        };
    }

    public static RustLandingHero LandingHero(RequestTitle item, RequestDetailState? loaded = null)
    {
        var stub = new RequestMediaDetail
        {
            Title = item.Title, Year = item.Year, MediaType = item.MediaType, Overview = item.Overview,
            VoteAverage = item.VoteAverage,
            Availability = item.Progress?.Display == RequestDisplay.InLibrary ? "available" : null,
            Request = item.Record is null ? item.Progress?.Display switch
            {
                RequestDisplay.Pending => new() { State = "pending", Reason = "already_requested" },
                RequestDisplay.OnTheWay => new() { State = "processing", Reason = "already_requested" },
                _ => null,
            } : null,
        };
        var state = loaded ?? new RequestDetailState(stub, item.Record);
        // B.2 item 12: year · Movie or Series · ratings. The label goes in Leading: LayoutV2Editorial.Metadata skips
        // Trailing's first entry (the source's type token) and shows only genres from it.
        var facts = Metadata(stub);
        var metadata = facts with { Leading = [.. facts.Leading, RequestPresentation.MediaTypeLabel(item.MediaType)], Trailing = [] };
        if (loaded is not null)
            metadata = metadata with { Ratings = Metadata(state.Detail).Ratings };
        return Hero(state) with
        {
            Backdrop = item.BackdropUrl?.AbsoluteUri,
            Synopsis = item.Overview ?? string.Empty,
            Metadata = RustLandingItems.MetadataTexts(metadata),
            Ratings = RustLandingItems.Ratings(metadata),
            Details = state.LandingDetailsLine(),
        };
    }

    /// <summary>A poster without file badges; a title in the library carries the check (B.1).</summary>
    public static RustGridItem Card(RequestTitle item)
    {
        var inLibrary = item.Progress?.Display == RequestDisplay.InLibrary;
        var name = string.Join(", ", new[] { item.Title, item.Year is > 0 ? item.Year.Value.ToString(CultureInfo.CurrentCulture) : null,
            inLibrary ? "In your library" : null }.OfType<string>());
        return new(item.Key, item.Title, name, item.PosterUrl?.AbsoluteUri, null, inLibrary, null, Array.Empty<RustGridBadge>());
    }

    /// <summary>The action row's JSON kinds, from <see cref="RequestDetailState.Actions"/>.</summary>
    public static IReadOnlyList<RustDetailAction> Actions(RequestDetailState state) => state.Actions
        .Select(action => new RustDetailAction(Kind(action.Kind), action.Label, On: action.On) { Icon = action.Icon })
        .ToArray();

    public static string Kind(RequestActionKind kind) => kind switch
    {
        RequestActionKind.Request => "request",
        RequestActionKind.Requesting => "requesting",
        RequestActionKind.RequestAgain => "request-again",
        RequestActionKind.OpenInLibrary => "open",
        RequestActionKind.Status => "status",
        RequestActionKind.Cancel => "cancel",
        _ => "follow",
    };

    /// <summary>ShowRust: Request Detail as bale_ui_detail_set reads it.</summary>
    public static string Detail(RequestDetailState shown, string? alert, Func<string, string> pictureKey)
    {
        var rail = new RustDetailSection(RailTitle, null, "poster", shown.Recommendations.Select(Card).ToList(), Array.Empty<string>());
        return RustDetailItems.Json(Hero(shown, alert), Actions(shown), rail.Shown ? [rail] : [], null, CardOverlayPreset.Classic, pictureKey);
    }

    /// <summary>OpenRustReader: the synopsis reader's text; null when it doesn't open.</summary>
    public static SynopsisReaderContent? Reader(RequestMediaDetail detail)
    {
        var text = LayoutV2Editorial.MetadataText(Metadata(detail));
        return string.IsNullOrWhiteSpace(detail.Overview) ? null
            : new(detail.Title ?? string.Empty, string.IsNullOrWhiteSpace(text) ? null : text, null, detail.Overview);
    }
}
