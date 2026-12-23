using System.Text.Json;
using Bale.Core.Native;
using Bale.Core.Settings;

namespace Bale.Core.Browse;

/// <summary>
/// The rows of Home and For You, read and built by Rust (native/bale-core/src/landing_calls.rs). Row order and contents
/// are the server's. Failures are the generated client's exceptions.
/// </summary>
public sealed class LandingFeed
{
    private readonly BaleCoreApi _native;
    private readonly PlaybackSettingsFeed _settings;

    internal LandingFeed(BaleCoreApi native, PlaybackSettingsFeed settings)
    {
        _native = native;
        _settings = settings;
    }

    /// <summary>Home's rows.</summary>
    /// <param name="shown">The rows on screen: when nothing changed, they are the result.</param>
    public async Task<LandingRows> HomeAsync(ArtworkWidths widths, LandingRows? shown = null, CancellationToken cancellationToken = default)
    {
        var known = _settings.KnownArtwork();
        var (answer, rows) = await ReadAsync("landing.home", widths, shown, json =>
        {
            json.WriteStartObject("known");
            if (known.TitleArt is { } titleArt) json.WriteBoolean("title_art", titleArt);
            else json.WriteNull("title_art");
            json.WriteString("episode_images", PageSectionsOptions.EpisodeImagesName(known.EpisodeImages));
            json.WriteEndObject();
        }, cancellationToken).ConfigureAwait(false);
        _settings.KeepArtwork(known.Generation, new ArtworkSettings(answer.TitleArt, answer.EpisodeImages ?? "unknown"));
        return rows;
    }

    /// <summary>For You: the server's recommendation rows (TvRecommendationsScreen). No rows is a success.</summary>
    /// <param name="shown">The rows on screen: when nothing changed, they are the result.</param>
    public async Task<LandingRows> ForYouAsync(ArtworkWidths widths, LandingRows? shown = null, CancellationToken cancellationToken = default) =>
        (await ReadAsync("landing.for_you", widths, shown, null, cancellationToken).ConfigureAwait(false)).Rows;

    private async Task<(LandingAnswer Answer, LandingRows Rows)> ReadAsync(string call, ArtworkWidths widths, LandingRows? shown,
        Action<Utf8JsonWriter>? arguments, CancellationToken cancellationToken)
    {
        var (answer, page) = await _native.CallForPageAsync(call, BaleCoreApiJson.Default.LandingAnswer, cancellationToken, json =>
        {
            json.WriteStartObject("widths");
            json.WriteNumber("poster", widths.Poster);
            json.WriteNumber("backdrop", widths.Backdrop);
            json.WriteNumber("logo", widths.Logo);
            json.WriteNumber("still", widths.Still);
            json.WriteEndObject();
            json.WriteString("shown", shown?.Digest);
            arguments?.Invoke(json);
        }).ConfigureAwait(false);
        if (answer.Unchanged && shown is not null) return (answer, shown);
        return (answer, new LandingRows(page ?? throw new BaleCoreException($"{call} made no page."), answer.Incomplete, answer.Digest));
    }
}
