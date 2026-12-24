// The C# originals of a refusal's two classes, before Bale had its own (src/Bale.Core/ServerErrors.cs): Kiota's ApiException and
// the generated Problem, as the app made them, and what the log and the pages said about them. For differential tests only.
using Bale.Core.Native;
using Bale.Core.Profiles;

namespace Bale.Core.Tests.Reference;

// Bale's own classes would be found first from outside the namespace.
using ApiException = Microsoft.Kiota.Abstractions.ApiException;
using Problem = Bale.Core.Api.Models.Problem;
using ProblemError = Bale.Core.Api.Models.ProblemError;

internal static class ServerErrorsReference
{
    /// <summary>BaleCoreApi.Exception, for a refusal.</summary>
    public static ApiException Of(BaleCoreApiFailure failure) => (failure.Title ?? failure.Detail ?? failure.Type) is null
        ? new ApiException($"The server answered {failure.Status}.") { ResponseStatusCode = failure.Status ?? 0 }
        : new Problem
        {
            Status = failure.Status, ResponseStatusCode = failure.Status ?? 0,
            Type = failure.Type, Title = failure.Title, Detail = failure.Detail,
            Errors = failure.Errors?.Select(error => new ProblemError { Location = error.Location, Code = error.Code }).ToList(),
        };

    /// <summary>SiloClient.ThrowIfSessionExpiredAsync.</summary>
    public static ApiException SessionExpired() => new("The session expired. Sign in again.") { ResponseStatusCode = 401 };

    public static ApiException EmptyProblem() => new Problem();

    /// <summary>LogRedaction.Describe.</summary>
    public static string Describe(Exception error, bool includeDetail) => error switch
    {
        Problem problem => includeDetail
            ? $"HTTP {problem.ResponseStatusCode} {problem.Title}: {problem.Detail} "
            : $"HTTP {problem.ResponseStatusCode} {problem.Title} ",
        ApiException api => $"HTTP {api.ResponseStatusCode} ",
        _ => string.Empty,
    };

    /// <summary>FailureText.For.</summary>
    public static string PageText(Exception error, string fallback) => error switch
    {
        Problem { Detail: { } detail } when !string.IsNullOrWhiteSpace(detail) => detail,
        Problem { Title: { } title } when !string.IsNullOrWhiteSpace(title) => title,
        HttpRequestException or OperationCanceledException or TimeoutException => "Network error. Check your connection.",
        _ => fallback,
    };

    /// <summary>ProfileRepository.ErrorMessage.</summary>
    public static string ProfileText(Exception error, string fallback) => error switch
    {
        HttpRequestException => "Network error. Please try again.",
        _ when IsPasswordChangeRequired(error) => ProfileRepository.PasswordChangeRequiredMessage,
        Problem { Detail: { Length: > 0 } detail } => detail,
        Problem { Title: { Length: > 0 } title } => title,
        _ => fallback,
    };

    private static bool IsPasswordChangeRequired(Exception error) => error switch
    {
        Problem { Type: { } type } => type.EndsWith("/password_change_required", StringComparison.Ordinal),
        ApiException { ResponseStatusCode: 403 } api => api.Message.Contains("password_change_required", StringComparison.Ordinal),
        _ => false,
    };

    /// <summary>The values PlaybackProblemLog.Describe reads; empty for a refusal without a problem document, which it isn't asked about.</summary>
    public static string Values(Exception error) => error is not Problem problem ? string.Empty
        : string.Join('|', [problem.ResponseStatusCode.ToString(), problem.Status?.ToString(), problem.Type, problem.Title, problem.Detail,
            .. problem.Errors?.Select(field => $"{field.Location}:{field.Code}") ?? ["no list"]]);
}
