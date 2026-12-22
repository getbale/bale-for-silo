using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Microsoft.Kiota.Abstractions;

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
}
