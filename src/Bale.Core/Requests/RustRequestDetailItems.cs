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
