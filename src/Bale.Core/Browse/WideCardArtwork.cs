using static Bale.Core.Browse.CalendarArtwork;

namespace Bale.Core.Browse;

/// <summary>Artwork order shared by Calendar and wide title cards.</summary>
internal static class WideCardArtwork
{
    // Retain both choices for a protected episode so an optimistic watched toggle can update the card in place.
    internal sealed record SpoilerArtwork(Uri Still, CardArt? Fallback)
    {
        internal CardArt? Select(bool started) => started ? new CardArt(Still, ArtKind.Still) : Fallback;
    }

    internal static Uri? ImageUrl(CardArt? art) => art is { Kind: ArtKind.Still or ArtKind.Wide } image ? image.Url : null;

    internal static CardArt? Title(Uri? still, Uri? wide, Uri? logo, Uri? poster, bool showLogo) =>
        still is not null ? new CardArt(still, ArtKind.Still)
        : wide is not null ? new CardArt(wide, ArtKind.Wide)
        : showLogo && logo is not null ? new CardArt(logo, ArtKind.Logo, poster)
        : poster is not null ? new CardArt(poster, ArtKind.Poster) : null;
}
