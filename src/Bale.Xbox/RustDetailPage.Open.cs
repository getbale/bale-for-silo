using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.System;

namespace Bale.Xbox;

/// <summary>
/// What the page's buttons and cards open: the player, or another page on this frame, from which Back returns here. And the
/// menu of a card.
/// </summary>
public sealed partial class RustDetailPage
{
    // Something is on its way to open: until then another press does nothing.
    private bool _opening;

    private void RunAction(TitlePage page, string kind)
    {
        switch (kind)
        {
            // An audiobook shows the coming-soon pill instead (bale_ui sends no event for it), and has nothing to play.
            case "play" or "restart":
                if (page.Play() is { } play) _ = PlayAsync(page, play.Id, play.EpisodeNumberEnd, start: kind == "restart" ? 0.0 : null);
                break;
            case "trailer":
                if (page.Trailer() is { } trailer) _ = PlayTrailerAsync(page, trailer);
                break;
            case "watchlist":
                page.Tell(new TitlePageEvent.Toggle("watchlist"));
                break;
            case "more":
                ShowMoreMenu();
                break;
            default:
                Log.Info($"Rust detail: {kind} is not built yet");
                break;
        }
    }

    /// <summary>
    /// A trailer plays; a related or collection title opens its own Detail (Back returns here, on the card); a collection opens
    /// its grid; a cast card opens the person's page (RustPersonPage).
    /// </summary>
    private void OpenCard(TitlePage page, string row, string item)
    {
        if (Session.Client is not { } client) return;
        switch (page.Card(row, item))
        {
            case { Episode: { } episode }:
                _ = PlayAsync(page, episode.ContentId, episode.EpisodeNumberEnd);
                break;
            case { Trailer: { } trailer }:
                _ = PlayTrailerAsync(page, trailer);
                break;
            case { Person: { } person }:
                _ = OpenPersonAsync(page, client, person);
                break;
            case { Card: { Collection: not null } collection, LibraryType: var libraryType }:
                var source = LibraryCatalogSource.FromTitlePage(collection, libraryType, client.LibraryBrowse);
                Frame.Navigate(GridPages.For(source), new CatalogGridEntry(source, client));
                break;
            // A list may name the page's own title.
            case { Card: { } title } when title.ContentId != page.Line()?.Title.ContentId:
                if (row == "related") DetailRoute.NavigateSimilar(Frame, _entry, title.ContentId, title.Type);
                else DetailRoute.Navigate(Frame, title.ContentId, title.Type);
                break;
        }
    }

    /// <summary>PM-Grid-4: focus has rested on a card. The page itself reads the title of an episode it rests on.</summary>
    private void ReadAhead()
    {
        if (_page is { } page && Session.Client is { } client && _focused is { Row: { } row, Item: { } item }
            && page.Card(row, item) is { Card: { Collection: null } title }) client.Detail.PreloadPage(title.ContentId);
    }

    /// <summary>Starts the player with the title <paramref name="id"/>, on the tracks and the file its page shows.</summary>
    /// <param name="numberEnd">The last episode its file plays, which its own title doesn't say.</param>
    /// <param name="start">Where it starts in seconds; null: where it resumes.</param>
    /// <param name="exactStart">Like a seek, with no resume rewind: the debug server's start=.</param>
    private async Task PlayAsync(TitlePage page, string id, long? numberEnd, double? start = null, bool exactStart = false)
    {
        if (_opening) return;
        page.Tell(new TitlePageEvent.Alert(string.Empty));
        _opening = true;
        try
        {
            var headStart = Session.Client is { } client ? PlayerRequest.BeginStart(client) : null;
            var playable = await page.ReadToPlayAsync(id);
            if (!ReferenceEquals(page, _page) || playable.PlaysEpisodes) return;
            if (numberEnd is { } end) playable = playable with { EpisodeNumberEnd = end };
            var picks = _entry.Picks.For(playable);
            var request = new PlayerRequest(playable, LaunchSelection(playable, picks, _entry.Picks.PendingAudioChoiceFor(playable)),
                start ?? PlayLabel.StartOverrideFor(playable, picks), SuppressResumeRewind: exactStart) { HeadStart = headStart };
            _entry.Starts(id);
            Frame.Navigate(typeof(PlayerPage), request);
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail: player handoff", ex);
            _page?.Tell(new TitlePageEvent.Alert(CardPlayback.LoadFailed));
        }
        finally
        {
            _opening = false;
        }
    }

    /// <summary>The player starts on exactly what the Subtitles value shows, Auto's included.</summary>
    private PlaybackSelection LaunchSelection(ItemDetail playable, PlaybackSelection picks, PendingSeriesAudioChoice? pendingAudio)
    {
        var auto = _entry.Auto;
        return PlaybackLaunchTracks.For(playable, picks, auto?.AudioLanguage, auto?.Audio, auto?.Subtitles, pendingAudio);
    }

    /// <summary>
    /// A local extra plays in the player from its start; a YouTube trailer goes to the app that opens youtube.com links, with
    /// Android's toast when none does. A trailer's link is never logged.
    /// </summary>
    private async Task PlayTrailerAsync(TitlePage page, TrailerCard card)
    {
        if (_opening || Session.Client is not { } client) return;
        page.Tell(new TitlePageEvent.Alert(string.Empty));
        var action = TrailerLaunch.For(card);
        _opening = true;
        try
        {
            switch (action)
            {
                case ExtraPlayback extra:
                    var headStart = PlayerRequest.BeginStart(client);
                    var playable = await client.Detail.GetAsync(extra.ContentId);
                    if (!ReferenceEquals(page, _page)) return;
                    if (TrailerLaunch.Selection(playable, extra) is { } selection)
                    {
                        _entry.Starts(extra.ContentId);
                        Frame.Navigate(typeof(PlayerPage), new PlayerRequest(playable, LaunchSelection(playable, selection, pendingAudio: null),
                            TrailerLaunch.StartPosition) { HeadStart = headStart });
                    }
                    else Toasts.Show(CardPlayback.LoadFailed);
                    break;
                case TrailerLink link:
                    if (!(TrailerLaunch.IsAllowedLink(link.Link) && await Launcher.LaunchUriAsync(link.Link)))
                        Toasts.Show(TrailerLaunch.NoAppMessage);
                    break;
                default:
                    Toasts.Show(CardPlayback.LoadFailed);
                    break;
            }
        }
        catch (Exception ex)
        {
            Log.Info($"Rust detail trailer type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}");
            if (_page is not null) Toasts.Show(action is TrailerLink ? TrailerLaunch.NoAppMessage : CardPlayback.LoadFailed);
        }
        finally
        {
            _opening = false;
        }
    }

    /// <summary>The credit's person, whom an older credit has only by name.</summary>
    private async Task OpenPersonAsync(TitlePage page, SiloClient client, CastMember member)
    {
        if (_opening) return;
        _opening = true;
        try
        {
            var personId = await client.Grids.ResolvePersonAsync(member);
            if (!ReferenceEquals(page, _page) || !ReferenceEquals(client, Session.Client) || string.IsNullOrWhiteSpace(personId)) return;
            Frame.Navigate(typeof(RustPersonPage), new PersonPageEntry(personId));
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail: open person", ex);
        }
        finally
        {
            _opening = false;
        }
    }

    /// <summary>
    /// The focused card for its menu: an episode or another title. A write goes on when the viewer leaves, and the title's page
    /// takes how it ends.
    /// </summary>
    private RustCardTarget? FocusedCardTarget()
    {
        if (_page is not { } page || Session.Client is not { } client || _focused is not { Row: { } row, Item: { } item }) return null;
        var card = page.Card(row, item);
        var anchor = _rust?.FocusedArt();
        if (card?.Episode is not { } episode) return RustGridCards.MenuTarget(card?.Card, Set, Restore, anchor);
        return new RustCardTarget(
            episode.ContentId,
            new ItemFlags(false, false, episode.Played),
            CardMenu.ForEpisode(episode.Played, favorite: false),
            (updated, action) => Set(new PageFlags(episode.ContentId, updated.InWatchlist, updated.IsFavorite, updated.Played,
                ClearProgress: action == CardAction.Watched)),
            () => Restore(episode.ContentId),
            anchor,
            async token => new ItemFlags(false, await client.Detail.IsFavoriteAsync(episode.ContentId, token), episode.Played),
            flags => CardMenu.ForEpisode(flags.Played, flags.IsFavorite),
            action => { if (action == CardAction.Watched) page.Tell(new TitlePageEvent.CardWatched(episode.ContentId)); });

        void Set(PageFlags flags) => page.Tell(new TitlePageEvent.CardFlags(flags.ContentId, flags.InWatchlist, flags.Favorite,
            flags.Played, flags.ClearProgress));
        void Restore(string id) => page.Tell(new TitlePageEvent.CardRestore(id));
    }
}
