using System.Runtime.InteropServices;
using Bale.Core.Native;
using Bale.Core.Playback;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox.Services;

/// <summary>
/// The player: the one page that is XAML's, over everything that Rust draws. When it comes and goes is Rust's to say. Each has a
/// frame of its own: while the next episode's fades in, the one before still fades out.
/// </summary>
internal static partial class PagesWindow
{
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_window_player(nint visual);

    /// <summary>Under what Rust draws, which fades in over a player that was left.</summary>
    private const int LeftPlayerLayer = 0;

    /// <summary>What the next frame shows, and with what.</summary>
    private static (Type Page, object? Parameter)? _prepared;
    private static Frame? _player;
    /// <summary>They still fade out, the first to be left first.</summary>
    private static readonly Queue<Frame> LeftPlayers = new();
    private static TaskCompletionSource? _settles;

    /// <summary>The player on screen, from the moment it begins to fade in until it begins to fade out.</summary>
    internal static PlayerPage? Player => _player?.Content as PlayerPage;

    /// <summary>What is in the player's place: the player, or the debug server's sample of Home.</summary>
    internal static Page? InPlayersPlace => _player?.Content as Page;

    /// <summary>One page fades into another.</summary>
    internal static bool IsFading => DropsKey(isBack: false);

    /// <summary>Makes a player ready: it opens when the window is told that it may (<see cref="WindowEvent"/>).</summary>
    internal static void Prepare(PlayerRequest request) => _prepared = (typeof(PlayerPage), request);

    /// <summary>The next episode's player takes this one's place, and has the same way back.</summary>
    internal static void OpenNext(PlayerRequest request)
    {
        Prepare(request);
        Tell(WindowEvent.NextEpisode());
    }

    /// <summary>This player has stopped: the viewer goes back to where it was opened from. Nothing when it isn't on screen any more.</summary>
    internal static void LeavePlayer(PlayerPage player)
    {
        if (ReferenceEquals(player, Player)) Tell(WindowEvent.PlayerLeft());
    }

    private static PlayerTrackChoiceReturn? _savedTracks;

    /// <summary>A player saved a choice of tracks: the page of its title reads its choices again. One player can follow another before that.</summary>
    internal static void TracksSaved(PlayerTrackPreferenceWrite write)
    {
        _savedTracks = PlayerTrackChoiceReturn.With(_savedTracks, write);
        Tell(WindowEvent.TracksSaved(_savedTracks));
    }

    /// <summary>Until what comes on screen covers what was there.</summary>
    internal static Task WhenSettledAsync() => IsFading
        ? (_settles ??= new(TaskCreationOptions.RunContinuationsAsynchronously)).Task
        : Task.CompletedTask;

    private static void Settled()
    {
        _settles?.TrySetResult();
        _settles = null;
#if DEBUG_SERVER
        DebugNoteSettled();
#endif
    }

    private static void PlayerComes()
    {
        try
        {
            var (type, parameter) = _prepared ?? throw new InvalidOperationException("No player was made ready.");
            _prepared = null;
            var frame = _player = new Frame
            {
                FontFamily = LayoutV2.Inter,
                XYFocusKeyboardNavigation = XYFocusKeyboardNavigationMode.Enabled,
            };
            var visual = ElementCompositionPreview.GetElementVisual(frame);
            visual.Opacity = 0;
            Put(frame, PlayerLayer);
            if (!frame.Navigate(type, parameter) || frame.Content is not Page page)
                throw new InvalidOperationException("The player's page didn't open.");
            page.Loaded += (_, _) =>
            {
                if (ReferenceEquals(frame, _player)) ShowPlayer(visual);
            };
#if DEBUG_SERVER
            DebugNotePlayer(page, parameter);
#endif
            UiResidency.PlayerComes(page);
        }
        catch (Exception ex)
        {
            Log.Error("the window: player", ex);
            Tell(WindowEvent.PlayerLeft());
        }
    }

    private static void ShowPlayer(Windows.UI.Composition.Visual visual)
    {
        var native = WinRT.MarshalInspectable<object>.FromManaged(visual);
        try { Check("player", bale_app_window_player(native)); }
        finally { Marshal.Release(native); }
    }

    /// <summary>What is on screen instead takes the focus and the keys. Its film ends now, whatever it does.</summary>
    private static void PlayerLeaves()
    {
        if (_player is not { } frame) return;
        _player = null;
        LeftPlayers.Enqueue(frame);
        frame.IsHitTestVisible = false;
        Canvas.SetZIndex(frame, LeftPlayerLayer);
        (frame.Content as PlayerPage)?.LeaveScreen();
        // The next episode's comes in this same turn, and then the menus' memory stays free.
        _ = frame.Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
        {
            if (_player is null) UiResidency.PlayerLeft();
        });
    }

    private static void PlayerIsGone()
    {
        if (LeftPlayers.TryDequeue(out var frame)) _root!.Children.Remove(frame);
    }

    /// <summary>Whether the player had a use for Back.</summary>
    private static bool PlayerTakesBack() => InPlayersPlace is IBackHandler page && page.OnBack();
}
