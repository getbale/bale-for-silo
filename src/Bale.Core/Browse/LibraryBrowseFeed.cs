using Bale.Core.Api;

namespace Bale.Core.Browse;

/// <summary>What a library's pages need besides its titles, values and collections (<see cref="GridFeed"/>).</summary>
public sealed class LibraryBrowseFeed(SiloApiClient api)
{
    /// <summary>The server's shown rating sources, which gate the Rotten Tomatoes sorts.</summary>
    public RatingSourcesFeed RatingSources { get; } = new(api);

    public static string ErrorMessage(Exception error) => FailureText.For(error, "Failed to load library");
}

public sealed record LibraryCollection(string Id, string Title, Uri? Poster, bool UserCollection);
