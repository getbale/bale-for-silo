using System.Runtime.InteropServices;
using Bale.Core.Native;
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

    private static Frame? _player;
    /// <summary>They still fade out, the first to be left first.</summary>
    private static readonly Queue<Frame> LeftPlayers = new();

    /// <summary>The player on screen, from the moment it begins to fade in until it begins to fade out.</summary>
    internal static PlayerPage? Player => _player?.Content as PlayerPage;

    /// <summary>What is in the player's place: the player, or the debug server's sample of Home.</summary>
    internal static Page? InPlayersPlace => _player?.Content as Page;

    /// <summary>One page fades into another.</summary>
    internal static bool IsFading => DropsKey(isBack: false);

    private static void PlayerComes()
    {
        try
        {
            var type = typeof(PlayerPage);
#if DEBUG_SERVER
            if (_debugComesHome) type = typeof(RustHomePage);
            _debugComesHome = false;
#endif
            var frame = _player = new Frame
            {
                FontFamily = LayoutV2.Inter,
                XYFocusKeyboardNavigation = XYFocusKeyboardNavigationMode.Enabled,
            };
            var visual = ElementCompositionPreview.GetElementVisual(frame);
            visual.Opacity = 0;
            Put(frame, PlayerLayer);
            if (!frame.Navigate(type) || frame.Content is not Page page)
                throw new InvalidOperationException("The player's page didn't open.");
            if (page is PlayerPage { IsOpen: false }) throw new InvalidOperationException("No player was made ready.");
            page.Loaded += (_, _) =>
            {
                if (ReferenceEquals(frame, _player)) ShowPlayer(visual);
            };
#if DEBUG_SERVER
            DebugNotePlayer(page);
#endif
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

    /// <summary>What is on screen instead takes the focus and the keys.</summary>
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

    /// <summary>Whether the debug server's sample of Home had a use for Back. The player hears of it from the window itself.</summary>
    private static bool PlayerTakesBack() => InPlayersPlace is IBackHandler page && page.OnBack();
}
