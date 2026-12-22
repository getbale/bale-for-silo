using System.Runtime.CompilerServices;
using Bale.Core.Native;
using Windows.Storage;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Media.Imaging;

namespace Bale.Xbox.Services;

/// <summary>
/// Every poster, still, logo, photo and backdrop. The native library downloads them and keeps them on disk
/// (<see cref="BaleCorePictures"/>). Files are named by host and path without the query: artwork URLs carry a signature
/// that changes, the image behind a path doesn't (each revision has its own path).
/// </summary>
internal static class Artwork
{
    private static readonly string Folder = Path.Combine(ApplicationData.Current.LocalCacheFolder.Path, "art");
    private static readonly Lazy<bool> Store = new(() =>
    {
        var opened = BaleCorePictures.Open(Folder);
        if (!opened) Log.Info("Artwork: the cache folder can't be used");
        return opened;
    });

    private static readonly ConditionalWeakTable<BitmapImage, BitmapResource> Images = new();

    // Track package brushes without reading XAML resources from code, which is unsafe under Native AOT.
    internal static IUiResource? Track(BitmapImage image, FrameworkElement? host = null)
    {
        if (!Images.TryGetValue(image, out var resource))
        {
            if (image.UriSource is not { } uri) return null;
            resource = new BitmapResource(image, uri);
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

    private sealed class BitmapResource(BitmapImage image, Uri uri) : IUiResource
#if DEBUG_SERVER
        , IDebugArtworkMemory
#endif
    {
        private bool _resident = true;
        public UiResourceCounts Registration => new(Images: 1);
        public UiResourceCounts Resident => new(Images: _resident ? 1 : 0);
#if DEBUG_SERVER
        // Never infer decoded residency from source dimensions. A package image discovered after
        // ImageOpened is conservatively omitted until an observed decode.
        private bool _decoded;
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
#if DEBUG_SERVER
            _decoded = false;
#endif
            // Clearing UriSource releases the encoded and decoded surfaces while keeping the bitmap bound.
            image.UriSource = null;
#if DEBUG_SERVER
            DebugUiMemory.State.Count(DebugUiCounter.BitmapRelease);
#endif
            return new(Images: 1);
        }

        public UiResourceCounts Restore()
        {
            if (_resident || UiResidency.IsSuppressed) return default;
            _resident = true;
#if DEBUG_SERVER
            DebugUiMemory.State.Count(DebugUiCounter.BitmapFill);
            var started = DebugHomeReturnTiming.Shared.Now();
#endif
            image.UriSource = uri;
#if DEBUG_SERVER
            DebugHomeReturnTiming.Shared.RecordDecode(started);
#endif
            return new(Images: 1);
        }
    }

    /// <summary>The image's bytes, from the cache when possible (AmbientTint samples these).</summary>
    public static async Task<byte[]?> ReadAsync(Uri uri)
    {
        if (await FileAsync(uri, out _) is not { } path)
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
    public static void TrimInBackground()
    {
        if (Store.Value) BaleCorePictures.Trim();
    }

    private static bool IsRemote(Uri uri) => uri.Scheme is "https" or "http";

    /// <summary>
    /// The disk cache's file of a remote <paramref name="uri"/>, downloading it first if needed; null when it can't be had
    /// or isn't remote. For pictures drawn outside XAML (bale_ui.dll's grid page).
    /// </summary>
    internal static Task<string?> CachedFileAsync(Uri uri) =>
        IsRemote(uri) ? FileAsync(uri, out _) : Task.FromResult<string?>(null);

    internal static Task<string?> CachedFileAsync(Uri uri, out bool cached)
    {
        cached = false;
        return IsRemote(uri) ? FileAsync(uri, out cached) : Task.FromResult<string?>(null);
    }

    private static Task<string?> FileAsync(Uri uri, out bool cached)
    {
        cached = false;
        if (!Store.Value) return Task.FromResult<string?>(null);
        return LoggedAsync(BaleCorePictures.FileResultAsync(uri, ArtworkIdentity.Of(uri), out cached), uri);
    }

    private static async Task<string?> LoggedAsync(Task<BaleCorePictures.PictureResult> file, Uri uri)
    {
        var result = await file.ConfigureAwait(false);
        // Production logs keep the scheme alone (Log's redaction); debug-server builds keep host and path.
        if (result.Path is null) Log.Info($"Artwork failed ({uri.GetLeftPart(UriPartial.Path)}): {result.FailureReason}");
        return result.Path;
    }
}
