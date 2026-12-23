using Bale.Core.Native;

namespace Bale.Core.Text;

/// <summary>
/// What bale.log may hold (the Xbox app's Services/Log.cs runs every line through here). Credentials never: token-style
/// query and JSON values, the stream grant in an address's path (/st/…), Authorization headers and Bearer tokens are masked
/// in every build. Production builds also drop
/// what identifies a server or a title: absolute URLs keep only their scheme, query strings go, IPv4 addresses and
/// host:port pairs (socket error text) lose the host, and an API problem keeps its status and title but not the
/// server's detail. Debug-server builds keep those for diagnosis. AGENTS.md's rule stands: code logs only fixed
/// diagnostics, IDs and HRESULTs; this is the safety net for exception text and server answers. A line that can't be masked
/// is withheld.
/// </summary>
public static class LogRedaction
{
    public const string Redacted = "[redacted]";

    /// <summary>Every build: credentials masked, nothing else changed.</summary>
    public static string MaskCredentials(string text) => MaskCredentials(text, BaleCoreLogRedaction.Credentials);

    /// <summary>Production builds: URLs and query strings first (whole), then <see cref="MaskCredentials(string)"/> and addresses.</summary>
    public static string ForProduction(string text) => ForProduction(text, BaleCoreLogRedaction.Production);

    // Every pattern (native/bale-core/src/log_redaction.rs) needs one of these, so most lines make no native call.
    internal static string MaskCredentials(string text, BaleCoreLogRedaction.NativeMask mask) =>
        !string.IsNullOrEmpty(text) && MayHoldCredentials(text) ? BaleCoreLogRedaction.Mask(text, mask) : text;

    internal static string ForProduction(string text, BaleCoreLogRedaction.NativeMask mask) =>
        !string.IsNullOrEmpty(text) && (text.AsSpan().ContainsAny('?', '.', ':') || MayHoldCredentials(text))
            ? BaleCoreLogRedaction.Mask(text, mask) : text;

    private static bool MayHoldCredentials(string text) => text.AsSpan().ContainsAny('=', '"') || text.Contains("/st/", StringComparison.Ordinal)
        || text.Contains("uthorization", StringComparison.OrdinalIgnoreCase) || text.Contains("earer", StringComparison.OrdinalIgnoreCase);

    /// <summary>
    /// The HTTP status of an API failure, which an exception's message lacks: a Silo problem's status and title, and its
    /// detail (server text) only when <paramref name="includeDetail"/>; a bare Kiota API failure's status; else empty.
    /// </summary>
    public static string Describe(Exception error, bool includeDetail) => error switch
    {
        Api.Models.Problem problem => includeDetail
            ? $"HTTP {problem.ResponseStatusCode} {problem.Title}: {problem.Detail} "
            : $"HTTP {problem.ResponseStatusCode} {problem.Title} ",
        Microsoft.Kiota.Abstractions.ApiException api => $"HTTP {api.ResponseStatusCode} ",
        _ => string.Empty,
    };
}
