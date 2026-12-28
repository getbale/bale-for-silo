using System.Text.Json;
using Bale.Core;
using Bale.Core.Native;
using Windows.System;

namespace Bale.Xbox.Services;

/// <summary>What a title's page has of the host: what this Xbox plays, and the app that opens a trailer's link.</summary>
internal sealed partial class HostedPage
{
    /// <summary>What Auto goes by as far as this side knows it: the display is Rust's.</summary>
    private static AppPlayback Playback(SiloClient client) =>
        new(XboxAudioCapabilities.Current, client.Settings.AudioLanguage is { Known: true } setting ? setting.Language : null);

    private bool OnTitleRequest(string? what, JsonElement request)
    {
        switch (what)
        {
            case "link":
                _ = OpenLinkAsync(Text(request, "url")!);
                return true;
            default:
                return false;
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
