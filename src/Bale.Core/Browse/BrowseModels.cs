using System.Text.Json;

namespace Bale.Core.Browse;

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
