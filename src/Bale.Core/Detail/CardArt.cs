namespace Bale.Core.Detail;

public enum ArtKind
{
    Still,
    Logo,
    /// <summary>The series' wide art blurred and dimmed with no logo: an episode without a still when title art is off.</summary>
    BlurredWide,
}

/// <summary>What an episode's card on its series' page shows (ui-components "Wide card art").</summary>
/// <param name="Url">With <see cref="ArtKind.BlurredWide"/> the wide art.</param>
/// <param name="PosterUrl">Behind a logo, where there is no <paramref name="WideBackgroundUrl"/>.</param>
public readonly record struct CardArt(Uri Url, ArtKind Kind, Uri? PosterUrl = null, Uri? WideBackgroundUrl = null);
