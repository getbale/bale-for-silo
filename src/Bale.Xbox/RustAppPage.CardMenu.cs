using Bale.Core;
using Bale.Core.Browse;
using Bale.Xbox.Services;
using Windows.UI.Core;

namespace Bale.Xbox;

/// <summary>
/// The menu of the card with focus. A page with rows of its own (a landing) gives the whole menu and does what is chosen;
/// for the others the host has the flags' rows and writes them. And what such a choice asks of the host.
/// </summary>
public sealed partial class RustAppPage
{
    private bool _playing;

    private RustCardTarget? FocusedCard()
    {
        if (_rust is not { } rust || _entry is not { } entry) return null;
        var page = entry.Page;
        if (page.CardMenu() is { } menu)
            return RustCardTarget.OfPage(menu, () => page.Tell("card_menu_opened"), page.TellCardChosen, rust.FocusedArt());
        var subject = page.MenuSubject();
        if (subject is { Episode: { } episode }) return EpisodeMenu(entry, episode, subject.Played, rust.FocusedArt());
        var target = RustGridCards.MenuTarget(subject?.Card, page.TellFlags, page.TellRestored, rust.FocusedArt());
        if (target is null || !entry.ReadsFlagsForMenu) return target;
        // Only what the page itself says of watched counts: a release has no other.
        return target with
        {
            FetchFlags = async stop => (await entry.Client.Detail.GetAsync(target.ContentId).WaitAsync(stop)).Flags with { Played = target.Flags.Played },
            EntriesForFlags = flags => CardMenu.ForFlags(flags),
        };
    }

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

    /// <summary>For You has nothing: the shell shows the Watchlist in its place, after this page's entry is over.</summary>
    private void OfferWatchlist()
    {
        var asking = _rust;
        _ = Dispatcher.RunAsync(CoreDispatcherPriority.Low, () =>
        {
            if (asking is not null && ReferenceEquals(asking, _rust)) ShellPage.Current?.ShowForYouWatchlistFallback(this);
        });
    }
}
