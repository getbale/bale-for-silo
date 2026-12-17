namespace Bale.Core.Detail;

/// <summary>
/// Which items Bale can play. Audiobook playback isn't built yet, so an audiobook shows "Audiobooks coming soon" in
/// Detail's Play place and leaves out every Play, Resume and Start Over action and the playback rows in "…" and in
/// card menus (ui-pages B.1 "Audiobooks: coming soon", decisions #41, owner 12-17).
/// </summary>
public static class Playability
{
    /// <summary>The label of the pill in Play's place on an audiobook's Detail; also its accessible name.</summary>
    public const string ComingSoonLabel = "Audiobooks coming soon";

    /// <summary>Whether <paramref name="type"/> is an audiobook (<c>audiobook</c> or <c>audiobooks</c>, any case or spacing).</summary>
    public static bool IsAudiobook(string? type) => type?.Trim().ToLowerInvariant() is "audiobook" or "audiobooks";

    /// <summary>Whether an item of <paramref name="type"/> offers Play: every type but audiobooks.</summary>
    public static bool CanPlay(string? type) => !IsAudiobook(type);
}
