using System.Text.RegularExpressions;

namespace Bale.Core.Tests.Reference;

/// <summary>C# original of slice 27 (docs/rust-port.md, Text/LogRedaction.cs) kept for differential testing.</summary>
internal static partial class ReferenceLogRedaction
{
    public const string Redacted = "[redacted]";

    /// <summary>Every build: credentials masked, nothing else changed.</summary>
    public static string MaskCredentials(string text)
    {
        if (string.IsNullOrEmpty(text)) return text;
        if (text.Contains('=', StringComparison.Ordinal))
            text = CredentialParameter().Replace(text, match => $"{match.Groups[1].Value}={Redacted}");
        if (text.Contains("/st/", StringComparison.Ordinal))
            text = CredentialSegment().Replace(text, Redacted);
        if (text.Contains('"', StringComparison.Ordinal))
            text = CredentialJson().Replace(text, match => $"\"{match.Groups[1].Value}\":\"{Redacted}\"");
        if (text.Contains("uthorization", StringComparison.OrdinalIgnoreCase))
            text = AuthorizationHeader().Replace(text, match => $"{match.Groups[1].Value}{Redacted}");
        if (text.Contains("earer", StringComparison.OrdinalIgnoreCase))
            text = BearerToken().Replace(text, match => $"{match.Groups[1].Value} {Redacted}");
        return text;
    }

    /// <summary>Production builds: URLs and query strings first (whole), then <see cref="MaskCredentials"/> and addresses.</summary>
    public static string ForProduction(string text)
    {
        if (string.IsNullOrEmpty(text)) return text;
        if (text.Contains("://", StringComparison.Ordinal))
            text = AbsoluteUrl().Replace(text, match => $"{match.Groups[1].Value}://{Redacted}");
        if (text.Contains('?', StringComparison.Ordinal))
            text = PathQuery().Replace(text, $"?{Redacted}");
        text = MaskCredentials(text);
        if (text.Contains('.', StringComparison.Ordinal)) text = Ipv4Address().Replace(text, Redacted);
        if (text.Contains(':', StringComparison.Ordinal))
            text = HostAndPort().Replace(text, match => $"{Redacted}:{match.Groups[1].Value}");
        return text;
    }

    // token=, access_token=, refresh_token=, id_token=, st= (Silo's stream grant), sig=, signature=, api_key=, apikey=,
    // password=, secret=: the value up to the next separator. Not key= alone: the input logs write key=GamepadB.
    [GeneratedRegex(@"(?<![A-Za-z0-9_])((?:[A-Za-z0-9_]*token|st|sig|signature|api_key|apikey|password|secret))=[^&\s""'<>;,)\]]+",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    internal static partial Regex CredentialParameter();

    // Added 2026-12-23: the server carries a transcode's stream grant in its path.
    [GeneratedRegex(@"(?<=/st/)[^/?\s""'<>;,)\]]+", RegexOptions.CultureInvariant)]
    internal static partial Regex CredentialSegment();

    [GeneratedRegex(@"""([A-Za-z0-9_]*token|password|secret)""\s*:\s*""[^""]*""", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    internal static partial Regex CredentialJson();

    [GeneratedRegex(@"((?:proxy-)?authorization\s*[:=]\s*)(?:[A-Za-z]+\s+)?[^\s,;""']+", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    internal static partial Regex AuthorizationHeader();

    [GeneratedRegex(@"\b(bearer)\s+(?!\[redacted\])[A-Za-z0-9\-._~+/]+=*", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    internal static partial Regex BearerToken();

    [GeneratedRegex(@"\b([A-Za-z][A-Za-z0-9+.\-]*)://[^\s""'<>)\]]+", RegexOptions.CultureInvariant)]
    internal static partial Regex AbsoluteUrl();

    [GeneratedRegex(@"(?<=/[^\s?""'<>]*)\?[^\s""'<>)\]]+", RegexOptions.CultureInvariant)]
    internal static partial Regex PathQuery();

    // Octets 0-255 only, so four-part versions such as 0.1.812.0 stay.
    [GeneratedRegex(@"(?<![\d.])(?:(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)\.){3}(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(?![\d.])", RegexOptions.CultureInvariant)]
    internal static partial Regex Ipv4Address();

    [GeneratedRegex(@"(?<![A-Za-z0-9.\-])(?=[A-Za-z0-9.\-]*[A-Za-z])[A-Za-z0-9\-]+(?:\.[A-Za-z0-9\-]+)+:(\d{1,5})\b", RegexOptions.CultureInvariant)]
    internal static partial Regex HostAndPort();
}
