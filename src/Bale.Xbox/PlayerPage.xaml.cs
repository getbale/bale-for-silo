using Bale.Core.Native;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.System;
using Windows.UI.Core;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>
/// The player's place on screen: the elements that the film, its subtitles, the controls and an error are drawn in, their sizes and
/// the keys. Everything that happens to a film is Rust's (<see cref="PlayerHost"/>); what it asks of the page is in PlayerPage.Host.cs.
/// </summary>
public sealed partial class PlayerPage : Page
{
    private readonly UISettings _motion = new();
    /// <summary>Null when nothing was made ready to play, or it couldn't be opened.</summary>
    private PlayerHost? _player;
    /// <summary>Something else has the screen.</summary>
    private bool _isLeft;
    /// <summary>A newer wish for the focus ends the tries for the one before.</summary>
    private int _focusAsked;

    /// <summary>There is a film to play.</summary>
    internal bool IsOpen => _player is not null;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    public PlayerPage()
    {
        InitializeComponent();
        SizeChanged += (_, _) => _player?.PageResized();
        SubtitleLayer.SizeChanged += (_, _) => ResizeSubtitles();
        // Not guaranteed to come on the UI thread.
        SubtitleLayer.CompositionScaleChanged += (_, _) => _ = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, ResizeSubtitles);
        Loaded += OnLoaded;
        Unloaded += (_, _) => _player?.Left();
    }

    static PlayerPage() => PlayerHost.WriteLog = WriteLines;

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        try
        {
            var panel = WinRT.MarshalInspectable<object>.FromManaged(SubtitleLayer);
            try { _player = PlayerHost.Open(this, panel, SubtitleSize()); }
            finally { System.Runtime.InteropServices.Marshal.Release(panel); }
        }
        catch (Exception ex) { LogFailure("open", ex); }
        if (_player is null) return;
        Application.Current.Suspending += OnSuspending;
        Application.Current.Resuming += OnResuming;
    }

    private void OnLoaded(object sender, RoutedEventArgs e)
    {
        if (_isLeft || _player is not { } player) return;
        // With no transport controls, the page itself owns Back until Retry becomes visible.
        FocusRetry.Until(this, () => _isLeft || _errorHost is not null || Focus(FocusState.Programmatic));
        player.Loaded();
    }

    /// <summary>Something else takes the screen from now on. The player has heard it already.</summary>
    internal void LeaveScreen()
    {
        _isLeft = true;
        Application.Current.Suspending -= OnSuspending;
        Application.Current.Resuming -= OnResuming;
    }

    // ---- The app's life

    /// <summary>What tells the system that it needn't wait any longer, once the film has closed.</summary>
    private readonly Queue<SuspendingDeferral> _suspends = new();

    private void OnSuspending(object sender, SuspendingEventArgs e)
    {
        var deferral = e.SuspendingOperation.GetDeferral();
        Log.Info("player: suspending");
        _suspends.Enqueue(deferral);
        if (_player?.Suspend() != true) FinishSuspends();
    }

    private void FinishSuspends()
    {
        while (_suspends.TryDequeue(out var deferral)) deferral.Complete();
    }

    private void OnResuming(object? sender, object e) => _player?.Resume(PagesWindow.IsAway);

    // ---- The keys

    /// <summary>App's key hook: true when the player acted on or swallowed the key.</summary>
    internal bool HandlePlayerKey(VirtualKey key, bool keyDown, bool firstDown) =>
        _player?.Key((int)key, keyDown, firstDown, ModifierHeld()) == true;

    private static bool ModifierHeld()
    {
        var window = Window.Current?.CoreWindow;
        if (window is null) return false;
        return Down(VirtualKey.Control) || Down(VirtualKey.Menu) || Down(VirtualKey.LeftWindows) || Down(VirtualKey.RightWindows);
        bool Down(VirtualKey key) => (window.GetKeyState(key) & CoreVirtualKeyStates.Down) != 0;
    }

    // ---- The sizes

    private SubtitlePanel SubtitleSize() =>
        new(SubtitleLayer.ActualWidth, SubtitleLayer.ActualHeight, SubtitleLayer.CompositionScaleX, SubtitleLayer.CompositionScaleY);

    private void ResizeSubtitles() => _player?.ResizeSubtitles(SubtitleSize());

    PlayerPageFacts IPlayerPage.Facts()
    {
        var flags = PlayerPageFlags.None;
        if (ConnectionSpeedService.DeviceOffline) flags |= PlayerPageFlags.Offline;
        if (_motion.AnimationsEnabled) flags |= PlayerPageFlags.Animations;
        if (_controls is { FocusState: not FocusState.Unfocused }) flags |= PlayerPageFlags.HostFocused;
        return new() { DaySeconds = DateTime.Now.TimeOfDay.TotalSeconds, Flags = flags };
    }

    // ---- The log

    private static void WriteLines(string[] lines)
    {
#if DEBUG_SERVER
        Log.Lines(lines);
#else
        foreach (var line in lines) Log.Info(line);
#endif
    }

    void IPlayerPage.Failed(string what, Exception ex) => LogFailure(what, ex);

    private static void LogFailure(string operation, Exception ex) =>
        Log.Info($"player: {operation} type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}");
}
