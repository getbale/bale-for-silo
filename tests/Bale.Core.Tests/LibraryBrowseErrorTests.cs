using Bale.Core.Api.Models;
using Bale.Core.Browse;

namespace Bale.Core.Tests;

public class LibraryBrowseErrorTests
{
    [Theory]
    [InlineData("The selected genre is unavailable.", "Invalid query", "The selected genre is unavailable.")]
    [InlineData(null, "Invalid query", "Invalid query")]
    [InlineData(" ", "Invalid query", "Invalid query")]
    [InlineData(null, null, "Failed to load library")]
    [InlineData("", "", "Failed to load library")]
    [InlineData(" \t", " \n", "Failed to load library")]
    public void ServerErrorsUseProblemDetailThenTitleOrLibraryFallback(string? detail, string? title, string expected) =>
        Assert.Equal(expected, LibraryBrowseFeed.ErrorMessage(new Problem { Detail = detail, Title = title, ResponseStatusCode = 400 }));

    [Fact]
    public void UnparsedApiErrorsUseLibraryFallbackRatherThanKiotaDiagnostics() =>
        Assert.Equal("Failed to load library", LibraryBrowseFeed.ErrorMessage(new ApiException("No error factory is registered.") { ResponseStatusCode = 502 }));

    [Fact]
    public void NetworkAndUnexpectedExceptionsNeverExposeTheirRawMessages()
    {
        foreach (var error in new Exception[] { new HttpRequestException("private request details"), new TimeoutException("private timeout details") })
            Assert.Equal("Network error. Check your connection.", LibraryBrowseFeed.ErrorMessage(error));
        Assert.Equal("Failed to load library", LibraryBrowseFeed.ErrorMessage(new InvalidDataException("private response details")));
    }

    /// <summary>TvLibraryDetailViewModel.kt loadCollections: the server's words, else its own, never an exception's.</summary>
    [Fact]
    public void ACollectionsTabThatFailedSaysTheServersWordsOrItsOwn()
    {
        foreach (var (error, expected) in new (Exception, string)[]
        {
            (new Problem { Title = "Forbidden", Detail = "This library is not yours.", ResponseStatusCode = 403 }, "This library is not yours."),
            (new Problem { Type = "about:blank", ResponseStatusCode = 500 }, "Failed to load collections"),
            (new ApiException("The server answered 502.") { ResponseStatusCode = 502 }, "Failed to load collections"),
            (new HttpRequestException("private request details"), "Network error. Check your connection."),
            (new InvalidDataException("private response details"), "Failed to load collections"),
        })
            Assert.Equal(expected, RustGridPages.FailureMessage(new LibraryCollectionsSource("7", "Movies", null, null!), error));
    }
}
