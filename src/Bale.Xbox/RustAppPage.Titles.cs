using Bale.Core;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Bale.Xbox.Views;

namespace Bale.Xbox;

/// <summary>What only a title's page needs of the host: its place in the back stack.</summary>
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
}
