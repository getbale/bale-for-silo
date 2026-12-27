using Bale.Core;
using Bale.Xbox.Services;

namespace Bale.Xbox;

/// <summary>Play in the menu of a card (native/bale-app/src/landing_page/menu.rs).</summary>
public sealed partial class RustAppPage
{
    private bool _playing;

    /// <summary>Starts a title without its page. One at a time: a second Play while the first one's title loads does nothing.</summary>
    private async Task PlayAsync(SiloClient client, string contentId, string? library)
    {
        if (_playing) return;
        _playing = true;
        var profile = client.ProfileId;
        try
        {
            var request = await CardPlayback.RequestAsync(client, contentId, library);
            // Detail, Back or a profile change while the target loaded owns the next screen: never push over it.
            if (_rust is null || !ReferenceEquals(client, Session.Client) || client.ProfileId != profile) return;
            if (request is null)
            {
                Toasts.Show(CardPlayback.LoadFailed);
                return;
            }
            ShellPage.Current?.OpenPlayer(request);
        }
        catch (Exception ex)
        {
            Log.Info($"Rust page: play handoff type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}");
            Toasts.Show(CardPlayback.LoadFailed);
        }
        finally
        {
            _playing = false;
        }
    }
}
