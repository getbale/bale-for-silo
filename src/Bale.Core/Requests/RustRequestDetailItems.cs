using Bale.Core.Browse;
using Bale.Core.Detail;

namespace Bale.Core.Requests;

/// <summary>
/// Request Detail drawn by bale_ui.dll's Detail page (debug switch rust-requests; ui-pages.md B.2 item 11): Detail's
/// hero and info box, the request's action row, and one More like this rail, as <see cref="RustDetailItems.Json"/>
/// writes them. Picture keys are the artwork URLs themselves.
/// </summary>
public static class RustRequestDetailItems
{
    public const string RailTitle = "More like this";

    /// <summary>The hero: text title, metadata line, synopsis and the details line (credit, then the request facts);
    /// <paramref name="alert"/>: a failed action's message, last on the details line.</summary>
    public static RustLandingHero Hero(RequestDetailState state, string? alert = null)
    {
        var detail = state.Detail;
        var (title, subtitle) = DetailTitle.Split(detail.Title ?? string.Empty);
        var metadata = HeroMetadata.FromRequest(detail);
        return new(title.ToUpperInvariant(), null, RequestPresentation.Image(detail.BackdropPath, backdrop: true)?.ToString(),
            RustLandingItems.MetadataTexts(metadata), RustLandingItems.Ratings(metadata), detail.Overview ?? string.Empty,
            state.DetailsLine, subtitle?.ToUpperInvariant() ?? string.Empty, RustLandingItems.CreditPart(state.Credit))
        {
            Alert = alert ?? string.Empty,
        };
    }

    public static RustLandingHero LandingHero(RequestTitle item, RequestDetailState? loaded = null)
    {
        var stub = new Bale.Core.Api.Models.RequestMediaDetail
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
        var facts = HeroMetadata.FromRequest(stub);
        var metadata = facts with { Leading = [.. facts.Leading, RequestPresentation.MediaTypeLabel(item.MediaType)], Trailing = [] };
        if (loaded is not null)
            metadata = metadata with { Ratings = HeroMetadata.FromRequest(state.Detail).Ratings };
        return Hero(state) with
        {
            Backdrop = item.BackdropUrl?.AbsoluteUri,
            Synopsis = item.Overview ?? string.Empty,
            Metadata = RustLandingItems.MetadataTexts(metadata),
            Ratings = RustLandingItems.Ratings(metadata),
            Details = state.LandingDetailsLine(),
        };
    }

    public static RustLandingCard LandingCard(RequestTitle item, RustLandingHero? hero = null) =>
        new(Card(item), false, hero ?? LandingHero(item));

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

    /// <summary>
    /// More like this: posters without file badges; a title in the library carries the check (B.1). Empty when there
    /// are no recommendations (no heading).
    /// </summary>
    public static RustDetailSection Rail(IReadOnlyList<RequestTitle> items) => new(RailTitle, null, "poster",
        items.Select(Card).ToList(), Array.Empty<string>());

    private static RustGridItem Card(RequestTitle item)
    {
        var inLibrary = item.Progress?.Display == RequestDisplay.InLibrary;
        var name = string.Join(", ", new[] { item.Title, item.Year is > 0 ? item.Year.Value.ToString(System.Globalization.CultureInfo.CurrentCulture) : null,
            inLibrary ? "In your library" : null }.OfType<string>());
        return new(item.Key, item.Title, name, item.PosterUrl?.AbsoluteUri, null, inLibrary, null, Array.Empty<RustGridBadge>());
    }
}
