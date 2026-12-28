#if DEBUG_SERVER
namespace Bale.Core.Native;

/// <summary>The file of the player's film, by the film's number (native/bale-native/src/film_abi.rs).</summary>
public static class DebugFilm
{
    /// <summary>The bytes of the film's file, for a look into it from any thread but the UI's.</summary>
    public static Stream OpenFile(ulong film) => new FilmFile(film);

}
#endif
