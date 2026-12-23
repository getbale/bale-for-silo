#if DEBUG_SERVER
namespace Bale.Xbox.Services;

/// <summary>
/// POST /show/requests-sample: RequestsPage with built-in rows (RequestsFeed.SampleAsync), for servers without Requests.
/// While it is open the page reads no feed, opens no card and sends no cancel or remove: those end in a toast.
/// </summary>
internal static class DebugRequestsSample
{
    /// <summary>Set by the route, cleared when the sample page closes.</summary>
    internal static bool Active { get; set; }

    internal const string NothingSent = "Sample page: nothing was sent";
}
#endif
