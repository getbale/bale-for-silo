using System.Globalization;
using System.Text;
using Bale.Core.Playback;

/// <summary>Reads a plan's HLS playlists for play-plan's --inspect-hls.</summary>
internal static class PlayPlanHls
{
    /// <summary>
    /// The media playlist of a plan, or of its first variant, in one line. Shape and finite numbers only: playlists
    /// contain signed segment and key addresses.
    /// </summary>
    internal static async Task<string> DescribeAsync(PlaybackMedia media, Uri server, CancellationToken ct)
    {
        if (!media.IsHls) throw new InvalidOperationException("HLS inspection requires an HLS plan.");
        var uri = media.Uri;
        for (var depth = 0; depth < 2; depth++)
        {
            var lines = (await FetchAsync(media, uri, ct)).Split('\n').Select(line => line.Trim()).ToArray();
            if (lines.Any(line => line.StartsWith("#EXT-X-STREAM-INF:", StringComparison.Ordinal)))
            {
                uri = new Uri(uri, lines.First(line => line.Length > 0 && !line.StartsWith('#')));
                if (!PlaybackMediaUrl.IsAllowedChild(uri, server))
                    throw new InvalidDataException("The HLS playlist names an address outside the server's media routes.");
                continue;
            }
            var type = lines.Contains("#EXT-X-PLAYLIST-TYPE:EVENT") ? "EVENT" : lines.Contains("#EXT-X-PLAYLIST-TYPE:VOD") ? "VOD" : "unspecified";
            var durations = lines.Where(line => line.StartsWith("#EXTINF:", StringComparison.Ordinal))
                .Select(line => double.TryParse(line[8..].Split(',')[0], CultureInfo.InvariantCulture, out var seconds)
                    && double.IsFinite(seconds) && seconds > 0 ? seconds : 0).ToArray();
            return string.Create(CultureInfo.InvariantCulture,
                $"hls type={type} endlist={lines.Contains("#EXT-X-ENDLIST")} start_tag={lines.Any(line => line.StartsWith("#EXT-X-START:", StringComparison.Ordinal))}"
                + $" init_map={lines.Any(line => line.StartsWith("#EXT-X-MAP:", StringComparison.Ordinal))} segments={durations.Length} produced_seconds={durations.Sum():0.###}");
        }
        throw new InvalidDataException("HLS media playlist unavailable.");
    }

    private static async Task<string> FetchAsync(PlaybackMedia media, Uri uri, CancellationToken ct)
    {
        using var response = await CliHttp.SendAsync(HttpMethod.Get, uri, await media.NativeHeadersAsync(ct), null, ct);
        if (!response.IsSuccessStatusCode) throw new HttpRequestException("The media request failed.", null, response.StatusCode);
        return Encoding.UTF8.GetString(await response.Content.ReadAsByteArrayAsync(ct));
    }
}
