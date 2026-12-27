using System.Text.Json;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.System;

namespace Bale.Xbox;

/// <summary>What a title's page starts: the player, its AV1 decoder ahead of it, and the app that opens a trailer's link.</summary>
public sealed partial class RustAppPage
{
    // What went out for the player while the page still read its title.
    private PlaybackHeadStart? _headStart;

    /// <summary>Opens the player with a title that the page has, on the file and the tracks it chose.</summary>
    private void OpenPlayer(RustAppEntry entry, JsonElement request)
    {
        var headStart = _headStart;
        _headStart = null;
        try
        {
            var title = entry.Page.Title(Text(request, "content_id")!, Text(request, "library"))
                ?? throw new InvalidOperationException("The page has no such title.");
            // Its own title doesn't say which episode is the last one its file plays.
            if (Number(request, "episode_number_end") is { } end) title = title with { EpisodeNumberEnd = (long)end };
            Frame.Navigate(typeof(PlayerPage), new PlayerRequest(title, AppPage.ReadTracks(request.GetProperty("tracks")),
                Number(request, "start"), SuppressResumeRewind: request.GetProperty("is_exact").GetBoolean()) { HeadStart = headStart });
        }
        catch (Exception ex)
        {
            Log.Error("Rust page: player handoff", ex);
            entry.Page.Tell("play_failed");
        }
    }

    private static double? Number(JsonElement request, string name) =>
        request.GetProperty(name) is { ValueKind: JsonValueKind.Number } number ? number.GetDouble() : null;

    /// <summary>
    /// An AV1 version the viewer may play warms rav1g while they read the page, once per process and off the UI thread (owner,
    /// 2026-11-26; Rav1gPrewarm).
    /// </summary>
    private static void WarmDecoder(RustAppEntry entry, string contentId, string? file)
    {
        if (!Rav1gPrewarm.Requested && entry.Page.Title(contentId, library: null) is { } title) Rav1gPrewarm.ForDetail(title.Files, file);
    }

    /// <summary>A trailer goes to the app that opens its link, which is never logged. The page says when there is none.</summary>
    private static async Task OpenLinkAsync(RustAppEntry entry, string url)
    {
        var opened = false;
        try
        {
            opened = await Launcher.LaunchUriAsync(new Uri(url));
        }
        catch (Exception ex)
        {
            Log.Info($"Rust page: link type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}");
        }
        entry.Page.TellLink(opened);
    }
}
