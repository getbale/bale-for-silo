using System.Globalization;

namespace Bale.Core.Requests;

/// <summary>
/// The words C# has for a title's request page: what became of a press, and a day as the console's language writes it. How a request stands is worded in Rust (native/bale-core
/// request_presentation.rs).
/// </summary>
public static class RequestPresentation
{
    public const string UnconfirmedSubmit = "We couldn't confirm the request. Check My Requests before trying again.";
    public const string UnconfirmedCancel = "We couldn't confirm the cancellation. Refresh your requests to check it.";

    public static string? Day(DateTimeOffset? timestamp, TimeZoneInfo? timezone = null, CultureInfo? culture = null) =>
        timestamp is { } instant ? TimeZoneInfo.ConvertTime(instant, timezone ?? TimeZoneInfo.Local)
            .ToString("MMM d", culture ?? CultureInfo.CurrentCulture) : null;
}
