using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Core.Profiles;
using Bale.Core.Tests.Reference;
using Bale.Core.Text;
using KiotaApiException = Microsoft.Kiota.Abstractions.ApiException;

namespace Bale.Core.Tests;

/// <summary>
/// Bale's own error classes (src/Bale.Core/ServerErrors.cs) against the two of the generated client they replaced: however one
/// is made, the log and the pages say the same of it.
/// </summary>
public class ServerErrorsTests
{
    private const string Origin = "https://siloserver.org/docs/api/v2/problems/";
    private const string Fallback = "Failed to load";
    /// <summary>What .NET says for an exception without a message, which a generated problem never had.</summary>
    private const string Wordless = "Exception of type 'Bale.Core.Api.Models.Problem' was thrown.";

    /// <summary>One way an error is made, then and now, with its message, its words in a release's and a debug build's log, and a page's.</summary>
    private sealed record Way(Func<KiotaApiException> Before, Func<Task<ApiException>> Now, string Message, string Log, string DebugLog, string Page)
    {
        /// <summary>The server refused a request; Rust says what its answer held.</summary>
        public Way(BaleCoreApiFailure refusal, string message, string log, string debugLog, string page)
            : this(() => ServerErrorsReference.Of(refusal), () => Task.FromResult((ApiException)BaleCoreApi.Exception(refusal, default)),
                message, log, debugLog, page) { }
    }

    private static readonly Dictionary<string, Way> Ways = new()
    {
        ["an answer without a problem document"] = new(new("refused", Status: 502), "The server answered 502.", "HTTP 502 ", "HTTP 502 ", Fallback),
        ["a 403 without a problem document"] = new(new("refused", Status: 403), "The server answered 403.", "HTTP 403 ", "HTTP 403 ", Fallback),
        ["a problem document with every value"] = new(
            new("refused", Status: 422, Type: Origin + "validation_failed", Title: "Validation failed", Detail: "Look again",
                Errors: [new("body.position", "out_of_range"), new(null, null)]),
            Wordless, "HTTP 422 Validation failed ", "HTTP 422 Validation failed: Look again ", "Look again"),
        ["a problem document with none"] = new(new("refused", Status: 400, Errors: []), "The server answered 400.", "HTTP 400 ", "HTTP 400 ", Fallback),
        ["only a type"] = new(new("refused", Status: 404, Type: Origin + "not_found"), Wordless, "HTTP 404  ", "HTTP 404 :  ", Fallback),
        ["only a title"] = new(new("refused", Status: 404, Title: "Not found"), Wordless, "HTTP 404 Not found ", "HTTP 404 Not found:  ", "Not found"),
        ["only a detail"] = new(new("refused", Status: 500, Detail: "Down"), Wordless, "HTTP 500  ", "HTTP 500 : Down ", "Down"),
        ["blank words"] = new(new("refused", Status: 500, Type: "", Title: "", Detail: " "), Wordless, "HTTP 500  ", "HTTP 500 :   ", Fallback),
        ["a password to change"] = new(new("refused", Status: 403, Type: Origin + "password_change_required", Title: "Password change required"),
            Wordless, "HTTP 403 Password change required ", "HTTP 403 Password change required:  ", "Password change required"),
        ["a status of 0"] = new(new("refused", Status: 0), "The server answered 0.", "HTTP 0 ", "HTTP 0 ", Fallback),
        ["a status of 0 with a title"] = new(new("refused", Status: 0, Title: "Lost"), Wordless, "HTTP 0 Lost ", "HTTP 0 Lost:  ", "Lost"),
        ["no status"] = new(new("refused"), "The server answered .", "HTTP 0 ", "HTTP 0 ", Fallback),
        ["a problem nobody filled in"] = new(ServerErrorsReference.EmptyProblem, () => Task.FromResult<ApiException>(new Problem()),
            Wordless, "HTTP 0  ", "HTTP 0 :  ", Fallback),
        ["the expired session"] = new(ServerErrorsReference.SessionExpired, ExpiredSessionAsync,
            "The session expired. Sign in again.", "HTTP 401 ", "HTTP 401 ", Fallback),
    };

    public static TheoryData<string> WayNames => new(Ways.Keys);

    /// <summary>What a request of a login that ended comes to.</summary>
    private static async Task<ApiException> ExpiredSessionAsync()
    {
        using var server = LoopbackApiServer.Of(_ => Task.FromResult<LoopbackApiAnswer?>(new(401)));
        using var client = new SiloClient(server.Uri, SessionComparison.Identity);
        client.RestoreSession("refresh", "access", DateTimeOffset.UtcNow.AddHours(1));
        await Assert.ThrowsAnyAsync<ApiException>(() => client.GetProfilesAsync());
        return await Assert.ThrowsAnyAsync<ApiException>(() => client.GetProfilesAsync());
    }

    [Theory]
    [MemberData(nameof(WayNames))]
    public async Task TheLogAndThePagesSayTheSame(string name)
    {
        var way = Ways[name];
        var before = way.Before();
        // Also as the generated client's callers get it, on which every comparison with it depends.
        foreach (var error in new[] { await way.Now(), (ApiException)ServerErrorAdapter.Of(before) })
        {
            Assert.Equal((way.Message, way.Log, way.DebugLog, way.Page), (error.Message, LogRedaction.Describe(error, includeDetail: false),
                LogRedaction.Describe(error, includeDetail: true), FailureText.For(error, Fallback)));
            Assert.Equal((before.Message, before.GetType().Name, before.HResult, before.ResponseStatusCode),
                (error.Message, error.GetType().Name, error.HResult, error.ResponseStatusCode));
            Assert.Equal((ServerErrorsReference.Describe(before, false), ServerErrorsReference.Describe(before, true)),
                (LogRedaction.Describe(error, includeDetail: false), LogRedaction.Describe(error, includeDetail: true)));
            Assert.Equal(ServerErrorsReference.PageText(before, Fallback), FailureText.For(error, Fallback));
            Assert.Equal(ServerErrorsReference.ProfileText(before, Fallback), ProfileRepository.ErrorMessage(error, Fallback));
            Assert.Equal(ServerErrorsReference.Values(before), Values(error));
            // The one page that shows a message.
            Assert.Equal(before.Message, RustGridPages.FailureMessage(new LibraryCollectionsSource("7", "Movies", null, null!), error));
        }
    }

    /// <summary>What the player's log reads (PlaybackProblemLog).</summary>
    private static string Values(ApiException error) => error is not Problem problem ? string.Empty
        : string.Join('|', [problem.ResponseStatusCode.ToString(), problem.Status?.ToString(), problem.Type, problem.Title, problem.Detail,
            .. problem.Errors?.Select(field => $"{field.Location}:{field.Code}") ?? ["no list"]]);

    [Fact]
    public void ABusyServersLastAnswerIsTranslatedInsideItsException()
    {
        var busy = Assert.IsType<AggregateException>(ServerErrorAdapter.Of(new AggregateException(new TimeoutException(),
            ServerErrorsReference.Of(new("refused", Status: 503, Title: "Busy")))));
        Assert.IsType<TimeoutException>(busy.InnerExceptions[0]);
        Assert.Equal((503, "Busy"), (Assert.IsType<Problem>(busy.InnerExceptions[1]).ResponseStatusCode, ((Problem)busy.InnerExceptions[1]).Title));
        var lost = new HttpRequestException("lost");
        Assert.Same(lost, ServerErrorAdapter.Of(lost));
    }
}
