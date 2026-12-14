using System.Runtime.CompilerServices;
using Bale.Core.Browse;
using Windows.Foundation;
using Windows.Graphics.Imaging;
using Windows.Storage;
using Windows.Storage.Streams;
using Windows.System;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Media.Imaging;
using Windows.Web.Http;
using Windows.Web.Http.Filters;
using HttpClient = Windows.Web.Http.HttpClient;

namespace Bale.Xbox.Services;

/// <summary>
/// Every poster, still, logo, photo and backdrop, loaded the way Silo's apps load artwork
/// (android-shared SiloImageLoader, SiloOkHttp.imageClient):
/// <list type="bullet">
/// <item>A disk cache that survives restarts, capped at 512 MB (the official size). Files are keyed
/// by host and path without the query: artwork URLs carry a signature that changes, the image
/// behind a path doesn't (each revision has its own path).</item>
/// <item>At most 16 downloads at once (the official per-host limit); one download per URL however
/// many cards ask for it.</item>
/// <item>Dropped connections are retried, as OkHttp does; a 429 waits for its Retry-After.</item>
/// </list>
/// Images are decoded at the size they're drawn.
/// </summary>
internal static class Artwork
{
    private const long CacheLimit = 512L * 1024 * 1024;
    private const long TrimTo = 400L * 1024 * 1024;
    private const int Attempts = 3;

    private static readonly SemaphoreSlim Downloads = new(16);

    /// <summary>
    /// The marquee's art and logos (and their prefetch) have their own lane: a fresh page queues a
    /// couple of hundred posters, and the art the user is looking at shouldn't wait behind them.
    /// </summary>
    private static readonly SemaphoreSlim PriorityDownloads = new(4);
    private static readonly Dictionary<string, Task<string?>> InFlight = new();
    private static readonly object Gate = new();
    private static readonly string Folder = Path.Combine(ApplicationData.Current.LocalCacheFolder.Path, "art");
    private static readonly HttpClient Client = new(new HttpBaseProtocolFilter
    {
        // The disk cache here is the cache; don't keep a second copy in WinINet.
        CacheControl = { WriteBehavior = HttpCacheWriteBehavior.NoCache },
    });

    /// <summary>A bitmap that fills in from the cache, or once downloaded.</summary>
    public static BitmapImage Load(Uri uri, int? width = null, int? height = null, bool priority = false, UiResourceOwner? owner = null,
        string? kind = null, string? row = null)
    {
#if DEBUG_SERVER
        // Home return breakdown's decode kick-offs (docs/ui-memory.md); a no-op unless a return is timed.
        var started = DebugHomeReturnTiming.Shared.Now();
#endif
        var image = new BitmapImage { DecodePixelType = DecodePixelType.Logical };
#if DEBUG_SERVER
        DebugUiMemory.State.Track(image, DebugUiObjectKind.Bitmap);
#endif
        if (width is { } w)
        {
            image.DecodePixelWidth = w;
        }
        else if (height is { } h)
        {
            image.DecodePixelHeight = h;
        }

        var resource = new BitmapResource(image, uri, priority, owner: owner, fitHeight: width is not null ? height : null,
            cardArt: kind != "logo");
#if DEBUG_SERVER
        resource.Kind = kind ?? "other";
        resource.Row = row;
        resource.ObserveDecode();
#endif
        Images.Add(image, resource);
        UiResidency.Register(resource);
        owner?.Register(resource);
        if (!UiResidency.IsSuppressed && !resource.WaitingForVisibleDisk) resource.Restore();
#if DEBUG_SERVER
        DebugHomeReturnTiming.Shared.RecordDecode(started);
#endif
        return image;
    }

    /// <summary>
    /// A bitmap outside UI residency: playback's release (UiResidency.EnterPlayback) does not empty it. Only for
    /// small art that must stay up while playback starts (the player's start-screen logo); the caller drops it.
    /// Null when the file can't be had or decoded.
    /// </summary>
    internal static async Task<BitmapImage?> LoadUnmanagedAsync(Uri uri, int width, CancellationToken cancellation)
    {
        var image = new BitmapImage { DecodePixelType = DecodePixelType.Logical, DecodePixelWidth = width };
        RandomAccessStreamReference source;
        if (IsRemote(uri))
        {
            if (await FileAsync(uri, priority: true).WaitAsync(cancellation) is not { } path) return null;
            var file = await StorageFile.GetFileFromPathAsync(path).AsTask(cancellation);
            source = RandomAccessStreamReference.CreateFromFile(file);
        }
        else
        {
            source = RandomAccessStreamReference.CreateFromUri(uri);
        }
        using var stream = await source.OpenReadAsync().AsTask(cancellation);
        await image.SetSourceAsync(stream).AsTask(cancellation);
        return image.PixelWidth > 0 ? image : null;
    }

    internal static BitmapImage? LoadMenuCard(Uri uri, int width, int height, double scale, string kind, string? row, bool diskOnly)
    {
        var key = HomeCardKey.From(uri, width, height, scale);
        if (CanCacheCards && CardCache.TryTake(key, out var cached) && Images.TryGetValue(cached, out var resource))
        {
            resource.RefreshSource(uri);
#if DEBUG_SERVER
            resource.Row = row;
            resource.Kind = kind;
            DebugArtworkLoads.Current?.Count(DebugArtworkLoads.Counter.CardCacheHit);
#endif
            return cached;
        }

        return diskOnly && !HasDiskCopy(uri) ? null : DecodeMenuCard(uri, width, height, kind, row, key);
    }

    private static BitmapImage DecodeMenuCard(Uri uri, int width, int height, string kind, string? row, HomeCardKey key)
    {
        var image = Load(uri, width: width, height: height, kind: kind, row: row);
        if (Images.TryGetValue(image, out var resource)) resource.CacheKey = key;
        return image;
    }

    internal readonly record struct HomeCardKey(string Identity, int Width, int Height, double Scale)
    {
        internal static HomeCardKey From(Uri uri, int width, int height, double scale) =>
            new(ArtworkIdentity.Of(uri), width, height, scale);
    }
    private static readonly DecodedArtworkCache<HomeCardKey, BitmapImage> CardCache =
        new(0, image => Track(image)?.Release());
    private static CoreDispatcher? _memoryDispatcher;
    private static long _lastLimit;
    private static bool _limitDropped;
    private static bool _inPlayback;
    private static int _cardCacheGeneration;
    private static readonly HashSet<HomeCardKey> PrefetchInFlight = new();
    private static int _prefetchQueued, _prefetchDone, _prefetchCancelled, _prefetchSkipped, _prefetchDropped;
    internal static bool CardCacheEnabled { get; private set; } = true;
    private static bool CanCacheCards => CardCacheEnabled && !_inPlayback && !UiResidency.IsSuppressed;

    internal static void WatchCardMemory(CoreDispatcher dispatcher)
    {
        if (_memoryDispatcher is not null) return;
        _memoryDispatcher = dispatcher;
        MemoryManager.AppMemoryUsageIncreased += OnCardMemoryLevelChanged;
        MemoryManager.AppMemoryUsageDecreased += OnCardMemoryLevelChanged;
        MemoryManager.AppMemoryUsageLimitChanging += OnCardLimitChanging;
        UpdateCardBudget();
    }

    private static void OnCardMemoryLevelChanged(object? sender, object args) =>
        _ = _memoryDispatcher?.RunAsync(CoreDispatcherPriority.Normal, () => UpdateCardBudget());

    private static void OnCardLimitChanging(object? sender, AppMemoryUsageLimitChangingEventArgs args)
    {
        var limit = (long)Math.Min((ulong)long.MaxValue, args.NewLimit);
        _ = _memoryDispatcher?.RunAsync(CoreDispatcherPriority.Normal, () => UpdateCardBudget(limit));
    }

    private static long UpdateCardBudget(long? newLimit = null)
    {
        var limit = newLimit ?? (long)Math.Min((ulong)long.MaxValue, MemoryManager.AppMemoryUsageLimit);
        if (_lastLimit != 0 && _lastLimit != limit) _limitDropped = limit < _lastLimit;
        _lastLimit = limit;
        var pressure = MemoryManager.AppMemoryUsageLevel switch
        {
            AppMemoryUsageLevel.OverLimit => MenuArtworkPressure.OverLimit,
            AppMemoryUsageLevel.High => MenuArtworkPressure.High,
            _ => _limitDropped ? MenuArtworkPressure.High : MenuArtworkPressure.Normal,
        };
        var usage = (long)Math.Min((ulong)long.MaxValue, MemoryManager.AppMemoryUsage);
        var room = MenuArtworkBudget.Headroom(limit, usage);
        // Existing parked bytes are already in app usage. Evict only the parked cache under pressure.
        var ceiling = Math.Max(0, limit - MenuArtworkBudget.Reserve);
        var over = Math.Max(0, usage - ceiling);
        var cap = MenuArtworkBudget.Capacity(limit, pressure);
        CardCache.Resize(over > 0 ? Math.Min(cap, Math.Max(0, CardCache.Bytes - over)) : cap);
        return room;
    }

    internal static bool HasDiskCopy(Uri uri) => IsRemote(uri) && File.Exists(Path.Combine(Folder, Key(uri)));

    internal static Task CardReady(BitmapImage image) => Images.TryGetValue(image, out var resource)
        ? resource.Pending : Task.CompletedTask;

    internal static Task WaitForVisibleDisk(IEnumerable<IUiResource> resources) =>
        Task.WhenAll(resources.OfType<BitmapResource>().Where(resource => resource.HasVisibleDiskArtwork)
            .Select(resource => resource.Pending));

    internal static string DescribeCardCache()
    {
        UpdateCardBudget();
        return $"image-cache={(CardCacheEnabled ? "on" : "off")} entries={CardCache.Count} bytes={CardCache.Bytes}"
            + $" cap={CardCache.Budget} limit={_lastLimit} source=AppMemoryUsageLimit"
            + $" prefetch-queued={_prefetchQueued} prefetch-done={_prefetchDone} prefetch-cancelled={_prefetchCancelled}"
            + $" prefetch-skipped={_prefetchSkipped} prefetch-dropped={_prefetchDropped} prefetch-active={PrefetchInFlight.Count}\n";
    }

    internal static void SetCardCacheEnabled(bool enabled)
    {
        CardCacheEnabled = enabled;
        if (!enabled) ClearCardCache();
    }

    internal static void CardCachePlayback(bool playback)
    {
        _inPlayback = playback;
        if (playback) ClearCardCache();
    }

    internal static void ClearCardCache()
    {
        _cardCacheGeneration++;
        CardCache.Clear();
    }

    internal static void CountPrefetchQueued(int count) => _prefetchQueued += count;
    internal static void CountPrefetchCancelled(int count) => _prefetchCancelled += count;

    internal static bool NeedsHomePrefetch(HomeCardKey key) =>
        CanCacheCards && !CardCache.Contains(key) && !PrefetchInFlight.Contains(key);

    internal static async Task PrefetchHomeCardAsync(HomeCardKey key, Uri uri, string kind, string row)
    {
        var room = UpdateCardBudget();
        var bytes = SurfaceCost(key.Width * key.Scale, key.Height * key.Scale);
        if (!NeedsHomePrefetch(key) || bytes <= 0 || bytes > room || bytes > CardCache.Budget - CardCache.Bytes)
        {
            _prefetchSkipped++;
            return;
        }

        PrefetchInFlight.Add(key);
        BitmapImage? image = null;
        var parked = false;
        try
        {
            image = DecodeMenuCard(uri, key.Width, key.Height, kind, row, key);
            await CardReady(image);
            parked = TryParkMenuCard(image, onlySpare: true);
        }
        finally
        {
            PrefetchInFlight.Remove(key);
            if (parked) _prefetchDone++;
            else
            {
                _prefetchDropped++;
                if (image is not null) Track(image)?.Release();
            }
        }
    }

    // A pending decode or a completed decode from a previous playback generation is never admitted.
    internal static bool TryParkMenuCard(BitmapImage image, bool onlySpare = false)
    {
        if (!CanCacheCards || !Images.TryGetValue(image, out var resource) || resource.CacheKey is not { } key
            || resource.CacheGeneration != _cardCacheGeneration || !resource.IsDecoded) return false;
        var bytes = SurfaceCost(key.Width * key.Scale, key.Height * key.Scale);
        return bytes <= UpdateCardBudget() && CardCache.Park(key, image, bytes, onlySpare);
    }

    private static long SurfaceCost(double width, double height)
    {
        var bytes = Math.Ceiling(width) * Math.Ceiling(height) * 4;
        return bytes is > 0 and < long.MaxValue ? DecodedArtworkCache<HomeCardKey, BitmapImage>.CardCost((long)bytes) : 0;
    }

    private static readonly ConditionalWeakTable<BitmapImage, BitmapResource> Images = new();

    // Also include package/XAML brushes (avatars, backgrounds) without reading XAML resources
    // from code, which is unsafe under Native AOT. Stream artwork was registered by Load.
    internal static IUiResource? Track(BitmapImage image, FrameworkElement? host = null)
    {
        if (!Images.TryGetValue(image, out var resource))
        {
            if (image.UriSource is not { } uri) return null;
            resource = new BitmapResource(image, uri, priority: false, direct: true);
#if DEBUG_SERVER
            resource.ObserveDecode();
#endif
            Images.Add(image, resource);
            UiResidency.Register(resource);
        }
#if DEBUG_SERVER
        if (host is not null) resource.ObserveHost(host);
#endif
        return resource;
    }

    // A signature-only refresh keeps the bound surface but updates its future restore/download recipe.
    internal static void RefreshSource(BitmapImage? image, Uri? uri)
    {
        if (image is not null && uri is not null && Images.TryGetValue(image, out var resource)) resource.RefreshSource(uri);
    }

    private sealed class BitmapResource(BitmapImage image, Uri uri, bool priority, bool direct = false,
        UiResourceOwner? owner = null, int? fitHeight = null, bool cardArt = false) : IUiResource
#if DEBUG_SERVER
        , IDebugArtworkMemory
#endif
    {
        private readonly int _width = image.DecodePixelWidth;
        private readonly bool _direct = direct;
        private bool _resident = direct;
        private int _version;
        private Task _pending = Task.CompletedTask;
        private IAsyncAction? _decode;
        private CancellationTokenSource? _loading;
        internal void RefreshSource(Uri source) => uri = source;
        public UiResourceCounts Registration => new(Images: 1);
        public UiResourceCounts Resident => new(Images: _resident ? 1 : 0);
        private bool _streamDecoded;
        internal bool IsDecoded => _streamDecoded && _resident && _decode is null;
        internal HomeCardKey? CacheKey { get; set; }
        internal int CacheGeneration { get; private set; }
        internal Task Pending => _pending;
        internal bool WaitingForVisibleDisk => cardArt && owner?.PreparingFromDisk == true;
        internal bool HasVisibleDiskArtwork => cardArt && HasDiskCopy(uri);
#if DEBUG_SERVER
        // Never infer decoded residency from source dimensions. A package image discovered after
        // ImageOpened is conservatively omitted until an observed decode; model art is observed before loading.
        private bool _decoded;
        internal string Kind { get; set; } = "other";
        internal string? Row { get; set; }
        private readonly List<WeakReference<FrameworkElement>> _hosts = new();

        internal void ObserveDecode()
        {
            // A native bitmap event must not root its managed recipe (and then the bitmap) in a COM cycle.
            var weak = new WeakReference<BitmapResource>(this);
            image.ImageOpened += (_, _) =>
            {
                if (weak.TryGetTarget(out var resource)) resource._decoded = resource._resident && !UiResidency.IsSuppressed;
                UiResidency.ArtworkChanged();
            };
            image.ImageFailed += (_, _) =>
            {
                if (weak.TryGetTarget(out var resource)) resource._decoded = false;
                UiResidency.ArtworkChanged();
            };
        }

        internal void ObserveHost(FrameworkElement host)
        {
            _hosts.RemoveAll(reference => !reference.TryGetTarget(out _));
            if (!_hosts.Any(reference => reference.TryGetTarget(out var target) && ReferenceEquals(target, host)))
                _hosts.Add(new(host));
        }

        public long EstimatedDecodedBytes
        {
            get
            {
                if (!_resident || !_decoded) return 0;
                var logical = image.DecodePixelType == DecodePixelType.Logical;
                var scale = Windows.Graphics.Display.DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;
                long Estimate(double width, double height, double rasterScale) => DebugArtworkMemory.BitmapBytes(_decoded,
                    image.PixelWidth, image.PixelHeight, image.DecodePixelWidth, image.DecodePixelHeight, logical, rasterScale, width, height);
                long bytes = 0;
                var hasHost = false;
                foreach (var reference in _hosts)
                    if (reference.TryGetTarget(out var host))
                    {
                        hasHost = true;
                        bytes = Math.Max(bytes, Estimate(host.ActualWidth, host.ActualHeight, host.XamlRoot?.RasterizationScale ?? scale));
                    }
                // Explicitly sized bitmaps can decode before realization. Once realized prefer the XAML scale.
                return hasHost ? bytes : Estimate(0, 0, scale); // one backing even when elements share a source
            }
        }
#endif

        public UiResourceCounts Release()
        {
            if (!_resident) return default;
            _resident = false;
            _streamDecoded = false;
#if DEBUG_SERVER
            _decoded = false;
#endif
            _version++;
            try
            {
                _loading?.Cancel();
                _decode?.Cancel();
            }
            catch (Exception ex) { Log.Info($"Artwork cancel hr=0x{unchecked((uint)ex.HResult):X8}"); }
            _loading?.Dispose();
            _loading = null;
            // UriSource=null resets XAML's encoded cache AND software/hardware surfaces, even
            // for a SetSourceAsync bitmap whose UriSource was already null. Keep the empty
            // BitmapImage bound: models, one-time x:Bind and recycled containers still agree.
            image.UriSource = null;
#if DEBUG_SERVER
            DebugUiMemory.State.Count(DebugUiCounter.BitmapRelease);
#endif
            return new(Images: 1);
        }

        public UiResourceCounts Restore()
        {
            if (_resident || UiResidency.IsSuppressed || owner?.IsClosed == true
                || WaitingForVisibleDisk && !HasDiskCopy(uri)) return default;
            _resident = true;
            CacheGeneration = _cardCacheGeneration;
#if DEBUG_SERVER
            DebugUiMemory.State.Count(DebugUiCounter.BitmapFill);
#endif
            var version = ++_version;
            _loading = new();
            _pending = FillAfterAsync(_pending, version, _loading.Token);
            return new(Images: 1);
        }

        private bool IsCurrent(int version) => _resident && version == _version && !UiResidency.IsSuppressed && owner?.IsClosed != true;

        private async Task FillAfterAsync(Task previous, int version, CancellationToken cancellation)
        {
#if DEBUG_SERVER
            var stats = DebugArtworkLoads.Current;
#endif
            // A cancelled WinRT decode can finish late. Serialize per bitmap so an old decode
            // cannot repopulate a suspended source or erase a newer foreground restore.
            await previous;
            if (!IsCurrent(version)) return;
#if DEBUG_SERVER
            _decoded = false;
#endif
            try
            {
                // An abandoned image must not keep its wrapper/WinRT listeners alive while a
                // shared download waits for a network timeout. Only cancel this bitmap's wait.
                if (!_direct && IsRemote(uri) && await FileAsync(uri, priority
#if DEBUG_SERVER
                    , stats
#endif
                    ).WaitAsync(cancellation) is { } path)
                {
                    if (!IsCurrent(version)) return;
                    var file = await StorageFile.GetFileFromPathAsync(path).AsTask(cancellation);
                    if (!IsCurrent(version)) return;
                    using var stream = await file.OpenReadAsync().AsTask(cancellation);
                    if (!IsCurrent(version)) return;
                    if (fitHeight is { } height)
                    {
                        // Detail logos can be extremely wide or tall. Height alone over-decodes
                        // wide logos beyond their 325x80 slot; fitting both dimensions must not stretch them.
                        var header = await BitmapDecoder.CreateAsync(stream).AsTask(cancellation);
                        if (!IsCurrent(version)) return;
                        var size = ArtworkDecodeSize.Fit(header.OrientedPixelWidth, header.OrientedPixelHeight, _width, height);
                        image.DecodePixelWidth = size.Width;
                        image.DecodePixelHeight = size.Height;
                        stream.Seek(0);
                    }
#if DEBUG_SERVER
                    stats?.Count(DebugArtworkLoads.Counter.DecodeStart);
                    stats?.DecodeKind(Kind, Row);
#endif
                    _decode = image.SetSourceAsync(stream);
                    try
                    {
                        await _decode;
                        _streamDecoded = IsCurrent(version);
#if DEBUG_SERVER
                        stats?.Count(DebugArtworkLoads.Counter.DecodeComplete);
#endif
                    }
                    finally
                    {
                        _decode = null;
                        if (!IsCurrent(version)) image.UriSource = null;
                    }
                    return;
                }
                // A fitted logo requires its header. On a failed download keep the text-title
                // fallback rather than asking XAML to perform an unfitted network decode.
                if (IsCurrent(version) && fitHeight is null) LoadUri();
            }
            catch (Exception ex)
            {
                if (!IsCurrent(version)) return;
                Log.Info($"Artwork decode hr=0x{unchecked((uint)ex.HResult):X8}");
                if (fitHeight is null) LoadUri();
            }

            void LoadUri()
            {
#if DEBUG_SERVER
                stats?.Count(DebugArtworkLoads.Counter.XamlUri);
#endif
                image.UriSource = uri;
            }
        }
    }

    private const int KeptLimit = 48;
    private static readonly Dictionary<string, BitmapImage> Kept = new();
    private static readonly Queue<string> KeptOrder = new();
    private static int _memoryGeneration;

    /// <summary>UI thread, on background/suspend or player entry only; never touches disk files.</summary>
    internal static int ReleaseMemoryCache()
    {
        var count = Kept.Count;
        ClearCardCache();
        _memoryGeneration++;
        Kept.Clear();
        KeptOrder.Clear();
        return count;
    }

    /// <summary>
    /// A logo that stays decoded in memory once shown, like the official image loader's memory
    /// cache, so going back along a row puts it up at once. <paramref name="ready"/> says it's
    /// already decoded (its ImageOpened won't fire again).
    /// </summary>
    public static BitmapImage LoadKept(Uri uri, int height, out bool ready)
    {
        var key = Key(uri) + "@" + height;
        if (Kept.TryGetValue(key, out var kept) && Images.TryGetValue(kept, out var resource)
            && resource.Resident.Images != 0 && !UiResidency.IsSuppressed)
        {
#if DEBUG_SERVER
            DebugArtworkLoads.Current?.Count(DebugArtworkLoads.Counter.KeptLogo);
#endif
            ready = true;
            return kept;
        }

        ready = false;
        var generation = _memoryGeneration;
        var image = Load(uri, height: height, priority: true, kind: "logo");
        RoutedEventHandler? opened = null;
        ExceptionRoutedEventHandler? failed = null;
        void Detach()
        {
            image.ImageOpened -= opened;
            image.ImageFailed -= failed;
        }
        opened = (_, _) =>
        {
            Detach();
            if (generation != _memoryGeneration || UiResidency.IsSuppressed || Kept.ContainsKey(key))
            {
                return;
            }

            Kept[key] = image;
            KeptOrder.Enqueue(key);
            if (KeptOrder.Count > KeptLimit)
            {
                Kept.Remove(KeptOrder.Dequeue());
            }
        };
        failed = (_, _) => Detach();
        image.ImageOpened += opened;
        image.ImageFailed += failed;
        return image;
    }

    /// <summary>Fetch into the cache ahead of time (Prefetch).</summary>
    public static void Warm(Uri? uri)
    {
        if (uri is not null && IsRemote(uri))
        {
            _ = FileAsync(uri, priority: true);
        }
    }

    /// <summary>The image's bytes, from the cache when possible (AmbientTint samples these).</summary>
    public static async Task<byte[]?> ReadAsync(Uri uri)
    {
        if (await FileAsync(uri, priority: true) is not { } path)
        {
            return null;
        }

        try
        {
            return await File.ReadAllBytesAsync(path);
        }
        catch (IOException)
        {
            return null;
        }
    }

    /// <summary>Keep the cache under its cap, oldest-used files first. Runs once at launch, off the UI thread.</summary>
    public static void TrimInBackground() => _ = Task.Run(() =>
    {
        try
        {
            var directory = new DirectoryInfo(Folder);
            if (!directory.Exists)
            {
                return;
            }

            // Files from before extensions were kept are never read again.
            foreach (var stale in directory.GetFiles().Where(file => file.Extension.Length == 0))
            {
                stale.Delete();
            }

            var files = directory.GetFiles().OrderBy(file => file.LastWriteTimeUtc).ToList();
            var total = files.Sum(file => file.Length);
            foreach (var file in files)
            {
                if (total <= (total > CacheLimit ? TrimTo : CacheLimit))
                {
                    break;
                }

                total -= file.Length;
                file.Delete();
            }
        }
        catch (Exception ex)
        {
            Log.Error("Artwork cache trim", ex);
        }
    });

    private static bool IsRemote(Uri uri) => uri.Scheme is "https" or "http";

    /// <summary>
    /// The disk cache's file of a remote <paramref name="uri"/>, downloading it first if needed; null when it can't be had
    /// or isn't remote. For pictures drawn outside XAML (bale_ui.dll's grid page).
    /// </summary>
    internal static Task<string?> CachedFileAsync(Uri uri) =>
        IsRemote(uri) ? FileAsync(uri, priority: true) : Task.FromResult<string?>(null);

    /// <summary>The cached file's path, downloading it first if needed; null when it can't be had.</summary>
    private static Task<string?> FileAsync(Uri uri, bool priority = false
#if DEBUG_SERVER
        , DebugArtworkLoads? stats = null
#endif
        ) => FileAsync(uri, priority, out _
#if DEBUG_SERVER
            , stats
#endif
        );

#if DEBUG_SERVER
    internal static Task<string?> CachedFileAsync(Uri uri, out bool cached)
    {
        cached = false;
        return IsRemote(uri) ? FileAsync(uri, true, out cached) : Task.FromResult<string?>(null);
    }
#endif

    private static Task<string?> FileAsync(Uri uri, bool priority, out bool cached
#if DEBUG_SERVER
        , DebugArtworkLoads? stats = null
#endif
        )
    {
#if DEBUG_SERVER
        stats ??= DebugArtworkLoads.Current;
#endif
        var path = Path.Combine(Folder, Key(uri));
        cached = File.Exists(path);
        if (cached)
        {
#if DEBUG_SERVER
            stats?.Count(DebugArtworkLoads.Counter.DiskHit);
#endif
            Touch(path);
            return Task.FromResult<string?>(path);
        }

#if DEBUG_SERVER
        stats?.Count(DebugArtworkLoads.Counter.DiskMiss);
#endif
        lock (Gate)
        {
            if (InFlight.TryGetValue(path, out var download))
            {
#if DEBUG_SERVER
                stats?.Count(DebugArtworkLoads.Counter.JoinedDownload);
#endif
                return download;
            }
            download = DownloadAsync(uri, path, priority ? PriorityDownloads : Downloads
#if DEBUG_SERVER
                , stats
#endif
                );
            InFlight[path] = download;
            _ = download.ContinueWith(_ =>
            {
                lock (Gate)
                {
                    InFlight.Remove(path);
                }
            }, TaskScheduler.Default);
            return download;
        }
    }

    private static async Task<string?> DownloadAsync(Uri uri, string path, SemaphoreSlim slots
#if DEBUG_SERVER
        , DebugArtworkLoads? stats
#endif
        )
    {
        await slots.WaitAsync().ConfigureAwait(false);
        try
        {
            for (var attempt = 1; ; attempt++)
            {
                TimeSpan wait;
                try
                {
#if DEBUG_SERVER
                    stats?.Count(DebugArtworkLoads.Counter.HttpGet);
#endif
                    using var response = await Client.GetAsync(uri).AsTask().ConfigureAwait(false);
#if DEBUG_SERVER
                    stats?.Count(response.Source switch
                    {
                        HttpResponseMessageSource.Cache => DebugArtworkLoads.Counter.HttpCache,
                        HttpResponseMessageSource.Network => DebugArtworkLoads.Counter.Network,
                        _ => DebugArtworkLoads.Counter.UnknownHttpSource,
                    });
#endif
                    if (response.IsSuccessStatusCode)
                    {
                        var buffer = await response.Content.ReadAsBufferAsync().AsTask().ConfigureAwait(false);
                        Directory.CreateDirectory(Folder);
                        var temp = path + ".part";
                        await File.WriteAllBytesAsync(temp, System.Runtime.InteropServices.WindowsRuntime.WindowsRuntimeBufferExtensions.ToArray(buffer)).ConfigureAwait(false);
                        File.Move(temp, path, overwrite: true);
                        return path;
                    }

                    // Only throttling and server trouble are worth another try; a 403 or 404 isn't.
                    if (response.StatusCode != HttpStatusCode.TooManyRequests && (int)response.StatusCode < 500 || attempt >= Attempts)
                    {
                        Log.Info($"Artwork {(int)response.StatusCode} ({uri.GetLeftPart(UriPartial.Path)})");
                        return null;
                    }

                    wait = response.Headers.RetryAfter?.Delta ?? TimeSpan.FromMilliseconds(700 * attempt);
                }
                catch (Exception ex) when (attempt < Attempts)
                {
                    // A dropped connection: the image host sheds the odd one when a screen asks for many at once.
                    _ = ex;
                    wait = TimeSpan.FromMilliseconds(700 * attempt);
                }

                await Task.Delay(wait < TimeSpan.FromSeconds(10) ? wait : TimeSpan.FromSeconds(10)).ConfigureAwait(false);
            }
        }
        catch (Exception ex)
        {
            // Production logs keep the scheme alone (Log's redaction); debug-server builds keep host and path.
            Log.Info($"Artwork failed ({uri.GetLeftPart(UriPartial.Path)}): {ex.Message}");
            return null;
        }
        finally
        {
            slots.Release();
        }
    }

    private static string Key(Uri uri) => ArtworkIdentity.CacheKey(uri);

    private static void Touch(string path)
    {
        try
        {
            File.SetLastWriteTimeUtc(path, DateTime.UtcNow);
        }
        catch (IOException)
        {
        }
    }
}
