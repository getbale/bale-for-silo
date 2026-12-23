using System.Globalization;

namespace Bale.Core.Requests;

/// <summary>
/// The words C# has for the two pages of Requests: what became of a press, the dialog that asks before a failed request is
/// removed, and a day as the console's language writes it. How a request stands is worded in Rust (native/bale-core
/// request_presentation.rs).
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

    public static string? Day(DateTimeOffset? timestamp, TimeZoneInfo? timezone = null, CultureInfo? culture = null) =>
        timestamp is { } instant ? TimeZoneInfo.ConvertTime(instant, timezone ?? TimeZoneInfo.Local)
            .ToString("MMM d", culture ?? CultureInfo.CurrentCulture) : null;
}
