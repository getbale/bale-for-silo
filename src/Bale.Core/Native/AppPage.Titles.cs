using System.Text.Json;
using Bale.Core.Detail;

namespace Bale.Core.Native;

/// <summary>What only a title's page needs (native/bale-app/src/title_page.rs).</summary>
public sealed partial class AppPage
{
    private static void WritePlayback(Utf8JsonWriter json, AppPlayback playback)
    {
        json.WriteStartObject("playback");
        json.Record("audio", playback.Audio, AutoTracksJson.Default.ClientAudioCapabilities);
        json.WriteString("audio_language", playback.AudioLanguage);
        json.WriteEndObject();
    }

    /// <summary>Whether an app took the link that the page gave.</summary>
    public void TellLink(bool opened) => Tell("link", json => json.WriteBoolean("opened", opened));
}

/// <summary>What decides the file and the tracks a title's page starts, as far as the host knows it.</summary>
/// <param name="AudioLanguage">What is known of the viewer's setting, empty for no preference; null when it was never read.</param>
public sealed record AppPlayback(ClientAudioCapabilities Audio, string? AudioLanguage);
