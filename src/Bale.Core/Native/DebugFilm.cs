#if DEBUG_SERVER
using System.Runtime.InteropServices;
using System.Text.Json;

namespace Bale.Core.Native;

/// <summary>What the debug server reads of the player's film itself, by its number (native/bale-native/src/film_abi.rs).</summary>
public static unsafe class DebugFilm
{
    private const string Library = "bale_native";

    [StructLayout(LayoutKind.Sequential)]
    private struct Clock
    {
        public double Position;
        public ulong Waits, WaitUs;
        public uint ReadsFile, Reserved;
    }

    /// <summary>The streams that play and who decodes them. Asks for them to be read again, which the next call has.</summary>
    public static FilmFigures? Figures(ulong film)
    {
        byte* json = null;
        nuint length = 0;
        if (bale_film_figures(film, &json, &length) != 0 || json == null) return null;
        try { return JsonSerializer.Deserialize(new ReadOnlySpan<byte>(json, checked((int)length)), BaleCoreJson.Default.FilmFigures); }
        finally { bale_ui_free(json, length); }
    }

    /// <summary>Where the film is, in player seconds, and what its file's reader waited for the network. From any thread.</summary>
    /// <returns>Null: the film is closed.</returns>
    public static (double Position, (long Waits, TimeSpan Time)? Network)? Now(ulong film)
    {
        Clock clock;
        if (bale_film_clock(film, &clock) != 0) return null;
        return (clock.Position, clock.ReadsFile != 0 ? ((long)clock.Waits, TimeSpan.FromMicroseconds(clock.WaitUs)) : null);
    }

    /// <summary>The bytes of the film's file, for a look into it from any thread but the UI's.</summary>
    public static Stream OpenFile(ulong film) => new FilmFile(film);

    [DllImport(Library, ExactSpelling = true)] private static extern int bale_film_figures(ulong film, byte** json, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_film_clock(ulong film, Clock* clock);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_ui_free(byte* text, nuint length);
}
#endif
