using System.Globalization;
using Bale.Core.Api.Models;
using Bale.Core.Native;

namespace Bale.Core.Requests;

public enum RequestDisplay { Pending, OnTheWay, InLibrary, Declined, Failed, Unavailable }

/// <summary>RequestDisplayState.kt / RequestProgress: one policy for cards, the preview and detail.</summary>
public sealed record RequestProgress(RequestDisplay Display, int CompletedSteps, int? CurrentStep,
    string ShortLabel, string LongLabel, string? Reason = null)
{
    public string DetailTitle => BaleCoreRequests.DetailTitle(this);

    public string? LibraryItemToOpen(string? contentId) =>
        Display == RequestDisplay.InLibrary && !string.IsNullOrWhiteSpace(contentId) ? contentId : null;
}

/// <summary>A page-unique row key also distinguishes a title shown on more than one shelf.</summary>
public sealed record RequestRow(string Key, string Title, IReadOnlyList<RequestTitle> Items, string? Eyebrow = null);

public sealed record RequestTitle(string Key, string MediaType, long TmdbId, string Title, long? Year,
    string? Overview, Uri? PosterUrl, Uri? BackdropUrl, RequestProgress? Progress, string? LibraryContentId,
    MediaRequest? Record = null, double? VoteAverage = null)
{
    public string? LibraryItemToOpen => Progress?.LibraryItemToOpen(LibraryContentId);
}

/// <summary>
/// The decisions are Rust (native/bale-core request_presentation.rs and request_rows.rs, docs/rust-port.md slice 22).
/// Artwork URLs, dates and the items themselves stay here.
/// </summary>
public static class RequestPresentation
{
    public const string UnconfirmedSubmit = "We couldn't confirm the request. Check My Requests before trying again.";
    public const string UnconfirmedCancel = "We couldn't confirm the cancellation. Refresh your requests to check it.";
    // RequestMutations.kt RequestActionCopy / strings_catalog.xml requests_remove_*: removing a failed request.
    public const string UnconfirmedRemove = "We couldn't confirm the removal. Refresh your requests to check it.";
    public const string Removed = "Request removed";
    public const string RemoveTitle = "Remove this request?";
    public const string RemoveConfirm = "Remove request";
    public const string RemoveKeep = "Keep request";
    public const string RemoveConflict = "This request changed since the list loaded, so it wasn't removed.";
    public static string RemoveMessage(string title) => $"Your failed request for \"{title}\" will be deleted. You can request the title again later.";

    /// <summary>
    /// MediaRequest.isRemovableFailure, the server's rule for removeFailedRequest: it failed and delivered nothing.
    /// One that delivered a quality before failing stays as the record of that copy.
    /// </summary>
    public static bool IsRemovableFailure(MediaRequest record) =>
        BaleCoreRequests.IsRemovableFailure(record);

    // TvRequestPresentation.kt: TV deliberately omits ebooks, but retains audiobook aliases.
    public static bool Supports(string? type) => BaleCoreRequests.Supports(type);
    public static bool CanRequest(string? type) => BaleCoreRequests.CanRequest(type);
    public static bool IsEnabled(FeatureStatus? status) => status is
        { RequestsEnabled: true, Allowed: true, State: FeatureStatus_state.Available };

    public static RequestProgress Progress(MediaRequest record) => BaleCoreRequests.Progress(record);

    /// <summary>A title's progress; null when it can be requested and has none.</summary>
    public static RequestProgress? Progress(string? availability, RequestMediaState? request) =>
        BaleCoreRequests.Progress(availability, request);

    public static RequestProgress Progress(string? state, string? status, string? outcome, string? reason = null) =>
        BaleCoreRequests.Progress(state, status, outcome, reason);

    public static RequestTitle Title(MediaRequest record) => Title(record, Progress(record));

    internal static RequestTitle Title(MediaRequest record, RequestProgress? progress) => new($"request:{record.Id}",
        record.MediaType ?? string.Empty, record.TmdbId ?? 0, record.Title ?? string.Empty, record.Year, record.Overview,
        Image(record.PosterPath), Image(record.BackdropPath, backdrop: true), progress, record.LibraryContentId, record);

    public static RequestTitle Title(RequestMediaResult result) => Title(result, Progress(result.Availability, result.Request));

    internal static RequestTitle Title(RequestMediaResult result, RequestProgress? progress) => new(
        $"tmdb:{result.MediaType}:{result.TmdbId}", result.MediaType ?? string.Empty, result.TmdbId ?? 0,
        result.Title ?? string.Empty, result.Year, result.Overview, Image(result.PosterPath),
        Image(result.BackdropPath, backdrop: true), progress, result.LibraryContentId, VoteAverage: result.VoteAverage);

    /// <summary>TvRequestsPage.kt / MyRequestsBucket: in motion, needs attention, landed; cancelled disappears.</summary>
    public static IReadOnlyList<RequestRow> Rows(IEnumerable<MediaRequest> mine, DiscoverSectionCollection discover) =>
        BaleCoreRequests.Rows(mine.ToArray(), discover);

    public static Uri? Image(string? path, bool backdrop = false)
    {
        if (string.IsNullOrWhiteSpace(path)) return null;
        var value = path.StartsWith('/') ? $"https://image.tmdb.org/t/p/{(backdrop ? "w780" : "w500")}{path}" : path;
        return Uri.TryCreate(value, UriKind.Absolute, out var uri) && uri.Scheme is "https" or "http" ? uri : null;
    }

    public static string MediaTypeLabel(string type) => BaleCoreRequests.MediaTypeLabel(type);
    public static string? Day(DateTimeOffset? timestamp, TimeZoneInfo? timezone = null, CultureInfo? culture = null) =>
        timestamp is { } instant ? TimeZoneInfo.ConvertTime(instant, timezone ?? TimeZoneInfo.Local)
            .ToString("MMM d", culture ?? CultureInfo.CurrentCulture) : null;

    public static string? QualitySummary(IEnumerable<RequestTarget>? targets) => BaleCoreRequests.QualitySummary(targets);

    public static string? ReasonCopy(string? token) => BaleCoreRequests.ReasonCopy(token);
}
