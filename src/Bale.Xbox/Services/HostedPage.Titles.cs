using System.Text.Json;
using Bale.Core;
using Bale.Core.Native;
using Bale.Core.Playback;
using Windows.System;

namespace Bale.Xbox.Services;

/// <summary>What a page starts: the player, and the app that opens a trailer's link.</summary>
internal sealed partial class HostedPage
{
    // What went out for the player while the page still read its title.
    private PlaybackHeadStart? _headStart;
    private bool _isLoadingPlay;

    /// <summary>What Auto goes by as far as the player's side knows it: the display is Rust's.</summary>
    private static AppPlayback Playback(SiloClient client) =>
        new(XboxAudioCapabilities.Current, client.Settings.AudioLanguage is { Known: true } setting ? setting.Language : null);

    private bool OnTitleRequest(string? what, JsonElement request)
    {
        switch (what)
        {
            case "prepare_player":
                _headStart = PlayerRequest.BeginStart(_client!);
                return true;
            case "link":
                _ = OpenLinkAsync(Text(request, "url")!);
                return true;
            default:
                return false;
        }
    }

    /// <summary>Makes a player ready with a title that the page has, on the file and the tracks it chose.</summary>
    /// <param name="play">navigation/host.rs's <c>Play</c>.</param>
    internal bool MakePlayer(JsonElement play)
    {
        var headStart = _headStart;
        _headStart = null;
        try
        {
            var title = Page.Title(Text(play, "content_id")!, Text(play, "library"))
                ?? throw new InvalidOperationException("The page has no such title.");
            // Its own title doesn't say which episode is the last one its file plays.
            if (Number(play, "episode_number_end") is { } end) title = title with { EpisodeNumberEnd = (long)end };
            PagesWindow.Prepare(new PlayerRequest(title, AppPage.ReadTracks(play.GetProperty("tracks")),
                Number(play, "start"), SuppressResumeRewind: Is(play, "is_exact")) { HeadStart = headStart });
            return true;
        }
        catch (Exception ex)
        {
            Log.Error("Rust page: player handoff", ex);
            return false;
        }
    }

    private static double? Number(JsonElement json, string name) =>
        json.GetProperty(name) is { ValueKind: JsonValueKind.Number } number ? number.GetDouble() : null;

    /// <summary>
    /// Play in the menu of a card starts a title without its page. One at a time: a second Play while the first one's title loads
    /// does nothing.
    /// </summary>
    internal async Task LoadPlayAsync(string contentId, string? library)
    {
        if (_isLoadingPlay || _client is not { } client) return;
        _isLoadingPlay = true;
        try
        {
            var request = await CardPlayback.RequestAsync(client, contentId, library);
            // Detail, Back or a profile change while the target loaded owns the next screen: never push over it.
            if (_wasLeft || !IsForViewer) return;
            if (request is null)
            {
                Toasts.Show(CardPlayback.LoadFailed);
                return;
            }
            PagesWindow.Prepare(request);
            PagesWindow.Tell(WindowEvent.PlayReady(Page.Id));
        }
        catch (Exception ex)
        {
            Log.Info($"Rust page: play handoff type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}");
            Toasts.Show(CardPlayback.LoadFailed);
        }
        finally
        {
            _isLoadingPlay = false;
        }
    }

    /// <summary>A trailer goes to the app that opens its link, which is never logged. The page says when there is none.</summary>
    private async Task OpenLinkAsync(string url)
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
        Page.TellLink(opened);
    }
}
