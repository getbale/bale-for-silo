using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Core.Playback;
using Bale.Core.Browse;
using Windows.ApplicationModel;
using Windows.ApplicationModel.Activation;
using Windows.System;
using Windows.UI.Core;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

public sealed partial class App : Application
{
    public App()
    {
        InitializeComponent();
        // Before any client exists: the last buffering-quality mode seen per profile stands in until the first read.
        Bale.Core.Settings.PlaybackSettingsFeed.DefaultMemory = new Services.LocalSettingsMemory();

        // Controller-first: the cursor only appears if a page explicitly asks for it.
        RequiresPointerMode = ApplicationRequiresPointerMode.WhenRequested;
        UnhandledException += (_, e) =>
        {
            // e.Message carries XAML's own error text, often more specific than the exception's.
            Log.Error($"Unhandled ({e.Message})", e.Exception);
        };
        DebugSettings.BindingFailed += (_, e) => Log.Info($"XAML binding failed: {e.Message}");
        Suspending += OnSuspending;
        Resuming += async (_, _) =>
        {
            // Resuming may be raised away from the UI thread, before LeavingBackground. Do
            // not restore artwork into an app that has resumed but is still off screen.
            if (_uiDispatcher is { } dispatcher)
                await dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
                {
                    Session.SetForeground(Window.Current?.Visible == true);
                    if (Window.Current?.Visible == true)
                    {
                        _inBackground = false;
                        UiResidency.Resume();
                    }
                });
        };
        EnteredBackground += OnEnteredBackground;
        LeavingBackground += async (_, _) =>
        {
            _inBackground = false;
            UiResidency.Resume();
            ConnectionSpeedService.Check("foreground");
            // The console's audio settings may have changed meanwhile.
            DolbyOutputProbe.Refresh();
            ShellPage.OnForeground();
            if (Window.Current?.Content is Frame { Content: PlayerPage player })
                await player.RestoreAfterBackgroundAsync();
        };
    }

    private bool _inBackground;
    private CoreDispatcher? _uiDispatcher;
    internal bool IsInBackground => _inBackground;

    private async void OnEnteredBackground(object sender, EnteredBackgroundEventArgs e)
    {
        // No speed test runs in the background; a running one measured nothing.
        ConnectionSpeedService.CancelTest();
        var deferral = e.GetDeferral();
        _inBackground = true;
        Session.SetForeground(false);
        try { await ReleaseBackgroundResourcesAsync("background"); }
        catch (Exception ex) { Log.Info($"background cleanup hr=0x{unchecked((uint)ex.HResult):X8}"); }
        finally { deferral.Complete(); }
    }

    private async void OnSuspending(object sender, SuspendingEventArgs e)
    {
        var deferral = e.SuspendingOperation.GetDeferral();
        _inBackground = true;
        Session.SetForeground(false);
        try { await ReleaseBackgroundResourcesAsync("suspend", e.SuspendingOperation.Deadline); }
        catch (Exception ex) { Log.Info($"suspend cleanup hr=0x{unchecked((uint)ex.HResult):X8}"); }
        finally { deferral.Complete(); }
    }

    private async Task ReleaseBackgroundResourcesAsync(string reason, DateTimeOffset? deadline = null)
    {
        // Close the UI gate synchronously, before player shutdown can yield. Downloads/decode
        // callbacks must not refill a cached page while the app is waiting for media Close.
        UiResidency.Release();
        var generation = UiResidency.Generation;
        if (Window.Current?.Content is Frame { Content: PlayerPage player })
            await player.SuspendPlaybackAsync();
        // Windows may end the app without another word.
        await Task.Run(FilmServers.Save);
        // A quick return can race asynchronous shutdown. Never trim the resumed foreground UI.
        if (!_inBackground || generation != UiResidency.Generation) return;
        _ = PlaybackMemoryRelease.Shared.Schedule();
        var wait = UiResidencyState.CollectionWait(deadline, DateTimeOffset.UtcNow, PlaybackMemoryRelease.StartWaitLimit);
        await PlaybackMemoryRelease.Shared.WaitAsync(wait);
        if (_inBackground && generation == UiResidency.Generation) PlaybackResources.ReleaseIdle(reason);
    }

    protected override void OnLaunched(LaunchActivatedEventArgs e)
    {
        Log.Info($"Launched {Windows.ApplicationModel.Package.Current.Id.Version.Build} on {Windows.System.Profile.AnalyticsInfo.VersionInfo.DeviceFamily}");
        _ = DeviceIdentity.SoftwareVideoSupported; // Logs the console's software video decision once per launch.
        if (Window.Current.Content is not Frame frame)
        {
            Artwork.TrimInBackground();
            FilmNetwork.Start();
            if (DeviceIdentity.IsXbox)
            {
                // Draw edge to edge so artwork reaches the TV's edges; pages keep text inside the safe area themselves.
                ApplicationView.GetForCurrentView().SetDesiredBoundsMode(ApplicationViewBoundsMode.UseCoreWindow);
            }
            // After App.xaml loads and before the first page opens; accessing Resources in App() throws E_UNEXPECTED.
            RailSlotTokens.Apply(() => Resources);
#if DEBUG_SERVER
            DebugLayoutPreview.ApplySaved(() => Resources);
#endif

            // Inter for everything under the root frame (literal path: resources can't be read from code under AOT).
            frame = new PageFrame { FontFamily = new Windows.UI.Xaml.Media.FontFamily("ms-appx:///Assets/Fonts/InterVariable.ttf#Inter Variable") };
            // Arrow keys move focus like the d-pad everywhere; without root keyboard XY navigation,
            // panels that enable it (top bar, chips, detail actions) trap arrows inside them.
            frame.XYFocusKeyboardNavigation = XYFocusKeyboardNavigationMode.Enabled;
            Window.Current.Content = frame;
            _uiDispatcher = frame.Dispatcher;
            UiResidency.Attach(frame);
            UiCollection.Start();
            Window.Current.VisibilityChanged += (_, args) => Session.SetForeground(args.Visible);
            frame.PreviewKeyDown += OnPreviewKeyDown;
            frame.PreviewKeyUp += OnPreviewKeyUp;
            frame.AddHandler(UIElement.KeyDownEvent, new KeyEventHandler((_, args) => OnBackKey(frame, args)), handledEventsToo: false);
            SystemNavigationManager.GetForCurrentView().BackRequested += (_, args) => OnBackRequested(frame, args);
        }

#if DEBUG_SERVER
        if (_debugServer is null)
        {
            // Capture FFmpeg's fixed lines from launch, so a Detail-page rav1g prewarm logs before any player opens.
            FfmpegLogging.Configure();
            _debugServer = new DebugServer();
            _ = StartDebugServerAsync(_debugServer);
        }
#endif

        Session.Attach(frame);
        if (frame.Content is null)
        {
            // The sign-in page only when a sign-in is needed: opened just to move on, it would show for a moment.
            if (!MainPage.TryOpenSaved(frame)) frame.Navigate(typeof(MainPage), e.Arguments);
        }

        Window.Current.Activate();
        Session.SetForeground(Window.Current.Visible);
        // The HDMI modes belong to the view, so read them once the window is active.
        PlaybackClaims.RefreshVersionMatch();
        DolbyOutputProbe.Start();
    }

#if DEBUG_SERVER
    private DebugServer? _debugServer;

    private static async Task StartDebugServerAsync(DebugServer server)
    {
        try
        {
            await server.StartAsync();
        }
        catch (Exception ex)
        {
            Log.Error("Debug server start", ex);
        }
    }
#endif

    /// <summary>
    /// While one page fades into another, keys go nowhere: one held or let go then was meant for the page before. Only Back
    /// reaches a player that fades in. Its film starts meanwhile, and would come although the viewer has turned away.
    /// </summary>
    private static bool DropsInput(object sender, VirtualKey key) =>
        PageFrame.IsTransitioning && !(IsBack(key) && sender is Frame { Content: PlayerPage });

    /// <summary>The controller's B, a remote's Back, and Escape and Backspace.</summary>
    private static bool IsBack(VirtualKey key) => key is VirtualKey.GamepadB or VirtualKey.NavigationCancel or VirtualKey.GoBack
        or VirtualKey.Escape or VirtualKey.Back;

    /// <summary>
    /// Bumpers, triggers and Page Up/Down never page a ScrollViewer away from focus. The player maps
    /// its transport keys first (PlaybackRemoteKeys: play/pause, stop, skips).
    /// Escape waits for OnBackKey on the bubbling pass so dialogs and text controls get first refusal.
    /// </summary>
    private static void OnPreviewKeyDown(object sender, KeyRoutedEventArgs e)
    {
        UiCollection.NoteInput();
        if (DropsInput(sender, e.Key))
            e.Handled = true;
        else if (sender is Frame { Content: PlayerPage transport } && transport.HandlePlayerKey(PlayerTransportKey(e), keyDown: true, firstDown: !e.KeyStatus.WasKeyDown))
            e.Handled = true;
        else if (sender is Frame { Content: ShellPage calendarShell }
            && e.Key is VirtualKey.GamepadLeftShoulder or VirtualKey.GamepadRightShoulder
            && calendarShell.RouteCalendarShoulder(e.Key == VirtualKey.GamepadLeftShoulder ? -1 : 1))
            e.Handled = true;
        else if (e.Key is VirtualKey.GamepadLeftShoulder or VirtualKey.GamepadRightShoulder
            or VirtualKey.GamepadLeftTrigger or VirtualKey.GamepadRightTrigger
            or VirtualKey.PageUp or VirtualKey.PageDown)
            e.Handled = true;
        // The Rust dialog and Rust menu panel take their own directions; the routers would move focus to unseen buttons.
        else if (RustDialog.OwnsKeys(e.OriginalSource)) { }
        else if (RustPanel.OwnsKeys(e.OriginalSource)) { }
        // The Rust bar's model (rust-shell) takes the bar's keys on its host.
        else if (ShellPage.Current?.RustShellOwnsKeys(e.OriginalSource) == true) { }
        else if (sender is Frame frame && (BackBar.TryDirection(frame, e) || XamlFocusRouter.TryDirection(frame, e)))
            e.Handled = true;
#if DEBUG_SERVER
        else if (sender is Frame { Content: PlayerPage player } && e.Key is VirtualKey.GamepadView or VirtualKey.I)
        {
            // Consume on the tunnelling pass so View/I cannot also activate a player control.
            e.Handled = true;
            if (!e.KeyStatus.WasKeyDown) player.ToggleDebugStats();
        }
        else if (sender is Frame { Content: PlayerPage scroller } && scroller.ScrollDebugStats(e.Key))
            e.Handled = true;
#endif
    }

    private static void OnPreviewKeyUp(object sender, KeyRoutedEventArgs e)
    {
        // A Select released after navigation must not activate the incoming page's first control.
        if (DropsInput(sender, e.Key)) e.Handled = true;
        else if (sender is Frame { Content: PlayerPage transport } && transport.HandlePlayerKey(PlayerTransportKey(e), keyDown: false, firstDown: false))
            e.Handled = true;
#if DEBUG_SERVER
        else if (sender is Frame { Content: PlayerPage } && e.Key is VirtualKey.GamepadView or VirtualKey.I)
            e.Handled = true;
#endif
    }

    // XAML can map controller Select to Space. Keep the original Select distinct from keyboard Space.
    private static VirtualKey PlayerTransportKey(KeyRoutedEventArgs e) =>
        e.OriginalKey is VirtualKey.GamepadA or VirtualKey.NavigationAccept ? VirtualKey.GamepadA : e.Key;

    /// <summary>Routes system Back through the same policy as keyboard Escape and Backspace.</summary>
    private static void OnBackRequested(Frame frame, BackRequestedEventArgs args)
    {
        // Names the source of an unexpected stop (a remote, HDMI-CEC or a controller).
        Log.Info("back: system");
#if DEBUG_SERVER
        DebugNavigationHistory.Shared.Add("back", $"system page={frame.Content?.GetType().Name}");
#endif
        // Unhandled, the system would close the app at its root: ask first (BK-1 item 5).
        args.Handled = GoBack(frame) || LeaveDialog.Request(frame);
    }

    /// <summary>Escape follows Back everywhere; Backspace does so only outside text fields.</summary>
    private static void OnBackKey(Frame frame, KeyRoutedEventArgs args)
    {
        try
        {
            // Android TV maps Escape to Back (MainTvActivity.kt). Wait for the bubbling pass,
            // not PreviewKeyDown, so a dialog or text control cannot also send its page back.
            if (args.Handled || args.Key is not (VirtualKey.Escape or VirtualKey.Back))
            {
                return;
            }

            if (args.Key == VirtualKey.Back && FocusManager.GetFocusedElement() is TextBox or PasswordBox or RichEditBox)
            {
                return;
            }

            if (args.KeyStatus.WasKeyDown && XamlFocusRouter.Applies(frame))
            {
                args.Handled = true;
                return;
            }
            Log.Info($"back: key={args.Key} original={args.OriginalKey}");
#if DEBUG_SERVER
            DebugNavigationHistory.Shared.Add("back", $"key {args.OriginalKey} page={frame.Content?.GetType().Name}");
#endif
            args.Handled = GoBack(frame) || LeaveDialog.Request(frame);
            if (args.Key == VirtualKey.Escape && !args.Handled)
            {
                // Unhandled system Back leaves the app at its root; Escape has no OS fallback.
                args.Handled = true;
                Application.Current.Exit();
            }
        }
        catch (Exception ex)
        {
            Log.Error("Back key", ex);
        }
    }

    /// <summary>Offers Back to the page before navigating, without returning to sign-in.</summary>
    internal static bool GoBack(Frame frame)
    {
        // Except for the player, as in DropsInput.
        if (PageFrame.IsTransitioning && frame.Content is not PlayerPage)
        {
            return true;
        }

        var route = XamlFocusRouter.TryBack(frame);
        if (route == FocusRouteKind.Exit) return false;
        if (route is not (null or FocusRouteKind.Pop)) return true;
        if (route is null)
        {
            if (RustCardMenuHost.CloseActive() || frame.Content is IBackHandler page && page.OnBack())
                return true;
        }

        // Never Back into sign-in: once signed in, Back from Home leaves the app (Skyline §7).
        if (!frame.CanGoBack || frame.BackStack[frame.BackStack.Count - 1].SourcePageType == typeof(MainPage))
        {
            return false;
        }

        frame.GoBack();
        return true;
    }
}
