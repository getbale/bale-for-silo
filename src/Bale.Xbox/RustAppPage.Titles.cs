using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using System.Text.Json;
using Windows.Foundation;

namespace Bale.Xbox;

/// <summary>What only a title's page needs of the host: its place in the back stack and its episodes' card menu.</summary>
public sealed partial class RustAppPage
{
    /// <summary>A title's page (also while it is fading out).</summary>
    internal bool ShowsTitle => _entry?.Title is not null;

    private void OnNavigatedToTitle(RustTitleEntry title)
    {
#if DEBUG_SERVER
        DebugDetailOpenTiming.Shared.At("navigatedTo");
#endif
        // The frame's own colour is behind a title's backdrop.
        Background = null;
        // The TV may have changed since launch: refresh before the page picks a version.
        PlaybackClaims.RefreshVersionMatch();
        title.TakeReturn();
    }

    /// <summary>What Auto goes by as far as the console knows it, and what the player left.</summary>
    private static AppPlayback Playback(SiloClient client, RustTitleEntry title) => new(XboxAudioCapabilities.Current,
        client.Settings.AudioLanguage is { Known: true } setting ? setting.Language : null, DisplayVersionMatch.Current,
        title.Played, title.SavedTracks);

    /// <summary>The page has drawn this title.</summary>
    private void Shows(RustTitleEntry title, string contentId)
    {
        title.ShownId = contentId;
#if DEBUG_SERVER
        // The DetailOpen breakdown (PageFrame starts it): Rust has laid the page out and drawn it.
        var timing = DebugDetailOpenTiming.Shared;
        if (!timing.IsActive) return;
        timing.MarkHero();
        timing.RecordLayoutPass();
        timing.MarkCastRail(none: !DebugTitle.State.HasCast);
#endif
    }

    /// <summary>
    /// The menu of an episode's card. A season's episodes come without their membership in Favorites: it is read as the menu
    /// opens. A write goes on when the viewer leaves, and the page takes how it ends.
    /// </summary>
    private static RustCardTarget EpisodeMenu(RustAppEntry entry, string episode, bool played, Rect? anchor)
    {
        var page = entry.Page;
        return new RustCardTarget(
            episode,
            new ItemFlags(false, false, played),
            CardMenu.ForEpisode(played, favorite: false),
            (updated, action) => page.TellFlags(new PageFlags(episode, updated.InWatchlist, updated.IsFavorite, updated.Played,
                ClearProgress: action == CardAction.Watched)),
            () => page.TellRestored(episode),
            anchor,
            async token => new ItemFlags(false, await entry.Client.Detail.IsFavoriteAsync(episode, token), played),
            flags => CardMenu.ForEpisode(flags.Played, flags.IsFavorite),
            action => { if (action == CardAction.Watched) page.TellCardWatched(episode); });
    }
}
