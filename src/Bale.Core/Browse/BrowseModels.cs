using System.Text.Json;

namespace Bale.Core.Browse;

/// <summary>
/// One card of a landing as its menu, the reader, the player and the hero's details read it. What it draws is Rust's
/// (<see cref="LandingRows"/>).
/// </summary>
/// <param name="Title">The movie or series title.</param>
/// <param name="EpisodeTitle">The episode's own title on episode cards.</param>
/// <param name="PlayContentId">What Play starts; the card itself when null.</param>
public sealed record MediaCard(
    string ContentId,
    string Type,
    string Title,
    string? EpisodeTitle,
    string? Overview,
    string? PlayContentId,
    string? SeriesId)
{
    public Detail.ItemFlags Flags { get; init; } = new(false, false, false);

    /// <summary>A card of a row of collections: what it opens. Its content id names no title; never send it to the server.</summary>
    public CollectionTarget? Collection { get; init; }

    public bool IsCollection => Collection is not null;

    public double? PositionSeconds { get; init; }

    /// <summary>The observed server stamp, required to dismiss a Continue Watching card safely.</summary>
    public DateTimeOffset? ProgressUpdatedAt { get; init; }

    /// <summary>The compact marquee's facts, formatted with the same rules as Detail.</summary>
    public Detail.HeroMetadata? CompactMetadata { get; init; }

    /// <summary>The overlay's resolution ("1080p") for a landing's details line (<see cref="Detail.DetailsLine"/>).</summary>
    public string? OverlayResolution { get; init; }

    /// <summary>The overlay's channel layout ("5.1") for a landing's details line; the codec is never used there.</summary>
    public string? OverlayAudioChannels { get; init; }
}

/// <summary>Device-pixel widths the TV draws each kind of art at, so the server sends the right size.</summary>
public sealed record ArtworkWidths(int Poster, int Backdrop, int Logo, int Still)
{
    /// <summary>
    /// A 1080p TV (2 device pixels per layout pixel), using Silo's TV sizes: 88-wide Home posters,
    /// 186-wide Continue Watching thumbs, a 440-wide marquee logo and a full-width backdrop.
    /// </summary>
    public static ArtworkWidths Tv1080 { get; } = new(Poster: 208, Backdrop: 1920, Logo: 880, Still: 372);

    /// <summary>The argument "widths" of the calls that read cards (native/bale-core/src/page_calls.rs).</summary>
    internal void Write(Utf8JsonWriter arguments)
    {
        arguments.WriteStartObject("widths");
        arguments.WriteNumber("poster", Poster);
        arguments.WriteNumber("backdrop", Backdrop);
        arguments.WriteNumber("logo", Logo);
        arguments.WriteNumber("still", Still);
        arguments.WriteEndObject();
    }
}
