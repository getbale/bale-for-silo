#if DEBUG_SERVER
using Bale.Core.Api.Models;
using Bale.Core.Requests;

namespace Bale.Xbox.Services;

/// <summary>
/// POST /show/requests-sample: RequestsPage with built-in rows, for servers without Requests. While it is open the
/// page reads no feed, opens no card and sends no cancel or remove: those end in a toast.
/// </summary>
internal static class DebugRequestsSample
{
    /// <summary>Set by the route, cleared when the sample page closes.</summary>
    internal static bool Active { get; set; }

    internal const string NothingSent = "Sample page: nothing was sent";

    internal static IReadOnlyList<RequestRow> Rows()
    {
        RequestTitle Own(string key, string title, long year, string type, string? state, string? status, string? outcome,
            string? reason = null)
        {
            var record = new MediaRequest
            {
                Id = "sample-" + key, Title = title, Year = year, MediaType = type, State = state, Status = status,
                Outcome = outcome, LastError = reason, TmdbId = 0,
            };
            return new RequestTitle(key, type, 0, title, year, "A sample request drawn from built-in data.", null, null,
                RequestPresentation.Progress(record), null, record);
        }
        RequestTitle Other(string key, string title, long year, string type, string? state) =>
            new(key, type, 0, title, year, "A sample title from built-in data.", null, null,
                state is null ? null : RequestPresentation.Progress(state, null, null), null);

        return new[]
        {
            new RequestRow("sample-mine", "My Requests", new[]
            {
                Own("p1", "Sample Pending Movie", 2024, "movie", "pending", "pending", "active"),
                Own("d1", "Sample Downloading Series", 2023, "series", "processing", "downloading", "active"),
                Own("f1", "Sample Failed Movie", 2022, "movie", "failed", "failed", "failed", "not_found"),
                Own("a1", "Sample Library Movie", 2021, "movie", "available", "completed", "active"),
                Own("x1", "Sample Declined Series", 2020, "series", "declined", null, "declined", "blocked"),
            }, "Sample"),
            new RequestRow("sample-trending", "Trending", new[]
            {
                Other("t1", "Sample Trending One", 2025, "movie", null),
                Other("t2", "Sample Trending Two", 2025, "series", "pending"),
                Other("t3", "Sample Trending Three", 2024, "movie", "processing"),
                Other("t4", "Sample Trending Four", 2024, "movie", "available"),
            }),
        };
    }
}
#endif
