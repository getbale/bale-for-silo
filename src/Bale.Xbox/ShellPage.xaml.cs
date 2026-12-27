using System.Globalization;
using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.System;
using Windows.UI.Composition;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>
/// The XAML side of the shell: the frame with the page that the viewer chose, and over it the place where Rust draws the top bar,
/// its menus and the offline pill. What they show, read and do is native/bale-app/src/shell's; this page gives them their place,
/// keys, focus and Narrator, and does what they ask for (ShellPage.Requests.cs). The Frame keeps this page for good: a viewer who
/// comes in gets another shell on it, and Back from a page over it finds the same one.
/// </summary>
public sealed partial class ShellPage : Page, IBackHandler, IRestoresFocus
{
    private readonly RustPageFailure _failure;
    private AppPage? _shell;
    /// <summary>Whose shell it is.</summary>
    private SiloClient? _client;
    private string? _profile;
    private RustUi? _rust;
    private ContainerVisual? _container;

    public ShellPage()
    {
        InitializeComponent();
        Background = null;
        var tokens = LayoutV2.Tokens;
        RustShellFocus.Margin = new Thickness(tokens.ContentLeft, tokens.SafeTop, tokens.Platform.Width - tokens.ContentRight, 0);
        RustShellFocus.Height = tokens.TopBarHeight;
        _failure = new RustPageFailure(Root, RustShellFocus, Open);
        Loaded += (_, _) => Open();
        Unloaded += (_, _) =>
        {
            // It can be back already.
            if (!IsLoaded) Close();
        };
        RustHost.SizeChanged += (_, e) =>
        {
            _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
            // It had no size yet when it was loaded.
            if (!_failure.IsShown) Open();
        };
        RustShellFocus.KeyDown += OnBarKey;
        RustShellFocus.GotFocus += (_, _) => TellFocus();
        RustShellFocus.LostFocus += (_, _) => LeaveBar();
        ContentFrame.Navigated += (_, _) => _shell?.Tell("page_shown");
    }

    /// <summary>The shell on screen; null while something covers it.</summary>
    internal static ShellPage? Current { get; private set; }

    internal Page? ContentPage => ContentFrame.Content as Page;

    /// <summary>Where the page on screen shows what lies over the shell's bar too.</summary>
    internal Panel PageOverlay => PageOverlayHost;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    // ---- On and off the screen

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
#if DEBUG_SERVER
        if (DebugNoteNavigation(e.NavigationMode)) DebugUiMemory.State.Count(DebugUiCounter.ShellReturn);
#endif
        Log.Info("Shell: navigated to " + (e.Parameter as string ?? ""));
        Current = this;
        // Recovery runs after the saved login and acting profile have both been restored.
        _ = PlaybackSessions.ReplayAsync();
        // A sign-in (the shell opening for a profile) reads the connection speed; a due test follows.
        ConnectionSpeedService.Start();
        ConnectionSpeedService.Check("sign-in");
        // Once more on screen, though it may not have left the tree: it starts its visit anew.
        Close();
        if (e.NavigationMode != NavigationMode.Back || _shell is null) MakeShell();
        if (IsLoaded) Open();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        _shell?.Tell("left");
        OverlayLayer.LeaveQuestion(this);
        if (Current == this) Current = null;
    }

    /// <summary>For the profile that is open now.</summary>
    private void MakeShell()
    {
        _shell?.Dispose();
        _shell = null;
#if DEBUG_SERVER
        _debugRoot = null;
#endif
        if (Session.Client is not { } client) return;
        _client = client;
        _profile = client.ProfileId;
        _shell = client.CreateShell(Session.ProfileName ?? client.Account?.Username ?? "?",
            AppSettings.Servers.Active?.DisplayName ?? client.Server.Host, Session.ProfileAvatar);
    }

    private void Open()
    {
        if (_rust is { IsOpen: false }) Close();
        if (_rust is not null || _shell is not { } shell || _client is not { } client || !IsLoaded
            || RustHost.ActualWidth < 1 || RustHost.ActualHeight < 1) return;
        var compositor = Window.Current.Compositor;
        var container = compositor.CreateContainerVisual();
        var attach = AppPage.Attach(IsForViewer, RustUi.AccentTextArgb(), ProfileAccent.Mark, NumberFormatInfo.CurrentInfo,
            DateOnly.FromDateTime(DateTime.Today), viewer: client.RequestsViewer);
        _rust = RustUi.OpenShell(shell, attach, compositor, container, (float)RustHost.ActualWidth, (float)RustHost.ActualHeight, PixelScale, OnRequest);
        if (_rust is null)
        {
            container.Dispose();
            _failure.Show();
            return;
        }
        _failure.Hide();
        _container = container;
        ElementCompositionPreview.SetElementChildVisual(RustHost, container);
        AppSession.Heard += OnSessionNews;
        Application.Current.Suspending += OnSuspending;
        Application.Current.Resuming += OnResuming;
        if (BarHasFocus) TellFocus();
    }

    private void Close()
    {
        if (_rust is null) return;
        AppSession.Heard -= OnSessionNews;
        Application.Current.Suspending -= OnSuspending;
        Application.Current.Resuming -= OnResuming;
        ElementCompositionPreview.SetElementChildVisual(RustHost, null);
        _rust.Dispose();
        _rust = null;
        _container?.Dispose();
        _container = null;
        RustShellFocus.Release();
    }

    private void OnSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnResuming(object? sender, object e) => _rust?.Resume();

    /// <summary>Bale is in the foreground again.</summary>
    internal static void OnForeground() => Current?._shell?.Tell("foreground");

    private async void OnSessionNews(AppNews news)
    {
        if (news != AppNews.Reachability) return;
        try
        {
            await Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
                _shell?.Tell("reachability", json => json.WriteBoolean("is_offline", AppSession.IsServerUnreachable)));
        }
        catch (Exception ex)
        {
            Log.Error("Offline indicator", ex);
        }
    }

    // ---- Keys and focus

    /// <summary>The bar and its menus take the keys themselves.</summary>
    internal bool OwnsKeys(object? source) => ReferenceEquals(source, RustShellFocus);

    private bool BarHasFocus => ReferenceEquals(FocusManager.GetFocusedElement(), RustShellFocus);

    // Both events come after the change: what counts is where focus is by now.
    private void TellFocus() => _rust?.SetFocused(BarHasFocus);

    private void LeaveBar()
    {
        TellFocus();
        if (BarHasFocus) return;
        RustShellFocus.Release();
#if DEBUG_SERVER
        DebugNavigationHistory.Shared.Add("focus", $"shell left to {(FocusManager.GetFocusedElement() as FrameworkElement)?.GetType().Name ?? "nothing"}");
#endif
    }

    private void OnBarKey(object sender, KeyRoutedEventArgs e)
    {
        // Back and Escape come by way of OnBack.
        var key = e.Key is VirtualKey.Space ? VirtualKey.Enter : e.Key;
        var isForBar = XamlFocusRouter.Direction(key) is not null
            || key is VirtualKey.Enter or VirtualKey.GamepadA or VirtualKey.GamepadMenu or VirtualKey.Application;
        if (!isForBar) return;
        e.Handled = true;
        _rust?.Key(key, down: true, e.KeyStatus.WasKeyDown);
    }

    public void RestoreFocus()
    {
        Open();
        if (!_failure.Focus()) _shell?.Tell("restore_focus");
    }

    /// <summary>The shell's bar takes the focus, wherever its own is now.</summary>
    private void FocusBar() => FocusRetry.Until(RustShellFocus,
        () => _rust is null || OverlayLayer.IsOpen || (RustShellFocus.Focus(FocusState.Programmatic) && BarHasFocus),
        // Else the shell would go on waiting for it.
        stopped: TellFocus);

    internal bool RoutesGridFocus => ContentFrame.Content is RustAppPage;

    /// <summary>Whether the page took the direction. The bar and its menus keep theirs.</summary>
    internal bool RouteGridFocus(DependencyObject? source, GridDirection direction) =>
        !OwnsKeys(source) && (ContentFrame.Content as RustAppPage)?.RouteFocus(source, direction) == true;

    /// <summary>The page under the bar has nothing above its first line.</summary>
    internal void TellLeftUp() => _shell?.Tell("left_up");

    /// <summary>For You, which is under the bar, has nothing to recommend.</summary>
    internal void TellNothingToRecommend(Page asking)
    {
        if (ReferenceEquals(ContentPage, asking)) _shell?.Tell("nothing_to_recommend");
    }

    /// <summary>An open menu closes first, then the page under the bar has its say, and then the way goes up and home.</summary>
    public bool OnBack()
    {
        if (_rust?.Back(isFirst: true, hasFocus: false) == true) return true;
        if (ContentPage is IBackHandler content && content.OnBack()) return true;
        return _rust?.Back(isFirst: false, ContentPage is RustAppPage { HasFocus: true }) == true;
    }

    /// <summary>What gives the bar its focus back after a question; null when it doesn't have it.</summary>
    internal Action? CaptureBarFocus() => BarHasFocus ? () => _shell?.Tell("stays") : null;
}
