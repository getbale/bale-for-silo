namespace Bale.Core.Requests;

/// <summary>
/// Who looks at Requests. What the server lets the viewer request, the pages, and what they read and send are Rust's
/// (<see cref="SiloClient.CreateShell"/>, <see cref="SiloClient.CreateRequestsPage"/>,
/// <see cref="SiloClient.CreateRequestTitlePage"/>; native/bale-core/src/request_calls.rs).
/// </summary>
internal sealed class RequestsFeed
{
    /// <summary>Counts the viewers. A page makes its calls in its viewer's name, and Rust forgets what it knows of a viewer when the next one's first call comes.</summary>
    private long _viewer;

    public long Viewer => Interlocked.Read(ref _viewer);

    /// <summary>Another account or profile is about to act: call it before the first request that is theirs.</summary>
    public void Reset() => Interlocked.Increment(ref _viewer);
}
