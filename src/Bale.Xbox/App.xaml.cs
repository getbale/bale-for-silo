using Bale.Xbox.Services;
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
        Suspending += (_, e) => PagesWindow.OnSuspending(e.SuspendingOperation);
        Resuming += (_, _) => PagesWindow.OnResuming();
        EnteredBackground += (_, e) => PagesWindow.OnEnteredBackground(e);
        LeavingBackground += (_, _) => PagesWindow.OnLeftBackground();
    }

    internal bool IsInBackground => PagesWindow.IsAway;

    protected override void OnLaunched(LaunchActivatedEventArgs e)
    {
        Log.Info($"Launched {Windows.ApplicationModel.Package.Current.Id.Version.Build} on {Windows.System.Profile.AnalyticsInfo.VersionInfo.DeviceFamily}");
        _ = DeviceIdentity.SoftwareVideoSupported; // Logs the console's software video decision once per launch.
        if (Window.Current.Content is null)
        {
            Artwork.TrimInBackground();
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

            var root = PagesWindow.Create();
            Window.Current.Content = root;
            UiResidency.Attach(root);
            UiCollection.Start();
            Window.Current.VisibilityChanged += (_, args) => PagesWindow.OnVisible(args.Visible);
            root.PreviewKeyDown += OnPreviewKeyDown;
            root.PreviewKeyUp += OnPreviewKeyUp;
            root.AddHandler(UIElement.KeyDownEvent, new KeyEventHandler((_, args) => OnBackKey(args)), handledEventsToo: false);
            SystemNavigationManager.GetForCurrentView().BackRequested += (_, args) => OnBackRequested(args);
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

        PagesWindow.Start();

        Window.Current.Activate();
        PagesWindow.OnVisible(Window.Current.Visible);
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
        if (PagesWindow.DropsKey(IsBack(e.Key)))
            e.Handled = true;
        else if (PagesWindow.IsForLayer(e.OriginalSource))
            OverlayLayer.OnKey(e, isDown: true);
        else if (PagesWindow.Player is { } transport && transport.HandlePlayerKey(PlayerTransportKey(e), keyDown: true, firstDown: !e.KeyStatus.WasKeyDown))
            e.Handled = true;
        else if (e.Key is VirtualKey.GamepadLeftShoulder or VirtualKey.GamepadRightShoulder && PagesWindow.TakesShoulders(e.OriginalSource)) { }
        else if (e.Key is VirtualKey.GamepadLeftShoulder or VirtualKey.GamepadRightShoulder
            or VirtualKey.GamepadLeftTrigger or VirtualKey.GamepadRightTrigger
            or VirtualKey.PageUp or VirtualKey.PageDown)
            e.Handled = true;
#if DEBUG_SERVER
        else if (PagesWindow.Player is { } player && e.Key is VirtualKey.GamepadView or VirtualKey.I)
        {
            // Consume on the tunnelling pass so View/I cannot also activate a player control.
            e.Handled = true;
            if (!e.KeyStatus.WasKeyDown) player.ToggleDebugStats();
        }
        else if (PagesWindow.Player is { } scroller && scroller.ScrollDebugStats(e.Key))
            e.Handled = true;
#endif
    }

    private static void OnPreviewKeyUp(object sender, KeyRoutedEventArgs e)
    {
        // A Select released after navigation must not activate the incoming page's first control.
        if (PagesWindow.DropsKey(IsBack(e.Key))) e.Handled = true;
        else if (PagesWindow.IsForLayer(e.OriginalSource)) OverlayLayer.OnKey(e, isDown: false);
        else if (PagesWindow.Player is { } transport && transport.HandlePlayerKey(PlayerTransportKey(e), keyDown: false, firstDown: false))
            e.Handled = true;
#if DEBUG_SERVER
        else if (PagesWindow.Player is not null && e.Key is VirtualKey.GamepadView or VirtualKey.I)
            e.Handled = true;
#endif
    }

    // XAML can map controller Select to Space. Keep the original Select distinct from keyboard Space.
    private static VirtualKey PlayerTransportKey(KeyRoutedEventArgs e) =>
        e.OriginalKey is VirtualKey.GamepadA or VirtualKey.NavigationAccept ? VirtualKey.GamepadA : e.Key;

    /// <summary>Routes system Back through the same policy as keyboard Escape and Backspace.</summary>
    private static void OnBackRequested(BackRequestedEventArgs args)
    {
        // Names the source of an unexpected stop (a remote, HDMI-CEC or a controller).
        Log.Info("back: system");
#if DEBUG_SERVER
        DebugNavigationHistory.Shared.Add("back", "system page=" + PagesWindow.DebugScreenName);
#endif
        // Unhandled, the system would close the app at its root: ask first (BK-1 item 5).
        args.Handled = PagesWindow.GoBack();
    }

    /// <summary>Escape follows Back everywhere; Backspace does so only outside text fields.</summary>
    private static void OnBackKey(KeyRoutedEventArgs args)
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

            if (args.KeyStatus.WasKeyDown && PagesWindow.IgnoresHeldBack)
            {
                args.Handled = true;
                return;
            }
            Log.Info($"back: key={args.Key} original={args.OriginalKey}");
#if DEBUG_SERVER
            DebugNavigationHistory.Shared.Add("back", $"key {args.OriginalKey} page={PagesWindow.DebugScreenName}");
#endif
            args.Handled = PagesWindow.GoBack();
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
}
