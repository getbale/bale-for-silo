using System.Text.Json;
using Bale.Core.Native;
using Bale.Core.Settings;

namespace Bale.Core.Browse;

/// <summary>
/// The rows of Home, for the editor of its rows and bale-cli, and of For You for bale-cli, read and built by Rust
/// (native/bale-core/src/landing_calls.rs). The pages themselves read theirs in native/bale-app.
/// Row order and contents are the server's. Failures are the exceptions of <see cref="BaleCoreApi"/>.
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
    public async Task<LandingRows> HomeAsync(ArtworkWidths widths, CancellationToken cancellationToken = default)
    {
        var known = _settings.KnownArtwork();
        var (answer, rows) = await ReadAsync("landing.home", widths, json =>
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
    public async Task<LandingRows> ForYouAsync(ArtworkWidths widths, CancellationToken cancellationToken = default) =>
        (await ReadAsync("landing.for_you", widths, null, cancellationToken).ConfigureAwait(false)).Rows;

    private async Task<(LandingAnswer Answer, LandingRows Rows)> ReadAsync(string call, ArtworkWidths widths,
        Action<Utf8JsonWriter>? arguments, CancellationToken cancellationToken)
    {
        var (answer, page) = await _native.CallForPageAsync(call, BaleCoreApiJson.Default.LandingAnswer, cancellationToken, json =>
        {
            widths.Write(json);
            arguments?.Invoke(json);
        }).ConfigureAwait(false);
        return (answer, new LandingRows(page ?? throw new BaleCoreException($"{call} made no page.")));
    }
}
