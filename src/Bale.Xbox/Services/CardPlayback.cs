using Bale.Core;

namespace Bale.Xbox.Services;

/// <summary>
/// Continue Watching's Play/Resume starts the card's own playback without a Detail page (TvHomeScreen.kt's onPlayItem,
/// TvVideoPlaybackStarter.kt; tvOS SectionRow.playItem). The tracks are Auto, as a Detail page would start them.
/// </summary>
internal static class CardPlayback
{
    /// <summary>The short toast for a failed Detail load (DetailPage.Trailers.cs and DetailPage.Player.cs say the same).</summary>
    public const string LoadFailed = "Couldn't load playback details. Try again.";

    /// <summary>Null when the target is a series or season: a container never plays.</summary>
    /// <param name="target">What the card plays: the episode a series card resumes, else its own title.</param>
    /// <param name="library">The library the card's row opens its titles in.</param>
    public static async Task<PlayerRequest?> RequestAsync(SiloClient client, string target, string? library)
    {
        var headStart = PlayerRequest.BeginStart(client);
        // Detail reads are cached for five minutes, and the player resumes from this leaf's saved position: read it fresh.
        client.Detail.Forget(target);
        var detail = await client.Detail.GetAsync(target, library);
        if (detail.PlaysEpisodes) return null;
        // A failed profile read still starts, on the device/English fallback.
        var auto = await AutoTrackPolicy.ReadAsync(client, ex => Log.Error("Continue Watching track policy", ex));
        return new PlayerRequest(detail, detail.Files.Launch(auto)) { HeadStart = headStart };
    }
}
