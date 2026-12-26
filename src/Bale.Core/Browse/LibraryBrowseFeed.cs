using Bale.Core.Native;

namespace Bale.Core.Browse;

/// <summary>What a library's pages need besides what it reads itself in Rust.</summary>
public sealed class LibraryBrowseFeed
{
    internal LibraryBrowseFeed(BaleCoreApi native) => RatingSources = new(native);

    /// <summary>The server's shown rating sources, which gate the Rotten Tomatoes sorts.</summary>
    public RatingSourcesFeed RatingSources { get; }
}
