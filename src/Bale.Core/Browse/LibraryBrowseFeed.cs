using Bale.Core.Native;

namespace Bale.Core.Browse;

/// <summary>What a library's pages need besides its titles, values and collections (<see cref="GridFeed"/>).</summary>
public sealed class LibraryBrowseFeed
{
    internal LibraryBrowseFeed(BaleCoreApi native) => RatingSources = new(native);

    /// <summary>The server's shown rating sources, which gate the Rotten Tomatoes sorts.</summary>
    public RatingSourcesFeed RatingSources { get; }

    public static string ErrorMessage(Exception error) => FailureText.For(error, "Failed to load library");
}

public sealed record LibraryCollection(string Id, string Title, Uri? Poster, bool UserCollection);
