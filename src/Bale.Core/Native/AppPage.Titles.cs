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
    /// <summary>What a title's page starts with.</summary>
    /// <param name="id">An episode's and a season's page shows their series.</param>
    /// <param name="kind">Its type, when what opens the page knows it.</param>
    /// <param name="season">The season a series opens on; null for the one of its play target.</param>
    /// <param name="episode">The episode of that season.</param>
    /// <param name="library">The library the title is opened from; null for a list of no one library.</param>
    internal static byte[] TitleStart(string id, string? kind, long? season, string? episode, string? library) => Json(json =>
    {
        json.WriteString("page", "title");
        json.WriteString("id", id);
        json.WriteString("kind", kind);
        json.Number("season", season);
        json.WriteString("episode", episode);
        json.WriteString("library", library);
    });

    private static void WritePlayback(Utf8JsonWriter json, AppPlayback playback)
    {
        json.WriteStartObject("playback");
        json.Record("audio", playback.Audio, AutoTracksJson.Default.ClientAudioCapabilities);
        json.WriteString("audio_language", playback.AudioLanguage);
        WriteDisplay(json, playback.Display);
        if (playback.Played is { } played)
        {
            json.WriteStartObject("played");
            json.WriteString("series_id", played.SeriesId);
            json.WriteString("episode_id", played.EpisodeId);
            json.Number("season", played.SeasonNumber);
            json.Number("finished", played.UnresolvedFinishedEpisodeNumber);
            json.WriteEndObject();
        }
        if (playback.SavedTracks is { } saved)
            json.Record("saved_tracks", new(saved.OwnerId, saved.Audio, saved.Subtitle), BaleCoreJson.Default.PlayerTrackChoiceReturnDto);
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

    /// <summary>The card menu marked this title watched or unwatched, and the server took it.</summary>
    public void TellCardWatched(string contentId) => Tell("card_watched", json => json.WriteString("content_id", contentId));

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

    /// <summary>A card's facts, or an episode's, which has only two.</summary>
    internal static MenuSubject ReadMenuSubject(ReadOnlySpan<byte> json)
    {
        var reader = new Utf8JsonReader(json);
        var facts = JsonElement.ParseValue(ref reader);
        return facts.TryGetProperty("episode", out var episode)
            ? new(null, episode.GetString(), facts.GetProperty("played").GetBoolean())
            : new(facts.Deserialize(BaleCoreJson.Default.PageCard));
    }

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe nint bale_app_title(ulong page, byte* id, nuint length);
}

/// <summary>What a card's menu is about.</summary>
/// <param name="Card">Null for an episode's card.</param>
/// <param name="Episode">Its id. The episodes of a season come without their membership in the viewer's lists.</param>
/// <param name="Played">Of the episode.</param>
public sealed record MenuSubject(PageCard? Card, string? Episode = null, bool Played = false);

/// <summary>What decides the file and the tracks a title's page starts, as far as the host knows it, and what the player left.</summary>
/// <param name="AudioLanguage">What is known of the viewer's setting, empty for no preference; null when it was never read.</param>
/// <param name="Display">Null: it isn't known.</param>
/// <param name="Played">Where a series' page goes on after the player.</param>
/// <param name="SavedTracks">The choices of tracks that the player saved.</param>
public sealed record AppPlayback(ClientAudioCapabilities Audio, string? AudioLanguage, DisplayVersionMatch? Display,
    SeriesPlaybackReturn? Played = null, PlayerTrackChoiceReturn? SavedTracks = null);
