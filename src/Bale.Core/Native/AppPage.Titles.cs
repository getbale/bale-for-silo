using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Native;

/// <summary>What only a title's page needs: the player starts from there (native/bale-app/src/title_page.rs).</summary>
public sealed partial class AppPage
{
    private static void WritePlayback(Utf8JsonWriter json, AppPlayback playback)
    {
        json.WriteStartObject("playback");
        json.Record("audio", playback.Audio, AutoTracksJson.Default.ClientAudioCapabilities);
        json.WriteString("audio_language", playback.AudioLanguage);
        WriteDisplay(json, playback.Display);
        json.WriteEndObject();
    }

    internal static void WriteDisplay(Utf8JsonWriter json, DisplayVersionMatch? display)
    {
        if (display is null) json.WriteNull("display");
        else json.Record("display", display, BaleCoreJson.Default.DisplayVersionMatch);
    }

    /// <summary>The connected display is known now, or is another one (<see cref="DisplayVersionMatch.Current"/>).</summary>
    public void TellDisplay(DisplayVersionMatch? display) => Tell("display", json => WriteDisplay(json, display));

    /// <summary>Whether an app took the link that the page gave.</summary>
    public void TellLink(bool opened) => Tell("link", json => json.WriteBoolean("opened", opened));

    /// <summary>
    /// The title that the page has just asked the host to do something with, as the page has it; null when it has none with this id.
    /// </summary>
    /// <param name="library">The library it is opened from.</param>
    public unsafe ItemDetail? Title(string id, string? library)
    {
        var name = Encoding.UTF8.GetBytes(id);
        nint title;
        fixed (byte* text = name) title = bale_app_title(Id, text, (nuint)name.Length);
        return BaleCorePage.Own(title) is { } page ? page.Detail() with { LibraryId = library } : null;
    }

    /// <summary>The file and the tracks that the page starts the player with (host.rs's <c>Play::tracks</c>).</summary>
    public static PlaybackSelection ReadTracks(JsonElement tracks) => tracks.Deserialize(BaleCoreJson.Default.PlaybackLaunch)!.Selection;

    /// <summary>What the player says of where the series' page goes on (host.rs's <c>PlayedSeries</c>); null for an empty text.</summary>
    public static SeriesPlaybackReturn? ReadPlayed(string played)
    {
        if (played.Length == 0) return null;
        using var json = JsonDocument.Parse(played);
        var series = json.RootElement;
        return new(series.GetProperty("series_id").GetString()!, series.GetProperty("episode_id").GetString()!, Number("season"))
        {
            UnresolvedFinishedEpisodeNumber = Number("finished"),
        };
        long? Number(string name) => series.GetProperty(name) is { ValueKind: JsonValueKind.Number } number ? number.GetInt64() : null;
    }

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe nint bale_app_title(ulong page, byte* id, nuint length);
}

/// <summary>What decides the file and the tracks a title's page starts, as far as the host knows it.</summary>
/// <param name="AudioLanguage">What is known of the viewer's setting, empty for no preference; null when it was never read.</param>
/// <param name="Display">Null: it isn't known.</param>
public sealed record AppPlayback(ClientAudioCapabilities Audio, string? AudioLanguage, DisplayVersionMatch? Display);
