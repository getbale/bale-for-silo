using Bale.Core.Api.Models;

namespace Bale.Core.Browse;

/// <summary>
/// What a page says when a request failed, as Android's UiText.kt errorText: the server's own words, the fixed network
/// text, else the page's own. Never an exception's message, which tells a viewer nothing and may name an address.
/// </summary>
public static class FailureText
{
    public static string For(Exception error, string fallback) => error switch
    {
        Problem { Detail: { } detail } when !string.IsNullOrWhiteSpace(detail) => detail,
        Problem { Title: { } title } when !string.IsNullOrWhiteSpace(title) => title,
        HttpRequestException or OperationCanceledException or TimeoutException => "Network error. Check your connection.",
        _ => fallback,
    };
}
