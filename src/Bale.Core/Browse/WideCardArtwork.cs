using static Bale.Core.Browse.CalendarArtwork;

namespace Bale.Core.Browse;

/// <summary>Artwork order shared by Calendar and wide title cards.</summary>
internal static class WideCardArtwork
{
    internal static CardArt? Title(Uri? still, Uri? wide, Uri? logo, Uri? poster, bool showLogo) =>
        still is not null ? new CardArt(still, ArtKind.Still)
        : wide is not null ? new CardArt(wide, ArtKind.Wide)
        : showLogo && logo is not null ? new CardArt(logo, ArtKind.Logo, poster)
        : poster is not null ? new CardArt(poster, ArtKind.Poster) : null;
}
