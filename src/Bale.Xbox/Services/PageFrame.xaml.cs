using System.Numerics;
using Bale.Core.Browse;
using Bale.Xbox.Views;
using Windows.UI.Composition;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Animation;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox.Services;

/// <summary>
/// A normal Frame journal with two presentation slots, so both pages remain rendered during a fade.
/// Full-page navigation fades the entire shell; its nested frame fades only the tab content.
/// </summary>
public sealed partial class PageFrame : Frame
{
    // The spec's page transition (behavior-spec TM-6). The curve is FastOutSlowInEasing, CubicBezierEasing(0.4, 0, 0.2, 1).
    private static readonly TimeSpan Fade = TimeSpan.FromMilliseconds(300);
    // How long a page that comes back may wait for its pictures before it fades in.
    private static readonly TimeSpan ReturningArtworkWait = TimeSpan.FromMilliseconds(500);
    private static int _activeTransitions;

    private Border? _current;
    private Border? _spare;
    private CancellationTokenSource? _preparing;
    private CompositionScopedBatch? _batch;
    private bool _blocksInput;
    private bool _wasHitTestVisible;
    private int _generation;
    private TaskCompletionSource<bool>? _transitionFinished;
    // The entries this frame has shown that hold something, until nothing brings them back.
    private readonly List<IDisposable> _entries = [];
#if DEBUG_SERVER
    // Re-entry ablation "fade" for the newest navigation (docs/ui-memory.md): cut to the returning shell once prepared.
    private bool _debugCut;
    // When navigation began, for shell/Detail return timing in navlog (docs/ui-memory.md).
    private long _debugNavigatingAt;
    private long _debugFadeStarted;
#endif

    internal Task WhenTransitionSettledAsync() => _transitionFinished?.Task ?? Task.CompletedTask;
    internal static Task WhenPageTransitionsSettleAsync(PageFrame? contentFrame)
    {
        var root = Window.Current?.Content as PageFrame;
        var rootTransition = root?.WhenTransitionSettledAsync() ?? Task.CompletedTask;
        return contentFrame is null || ReferenceEquals(contentFrame, root)
            ? rootTransition : Task.WhenAll(rootTransition, contentFrame.WhenTransitionSettledAsync());
    }

    /// <summary>Replaces a Rust page that could not open with its XAML destination.</summary>
    internal static async void FallbackFrom(Page page, Type destination, object? parameter)
    {
        if (page.Frame is not { } frame) return;
        try
        {
            // Let the Loaded handler and its navigation event finish before changing the journal.
            await page.Dispatcher.RunAsync(CoreDispatcherPriority.Low, () =>
            {
                if (!ReferenceEquals(frame.Content, page)) return;
                var failedIndex = frame.BackStack.Count;
                if (frame.Navigate(destination, parameter) && frame.BackStack.Count == failedIndex + 1
                    && frame.BackStack[failedIndex].SourcePageType == page.GetType())
                    frame.BackStack.RemoveAt(failedIndex);
            });
        }
        catch (Exception ex)
        {
            Log.Error("Rust page fallback", ex);
        }
    }

    internal void FinishForBackground() => FinishTransition();

    /// <summary>Root and nested transitions share an input gate; a held key must not push twice.</summary>
    internal static bool IsTransitioning => _activeTransitions > 0;

    public PageFrame()
    {
        InitializeComponent();
        // No UWP entrance/slide animation on top of the Compose-style fade.
        ContentTransitions = new TransitionCollection();
        Navigating += OnNavigating;
        Navigated += OnNavigated;
        Navigated += EndEntries;
#if DEBUG_SERVER
        DebugDetailOpenTiming.Shared.Completed ??= DebugServer.RecordDetailOpen;
#endif
        NavigationStopped += (_, _) => FinishTransition();
        NavigationFailed += (_, _) => FinishTransition();
        Unloaded += (_, _) => FinishTransition();
        GettingFocus += OnGettingFocus;
#if DEBUG_SERVER
        // Layout passes for the Home return breakdown. Every LayoutUpdated subscriber hears every pass: the root frame counts.
        LayoutUpdated += (_, _) =>
        {
            if (DebugHomeReturnTiming.Shared.IsActive && ReferenceEquals(Window.Current?.Content, this)) DebugHomeReturnTiming.Shared.RecordLayoutPass();
        };
#endif
    }

    protected override void OnApplyTemplate()
    {
        FinishTransition();
        if (_current is not null)
        {
            _current.Child = null;
        }

        base.OnApplyTemplate();
        // Slots are Borders: under Native AOT a template's ContentPresenter comes back as a plain
        // FrameworkElement (see Rail.cs), so it can't be cast to set its content.
        var first = GetTemplateChild("FirstPresenter");
        var second = GetTemplateChild("SecondPresenter");
        if (first is not Border firstSlot || second is not Border secondSlot)
        {
            Log.Info($"PageFrame: no fade slots ({first?.GetType().FullName ?? "null"}, {second?.GetType().FullName ?? "null"})");
            _current = null;
            _spare = null;
            return;
        }

        _current = firstSlot;
        _spare = secondSlot;
        _current.Child = Content as UIElement;
        SetOpacity(_current, 1);
        SetOpacity(_spare, 0);
    }

    private void OnNavigating(object sender, NavigatingCancelEventArgs e)
    {
        // Programmatic redirects (notably session expiry) must not be dropped by the input gate.
        // Finish the old fade before starting their replacement; stale preparation is canceled.
        FinishTransition();
#if DEBUG_SERVER
        _debugNavigatingAt = Environment.TickCount64;
        if (!e.Cancel)
        {
            var page = e.Parameter switch
            {
                RustAppEntry { Kind: RustAppEntry.HomeKind } => "Home",
                RustAppEntry { Kind: RustAppEntry.ForYouKind } => "ForYou",
                RustAppEntry { Kind: RustAppEntry.RecommendedKind } => "LibraryLanding",
                _ => e.SourcePageType?.Name ?? "Unknown",
            };
            DebugArtworkLoads.Begin($"{page}/{e.NavigationMode}");
        }
        // Home return breakdown (docs/ui-memory.md, "Virtualized Home return"): the root frame's Back to the shell only;
        // the shell's own content frame navigates during some returns and must not cancel it.
        if (ReferenceEquals(Window.Current?.Content, this))
        {
            if (e.NavigationMode == NavigationMode.Back && e.SourcePageType == typeof(ShellPage)) DebugHomeReturnTiming.Shared.Begin();
            else DebugHomeReturnTiming.Shared.Cancel();
            // DetailOpen breakdown: a new Detail from here to its first screen; any other navigation ends an unfinished one.
            DebugDetailOpenTiming.Shared.Abandon();
            if (e.NavigationMode == NavigationMode.New && e.Parameter is RustAppEntry { Title: not null }) DebugDetailOpenTiming.Shared.Begin();
        }
#endif
        if (!e.Cancel && _current?.Child is not null)
        {
            _blocksInput = true;
            _transitionFinished = new(TaskCreationOptions.RunContinuationsAsynchronously);
            _activeTransitions++;
            _wasHitTestVisible = IsHitTestVisible;
            IsHitTestVisible = false;
        }
    }

    private void OnNavigated(object sender, NavigationEventArgs e)
    {
        if (!ReferenceEquals(e.Content, Content))
        {
            return;
        }

#if DEBUG_SERVER
        DebugServer.RecordNavigation(e);
        DebugUiMemory.State.Track(e.Content, e.Content switch
        {
            RustAppPage { ShowsTitle: true } => DebugUiObjectKind.DetailPage,
            ShellPage => DebugUiObjectKind.ShellPage,
            RustAppPage when e.Parameter is RustAppEntry { IsLanding: true } => DebugUiObjectKind.LandingPage,
            _ => DebugUiObjectKind.Page,
        });
#endif
        if (ReferenceEquals(Window.Current?.Content, this)) Bale.Xbox.Controls.BackBar.Install(this, e.Content, e.Parameter);
        UiResidency.NavigationChanged(this, e.Content);
        ApplyTemplate();
        if (ReferenceEquals(Window.Current?.Content, this)) Background ??= LayoutV2.Surface;
        if (_current is null || _spare is null || ReferenceEquals(_current.Child, e.Content))
        {
            // The initial destination has no outgoing page, as with a NavHost's start destination.
            FinishTransition();
            return;
        }

        var incoming = _spare;
        _spare = _current;
        _current = incoming;
        SetOpacity(incoming, 0);
        Canvas.SetZIndex(incoming, 1);
        Canvas.SetZIndex(_spare, 0);
#if DEBUG_SERVER
        // Re-entry ablations for the cached shell coming back (docs/ui-memory.md): "overlap" unloads the outgoing page
        // before the shell enters, so the two are never in the tree together; "fade" cuts instead of the page fade.
        var reentry = e.Content is ShellPage shell && shell.DebugNoteNavigation(e.NavigationMode);
        if (reentry && !DebugReentry.Switches.Enabled("overlap")) _spare.Child = null;
        _debugCut = reentry && !DebugReentry.Switches.Enabled("fade");
#endif
        incoming.Child = e.Content as UIElement;
        // Settings v2 is an opaque screen. A crossfade would show the outgoing page through it.
        if (e.Content is SettingsPage)
        {
            FinishTransition();
            return;
        }

        _preparing = new CancellationTokenSource();
        _ = PrepareFadeAsync((FrameworkElement)e.Content, e.NavigationMode == NavigationMode.Back,
            _generation, _preparing.Token);
    }

    /// <summary>
    /// The one place that ends an entry, whether Back left it or a page cleared the journal: those that clear it do so right
    /// after they navigate, so its entries end at the next navigation. A frame that is dropped whole leaves its own to the
    /// finalizers.
    /// </summary>
    private void EndEntries(object sender, NavigationEventArgs e)
    {
        if (!ReferenceEquals(e.Content, Content)) return;
        try
        {
            if (e.Parameter is IDisposable shown && !_entries.Contains(shown)) _entries.Add(shown);
            var backStack = BackStack.Select(page => page.Parameter).ToArray();
            foreach (var ended in PageEntries.Ended(_entries, e.Parameter, backStack, Session.ProfileSwitchEntries))
            {
                _entries.Remove(ended);
                ended.Dispose();
            }
        }
        catch (Exception ex)
        {
            Log.Error("Page entries", ex);
        }
    }

    private async Task PrepareFadeAsync(FrameworkElement page, bool restoreFocus, int generation, CancellationToken cancellation)
    {
        try
        {
            await WhenLoadedAsync(page, cancellation);
#if DEBUG_SERVER
            // The Home return breakdown's phases (docs/ui-memory.md); no-ops unless a root Back to the shell is timed.
            var timing = restoreFocus && page is ShellPage ? DebugHomeReturnTiming.Shared : null;
            timing?.MarkLoaded();
#endif
            // Let Windows make its initial focus pick before restoring the remembered card. Nothing
            // in the incoming page is visible yet, including focus rings and focus-driven scrolling.
#if DEBUG_SERVER
            if (page is RustAppPage { ShowsTitle: true }) DebugDetailOpenTiming.Shared.At("frameLoaded");
#endif
            await Dispatcher.RunAsync(CoreDispatcherPriority.Low, () =>
            {
                if (cancellation.IsCancellationRequested) return;
#if DEBUG_SERVER
                if (page is RustAppPage { ShowsTitle: true }) DebugDetailOpenTiming.Shared.At("prepare");
                timing?.MarkPrepareStart();
                var layout = DebugHomeReturnTiming.Shared.Now();
#endif
                UpdateLayout();
#if DEBUG_SERVER
                timing?.RecordLayoutCall(layout);
#endif
                if (restoreFocus && page is IRestoresFocus restores) restores.RestoreFocus();
#if DEBUG_SERVER
                layout = DebugHomeReturnTiming.Shared.Now();
#endif
                UpdateLayout();
#if DEBUG_SERVER
                timing?.RecordLayoutCall(layout);
                timing?.MarkPrepareEnd();
#endif
            });
            await FocusRetry.WhenSettledAsync(page, cancellation);
            var drawn = page is ShellPage { ContentPage: var content } ? content : page;
            if (restoreFocus && drawn is IRustSurface && RustUi.Current is { } returning)
            {
                // Keep the incoming slot hidden during local decodes. WantPictures runs at normal priority and disk hits answer synchronously.
                var pending = false;
                await Dispatcher.RunAsync(CoreDispatcherPriority.Low, () => pending = returning.ArtworkPending);
                var started = Environment.TickCount64;
                while (pending && Environment.TickCount64 - started < ReturningArtworkWait.TotalMilliseconds)
                {
                    await Task.Delay(16, cancellation);
                    pending = returning.ArtworkPending;
                }
            }
            cancellation.ThrowIfCancellationRequested();
#if DEBUG_SERVER
            if (page is RustAppPage { ShowsTitle: true } && generation == _generation)
            {
                DebugDetailOpenTiming.Shared.At("fadeStart");
                _debugFadeStarted = DebugDetailOpenTiming.Shared.Now();
            }
            // Back until the returning shell is ready to fade in, cached or built anew ("shell-cache", docs/ui-memory.md).
            if (generation == _generation && restoreFocus && page is ShellPage shell)
                DebugServer.RecordShellReturn(fresh: !shell.DebugIsReentry, Environment.TickCount64 - _debugNavigatingAt);
            if (generation == _generation && restoreFocus && page is RustAppPage { ShowsTitle: true })
                DebugServer.RecordDetailReturn(Environment.TickCount64 - _debugNavigatingAt);
            if (generation == _generation && _debugCut)
            {
                FinishTransition();
                return;
            }
#endif
            if (generation == _generation) StartFade();
        }
        catch (OperationCanceledException) when (cancellation.IsCancellationRequested)
        {
            // A redirect, failed navigation or unloaded frame already retired this transition.
        }
        catch (Exception ex)
        {
            Log.Error("Page fade", ex);
            if (generation == _generation) FinishTransition();
        }
    }

    private static async Task WhenLoadedAsync(FrameworkElement page, CancellationToken cancellation)
    {
        if (page.IsLoaded) return;
        var loaded = new TaskCompletionSource<bool>();
        void OnLoaded(object sender, RoutedEventArgs args) => loaded.TrySetResult(true);
        page.Loaded += OnLoaded;
        try
        {
            await loaded.Task.WaitAsync(cancellation);
        }
        finally
        {
            page.Loaded -= OnLoaded;
        }
    }

    private void StartFade()
    {
        if (_current is null || _spare is null) return;
        var incoming = ElementCompositionPreview.GetElementVisual(_current);
        var outgoing = ElementCompositionPreview.GetElementVisual(_spare);
        var compositor = incoming.Compositor;
        using var easing = compositor.CreateCubicBezierEasingFunction(new Vector2(0.4f, 0), new Vector2(0.2f, 1));
        using var enter = compositor.CreateScalarKeyFrameAnimation();
        enter.InsertKeyFrame(0, 0);
        enter.InsertKeyFrame(1, 1, easing);
        var duration = Fade;
        enter.Duration = duration;
        using var exit = compositor.CreateScalarKeyFrameAnimation();
        exit.InsertKeyFrame(0, 1);
        exit.InsertKeyFrame(1, 0, easing);
        exit.Duration = duration;

        var generation = _generation;
        _batch = compositor.CreateScopedBatch(CompositionBatchTypes.Animation);
        _batch.Completed += (_, _) =>
        {
            if (generation == _generation) FinishTransition();
        };
        incoming.StartAnimation(nameof(Visual.Opacity), enter);
        outgoing.StartAnimation(nameof(Visual.Opacity), exit);
        _batch.End();
    }

    private void FinishTransition()
    {
        _generation++;
        _preparing?.Cancel();
        _preparing?.Dispose();
        _preparing = null;
        _batch?.Dispose();
        _batch = null;
        if (_current is not null) SetOpacity(_current, 1);
        if (_spare is not null)
        {
            SetOpacity(_spare, 0);
            _spare.Child = null;
        }

        if (_blocksInput)
        {
            _blocksInput = false;
            _activeTransitions--;
            IsHitTestVisible = _wasHitTestVisible;
        }
        _transitionFinished?.TrySetResult(true);
        _transitionFinished = null;
#if DEBUG_SERVER
        if (_current?.Child is RustAppPage { ShowsTitle: true })
        {
            if (_debugFadeStarted != 0) DebugDetailOpenTiming.Shared.Span("fade", _debugFadeStarted);
            _debugFadeStarted = 0;
            DebugDetailOpenTiming.Shared.MarkTransition();
        }
#endif
    }

    private static void SetOpacity(UIElement element, float opacity)
    {
        var visual = ElementCompositionPreview.GetElementVisual(element);
        visual.StopAnimation(nameof(Visual.Opacity));
        visual.Opacity = opacity;
    }

    private void OnGettingFocus(UIElement sender, GettingFocusEventArgs args)
    {
        try
        {
            // The outgoing page remains loaded for artwork, but must never regain focus or replace
            // the incoming page's remembered card while its layout/focus retries are settling.
            for (var node = args.NewFocusedElement; node is not null; node = VisualTreeHelper.GetParent(node))
            {
                if (ReferenceEquals(node, _spare))
                {
                    args.Cancel = true;
                    return;
                }
            }
        }
        catch (Exception ex)
        {
            Log.Error("Page fade focus", ex);
        }
    }
}
