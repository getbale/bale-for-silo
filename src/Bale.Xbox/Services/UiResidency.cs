using System.Diagnostics;
using System.Runtime.CompilerServices;
using Bale.Core.Playback;
using Windows.Foundation;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Imaging;
using Windows.UI.Xaml.Shapes;

namespace Bale.Xbox.Services;

/// <summary>
/// Drop decoded artwork. For retained trees, empty bitmaps stay bound so recycled rail containers,
/// focus and scroll memories keep their identity. PlaybackMenus separately drops heavy playback-covered trees. Only visible sources
/// are decoded again; a later layout/navigation/scroll reveals the rest through the same gate.
/// </summary>
internal static class UiResidency
{
    private static readonly UiResidencyState State = new(ex =>
        Log.Info($"ui resources: cleanup hr=0x{unchecked((uint)ex.HResult):X8}"));
    private static readonly ConditionalWeakTable<FrameworkElement, List<IUiResource>> Hosts = new();
    private static readonly ConditionalWeakTable<FrameworkElement, List<IUiResource>> SourceOwners = new();
    private static readonly ConditionalWeakTable<ScrollViewer, object> ScrollViewers = new();
    private static readonly List<WeakReference<FrameworkElement>> Pages = new();
    private static FrameworkElement? _root;
    private static bool _queued;
    private static bool _scanAgain;
    private static bool _waiting;
    private static long _motionEnds;
    private static long _settlesAt;
    private static long _scannedAt = -ScanGapMilliseconds;
    private const int SettleMilliseconds = 2000;
    private const int ScanGapMilliseconds = 3000;
    private static bool _hasReleased;
    private static string _description = "foreground releases=0 resumes=0";
#if DEBUG_SERVER
    private static long _artworkBytes = -1;
    internal static ulong? EstimatedArtworkBytes => Volatile.Read(ref _artworkBytes) is var bytes && bytes >= 0 ? (ulong)bytes : null;
#endif

    internal static bool IsSuppressed => State.IsSuppressed;
    internal static int Generation => State.Generation;

    internal static void Attach(FrameworkElement root)
    {
        if (_root is not null) _root.LayoutUpdated -= OnLayoutUpdated;
        _root = root;
        Artwork.WatchCardMemory(root.Dispatcher);
        root.LayoutUpdated += OnLayoutUpdated;
    }

    internal static void TrackPage(FrameworkElement page)
    {
        Pages.RemoveAll(reference => !reference.TryGetTarget(out _));
        if (!Pages.Any(reference => reference.TryGetTarget(out var old) && ReferenceEquals(old, page)))
            Pages.Add(new(page));
        QueueRevealed();
    }

    internal static void NavigationChanged(PageFrame frame, object content)
    {
        if (content is FrameworkElement page) TrackPage(page);
        if (ReferenceEquals(frame, _root))
        {
            Artwork.CardCachePlayback(content is PlayerPage);
            PlaybackMenus.NavigationChanged(content is PlayerPage);
            if (content is not PlayerPage) Resume(UiResidencyReason.Playback);
        }
    }

    internal static void Register(IUiResource resource)
    {
        State.Register(resource);
#if DEBUG_SERVER
        DebugUiMemory.State.Track(resource, DebugUiObjectKind.Resource, resource.Registration);
#endif
    }

    /// <summary>Terminal cleanup, only for an uncached page after its outgoing fade has unloaded it.</summary>
    internal static UiResourceCounts RetirePage(FrameworkElement page)
    {
        UiResourceCounts released = default;
        void Retire(DependencyObject node)
        {
            if (node is FrameworkElement host && Hosts.TryGetValue(host, out var resources))
            {
                foreach (var resource in resources.ToArray())
                {
                    try
                    {
                        released += resource.Release();
                        if (resource is IDisposable disposable) disposable.Dispose();
                    }
                    catch (Exception ex) { Log.Info($"ui resources: retire hr=0x{unchecked((uint)ex.HResult):X8}"); }
                }
                Hosts.Remove(host);
            }
            for (var i = 0; i < VisualTreeHelper.GetChildrenCount(node); i++) Retire(VisualTreeHelper.GetChild(node, i));
        }
        Retire(page);
        SourceOwners.Remove(page);
        Pages.RemoveAll(reference => !reference.TryGetTarget(out var target) || ReferenceEquals(target, page));
        UpdateDescription();
        return released;
    }

    internal static void Register(FrameworkElement host, IUiResource resource)
    {
        Hosts.GetOrCreateValue(host).Add(resource);
        Register(resource);
    }

    internal static void Forget(FrameworkElement host, IUiResource resource)
    {
        if (Hosts.TryGetValue(host, out var resources)) resources.Remove(resource);
    }

    internal static void EnterPlayback()
    {
        if (State.IsPlayback) return; // pause/retry/replan keep the same hidden-UI lifetime
        // Drop containers first, then rescan the retained trees for art recipes. Otherwise the
        // old SourceOwners lists themselves would keep the dropped cards' empty bitmaps alive.
        PlaybackMenus.TakeOver();
        Release(UiResidencyReason.Playback);
        _ = PlaybackMemoryRelease.Shared.Schedule();
    }

    internal static void Release(UiResidencyReason reason = UiResidencyReason.Background)
    {
        _hasReleased = true;
        // A start waits for the outgoing fade while holding the player's lifecycle lock. A
        // hidden compositor may stop completing animations: settle that fade now so suspend
        // shutdown can acquire the lock, rather than waiting on an offscreen animation forever.
        if (reason == UiResidencyReason.Background && _root is PageFrame frame) frame.FinishForBackground();
        // Discover XAML/package ImageBrushes as well as Artwork's registered model bitmaps. The
        // weak page list includes unloaded Frame cache pages and both PageFrame fade slots.
        if (_root is not null) CaptureSources(_root);
        foreach (var reference in Pages.ToArray())
            if (reference.TryGetTarget(out var page)) CaptureSources(page);
        VisitPopups(visibleOnly: false);
        var counts = State.Release(reason);
        var logos = Artwork.ReleaseMemoryCache();
        AmbientTint.ReleaseMemory();
        AccentGradient.ReleaseMemory();
        UpdateDescription();
        Log.Info($"ui resources: {(reason == UiResidencyReason.Playback ? "playback" : "suspend")} released {counts} logos={logos} samples_cancelled=true");
    }

    internal static void Resume(UiResidencyReason reason = UiResidencyReason.Background)
    {
        if (!State.Resume(reason)) return;
        // No navigation, UpdateLayout, focus or ItemsSource changes here. A low-priority pass
        // follows if LeavingBackground precedes the first loaded/measured foreground layout.
        RestoreVisible();
        Log.Info($"ui resources: {(reason == UiResidencyReason.Playback ? "playback-return" : "resume")} restored {State.Restored} (visible; remaining lazy)");
        QueueRevealed();
    }

    private static void OnLayoutUpdated(object? sender, object args)
    {
        // Until something has been released there is nothing to restore.
        if (_hasReleased) QueueSparingly();
    }

    private static void OnViewChanged(object? sender, ScrollViewerViewChangedEventArgs args) => QueueRevealed();

#if DEBUG_SERVER
    internal static void ArtworkChanged() => QueueSparingly();
#endif

    /// <summary>A navigation, a scroll or a resume reveals art; so do the layouts that follow it for a while.</summary>
    private static void QueueRevealed()
    {
        _settlesAt = Environment.TickCount64 + SettleMilliseconds;
        QueueVisible();
    }

    /// <summary>
    /// Layouts come with every focus move and on every frame of a width animation, and rarely reveal anything. A scan
    /// makes a managed wrapper for each element it visits (Home: about 3,700), whose collection pauses the app for
    /// tens of milliseconds: one scan each few seconds, after the last one asked for.
    /// </summary>
    private static async void QueueSparingly()
    {
        var wait = Environment.TickCount64 < _settlesAt ? 0 : _scannedAt + ScanGapMilliseconds - Environment.TickCount64;
        if (wait <= 0)
        {
            QueueVisible();
            return;
        }
        if (_waiting) return;
        _waiting = true;
        await Task.Delay((int)wait);
        _waiting = false;
        QueueVisible();
    }

    /// <summary>
    /// A width animation lays the page out on every frame, and each layout would start the artwork scans below:
    /// on a page full of cards they cost the animation its frames. They wait until it has ended.
    /// </summary>
    internal static void NoteLayoutMotion(int milliseconds) =>
        _motionEnds = Math.Max(_motionEnds, Environment.TickCount64 + milliseconds + 50);

    internal static async Task UntilMotionEndsAsync()
    {
        while (_motionEnds - Environment.TickCount64 is > 0 and var left) await Task.Delay((int)left);
    }

    private static void QueueVisible()
    {
        if (IsSuppressed || _root is null) return;
#if !DEBUG_SERVER
        if (!_hasReleased) return;
#endif
        _scanAgain = true;
        if (_queued) return;
        _queued = true;
        _ = _root.Dispatcher.RunAsync(CoreDispatcherPriority.Low, async () =>
        {
            try
            {
                while (_scanAgain && !IsSuppressed)
                {
                    _scanAgain = false;
                    await ScanVisibleAsync();
                }
            }
            catch (Exception ex) { Log.Info($"ui resources: visible scan hr=0x{unchecked((uint)ex.HResult):X8}"); }
            finally { _queued = false; }
        });
    }

    /// <summary>
    /// The visible scan after a layout. A page of cards takes tens of milliseconds to walk, so this walks it a few
    /// milliseconds at a time and leaves the frames between to input and animation. A change behind it lays out or
    /// scrolls again, which scans again.
    /// </summary>
    private static async Task ScanVisibleAsync()
    {
        const int sliceMilliseconds = 3;
        await UntilMotionEndsAsync();
        if (_root is not { } root || IsSuppressed) return;
#if DEBUG_SERVER
        if (_hasReleased)
        {
            // Re-entry ablation "residency" (RestoreVisible).
            if (root is PageFrame { Content: ShellPage { DebugIsReentry: true } } && !DebugReentry.Switches.Enabled("residency"))
            {
                UpdateDescription();
                return;
            }
            DebugUiMemory.State.Count(DebugUiCounter.ResidencyScan);
        }
#endif
        // Last in, first out, children pushed in reverse: the tree's own order, as Visit walks it.
        var pending = new Stack<(DependencyObject Node, Rect Bounds)>();
        var window = Window.Current.Bounds;
        foreach (var popup in VisualTreeHelper.GetOpenPopups(Window.Current))
            if (popup.Child is { } child) pending.Push((child, window));
        pending.Push((root, window));
        var slice = Stopwatch.StartNew();
        while (pending.TryPop(out var next))
        {
            if (VisitNode(next.Node, visibleOnly: true, null, next.Bounds) is { } bounds)
                for (var i = VisualTreeHelper.GetChildrenCount(next.Node) - 1; i >= 0; i--)
                    pending.Push((VisualTreeHelper.GetChild(next.Node, i), bounds));
            if (slice.ElapsedMilliseconds < sliceMilliseconds) continue;
            await root.Dispatcher.RunAsync(CoreDispatcherPriority.Low, () => { });
            await UntilMotionEndsAsync();
            if (IsSuppressed) return;
            slice.Restart();
        }
        _scannedAt = Environment.TickCount64;
        UpdateDescription();
    }

    internal static Task PrepareVisibleDiskArtworkAsync(FrameworkElement page, CancellationToken cancellation)
    {
        List<IUiResource> sources = [];
        Visit(page, visibleOnly: true, sources);
        return Artwork.WaitForVisibleDisk(sources).WaitAsync(cancellation);
    }

    private static void RestoreVisible()
    {
        if (_root is null || IsSuppressed) return;
#if DEBUG_SERVER
        // Re-entry ablation "residency" (docs/ui-memory.md): no visible-art restore scan while the returning shell is
        // shown. Scans run only once a background or playback release has happened.
        if (_root is PageFrame { Content: ShellPage { DebugIsReentry: true } } && !DebugReentry.Switches.Enabled("residency"))
        {
            UpdateDescription();
            return;
        }
        DebugUiMemory.State.Count(DebugUiCounter.ResidencyScan);
#endif
        try
        {
            Visit(_root, visibleOnly: true);
            VisitPopups(visibleOnly: true);
        }
        catch (Exception ex) { Log.Info($"ui resources: visible scan hr=0x{unchecked((uint)ex.HResult):X8}"); }
        UpdateDescription();
    }

    private static void VisitPopups(bool visibleOnly)
    {
        if (Window.Current is not { } window) return;
        foreach (var popup in VisualTreeHelper.GetOpenPopups(window))
            if (!visibleOnly && popup.Child is FrameworkElement host) CaptureSources(host);
            else if (popup.Child is { } child) Visit(child, visibleOnly);
    }

    private static void CaptureSources(FrameworkElement page)
    {
        // An Image.Source held only by native XAML need not keep its original managed wrapper
        // alive after the logo cache is cleared. Anchor the small reload recipes to the page,
        // including for one-time x:Bind. Replace this list on each sweep so retired art can die.
        var sources = new List<IUiResource>();
        try { Visit(page, visibleOnly: false, sources); }
        catch (Exception ex) { Log.Info($"ui resources: source scan hr=0x{unchecked((uint)ex.HResult):X8}"); }
        SourceOwners.Remove(page);
        SourceOwners.Add(page, sources);
    }

    private static void Visit(DependencyObject node, bool visibleOnly, List<IUiResource>? sources = null, Rect? viewport = null)
    {
        if (VisitNode(node, visibleOnly, sources, viewport ?? Window.Current.Bounds) is not { } bounds) return;
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(node); i++)
            Visit(VisualTreeHelper.GetChild(node, i), visibleOnly, sources, bounds);
    }

    /// <summary>One element of a scan: the viewport its children are seen through, or null when none of them can show.</summary>
    private static Rect? VisitNode(DependencyObject node, bool visibleOnly, List<IUiResource>? sources, Rect bounds)
    {
        if (visibleOnly && node is FrameworkElement element
            && (!element.IsLoaded || element.Visibility != Visibility.Visible)) return null;
        if (node is ScrollViewer scroller)
        {
            // Independent/composited scrolling need not produce LayoutUpdated. Observe the
            // offset as well, so already-realized rail/grid containers reload when revealed.
            if (!ScrollViewers.TryGetValue(scroller, out _))
            {
                ScrollViewers.Add(scroller, new object());
                scroller.ViewChanged += OnViewChanged;
            }
            if (visibleOnly && scroller.ActualWidth > 0 && scroller.ActualHeight > 0)
            {
                bounds.Intersect(Bounds(scroller));
                if (bounds.Width <= 0 || bounds.Height <= 0) return null;
            }
        }
        // Only transform actual image/shadow hosts, not every text/template node. Carry the
        // intersected scroll viewport down the tree rather than rewalking every ancestor per card.
        if (node is FrameworkElement host && visibleOnly && Hosts.TryGetValue(host, out var resources)
            && IsVisible(host, bounds))
            foreach (var resource in resources.ToArray()) State.Restore(resource);

        if (node is Image image && (!visibleOnly || IsVisible(image, bounds))) ImageSource(image.Source, image, visibleOnly, sources);
        if (node is Border border)
        {
            Brush(border.Background, node as FrameworkElement, bounds, visibleOnly, sources);
            Brush(border.BorderBrush, node as FrameworkElement, bounds, visibleOnly, sources);
        }
        else if (node is Panel panel) Brush(panel.Background, node as FrameworkElement, bounds, visibleOnly, sources);
        else if (node is Control control)
        {
            Brush(control.Background, node as FrameworkElement, bounds, visibleOnly, sources);
            Brush(control.Foreground, node as FrameworkElement, bounds, visibleOnly, sources);
        }
        else if (node is Shape shape)
        {
            Brush(shape.Fill, node as FrameworkElement, bounds, visibleOnly, sources);
            Brush(shape.Stroke, node as FrameworkElement, bounds, visibleOnly, sources);
        }
        return bounds;
    }

    private static void Brush(Brush? brush, FrameworkElement? owner, Rect bounds, bool restore, List<IUiResource>? sources)
    {
        if (brush is ImageBrush image && (!restore || owner is not null && IsVisible(owner, bounds)))
            ImageSource(image.ImageSource, owner, restore, sources);
    }

    private static void ImageSource(ImageSource? source, FrameworkElement? host, bool restore, List<IUiResource>? sources)
    {
        if (source is not BitmapImage bitmap) return;
        if (Artwork.Track(bitmap, host) is not { } resource) return;
        sources?.Add(resource);
        if (restore) State.Restore(resource);
    }

    private static Rect Bounds(FrameworkElement element) => element.TransformToVisual(null)
        .TransformBounds(new Rect(0, 0, element.ActualWidth, element.ActualHeight));

    private static bool IsVisible(FrameworkElement element, Rect bounds)
    {
        // Opacity deliberately isn't tested: a logo waits at opacity zero for ImageOpened, and
        // an incoming PageFrame fade starts at zero while its visible artwork is prepared.
        if (!element.IsLoaded || element.Visibility != Visibility.Visible) return false;
        if (element.ActualWidth <= 0 || element.ActualHeight <= 0) return true;
        try
        {
            var rect = Bounds(element);
            rect.Intersect(bounds);
            return rect.Width > 0 && rect.Height > 0;
        }
        catch (ArgumentException) { return false; } // A just-retired fade slot is no longer rooted.
    }

    private static void UpdateDescription()
    {
        Volatile.Write(ref _description,
            $"{(State.IsBackground ? "background" : State.IsPlayback ? "playback" : "foreground")} releases={State.Releases} resumes={State.Resumes} "
            + $"resident {State.Resident}; released {State.LastReleased}; restored {State.Restored}");
#if DEBUG_SERVER
        // Pixel/surface sizes are UI-thread properties. Publish alongside residency at foreground layouts and release;
        // mem reads this cached snapshot without dispatching into a suspended UI or retaining any artwork.
        try { Volatile.Write(ref _artworkBytes, State.EstimatedArtworkBytes); }
        catch (Exception) { Volatile.Write(ref _artworkBytes, -1); }
#endif
    }

    // Debug server is on a worker: never touch XAML or iterate the UI registry from that thread.
    internal static string Describe() => Volatile.Read(ref _description);
}
