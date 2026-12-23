using System.Text.Json;
using Bale.Core.Native;
using Bale.Core.Settings;

namespace Bale.Core.Browse;

/// <summary>
/// The rows of Home, a library's Recommended and For You, read and built by Rust (native/bale-core/src/landing_calls.rs).
/// Row order and contents are the server's. Failures are the generated client's exceptions. Whoever asked holds the
/// result and disposes it, also when it is <c>shown</c> again.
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

    /// <summary>
    /// A library's Recommended: its rows without the featured ones, refilled from the catalog where a scope leaves one
    /// short. A row that could not be refilled keeps what it has and sets <see cref="LandingRows.Incomplete"/>.
    /// </summary>
    /// <param name="mediaScope">"movie" or "series" for a page of a mixed library that shows only those; null for all.</param>
    /// <param name="shown">The rows on screen: when nothing changed, they are the result.</param>
    public async Task<LandingRows> LibraryAsync(string libraryId, string? mediaScope, ArtworkWidths widths, LandingRows? shown = null,
        CancellationToken cancellationToken = default) =>
        (await ReadAsync("landing.library", widths, shown, json =>
        {
            json.WriteString("library_id", libraryId);
            json.WriteString("media_scope", mediaScope);
        }, cancellationToken).ConfigureAwait(false)).Rows;

    /// <summary>For You: the server's recommendation rows (TvRecommendationsScreen). No rows is a success.</summary>
    /// <param name="shown">The rows on screen: when nothing changed, they are the result.</param>
    public async Task<LandingRows> ForYouAsync(ArtworkWidths widths, LandingRows? shown = null, CancellationToken cancellationToken = default) =>
        (await ReadAsync("landing.for_you", widths, shown, null, cancellationToken).ConfigureAwait(false)).Rows;

    private async Task<(LandingAnswer Answer, LandingRows Rows)> ReadAsync(string call, ArtworkWidths widths, LandingRows? shown,
        Action<Utf8JsonWriter>? arguments, CancellationToken cancellationToken)
    {
        // Other rows may come on screen while this reads.
        using var held = shown?.Hold();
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
        if (answer.Unchanged && shown is not null) return (answer, shown.Hold());
        return (answer, new LandingRows(page ?? throw new BaleCoreException($"{call} made no page."), answer.Incomplete, answer.Digest));
    }
}
