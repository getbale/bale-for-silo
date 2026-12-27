using System.Globalization;
using System.Text;
using System.Text.Json;
using Bale.Core.Connection;
using Bale.Core.Playback;
using Bale.Core.Settings;

namespace Bale.Core.Tests.Reference;

/// <summary>C# originals for slice 13 (docs/rust-port.md) kept for differential testing.</summary>
internal static class ReferenceServerAddress
{
    public static bool TryParse(string? input, out Uri address)
    {
        address = null!;
        var text = input?.Trim();
        if (string.IsNullOrEmpty(text))
        {
            return false;
        }

        if (!text!.Contains("://"))
        {
            text = "https://" + text;
        }

        if (!Uri.TryCreate(text, UriKind.Absolute, out var parsed)
            || (parsed.Scheme != Uri.UriSchemeHttps && parsed.Scheme != Uri.UriSchemeHttp)
            || string.IsNullOrEmpty(parsed.Host))
        {
            return false;
        }

        var path = parsed.AbsolutePath.TrimEnd('/');
        address = new Uri(parsed.GetLeftPart(UriPartial.Authority) + path);
        return true;
    }

    public static string ToBaseUrl(Uri address) => address.ToString().TrimEnd('/');

    public static string IdFor(Uri server) => Convert.ToBase64String(Encoding.UTF8.GetBytes(ToBaseUrl(server)))
        .TrimEnd('=').Replace('+', '-').Replace('/', '_');

    public static string DisplayName(SavedServer s) => !string.IsNullOrWhiteSpace(s.UserOverrideName) ? s.UserOverrideName
        : !string.IsNullOrWhiteSpace(s.FetchedName) ? s.FetchedName : new Uri(s.Url).Authority;
}

internal static class ReferenceConnectionSettings
{
    public static ConnectionSpeedNotice? NoticeForTest(bool mediaActive, ConnectionSpeedTestOutcome? outcome,
        ConnectionSpeedReport? report, DateTimeOffset now)
    {
        if (mediaActive) return new(ConnectionSpeedNoticeKind.StopPlayback);
        if (outcome is null) return new(ConnectionSpeedNoticeKind.Failed);
        if (outcome.RetryAfter is { } wait) return new(ConnectionSpeedNoticeKind.TryAgain, now + wait);
        if (outcome.Result is null) return new(ConnectionSpeedNoticeKind.Failed);
        return report == ConnectionSpeedReport.Accepted ? null : new(ConnectionSpeedNoticeKind.NotSaved);
    }
}
