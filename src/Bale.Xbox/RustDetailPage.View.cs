using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Xbox.Services;

namespace Bale.Xbox;

/// <summary>
/// The page as the view of its title's page: that one's drawings go to bale_ui as they are. The pictures come from the disk
/// cache.
/// </summary>
public sealed partial class RustDetailPage
{
    TitlePageLook ITitlePageView.Look() =>
        new(LayoutV2.Tokens, XamlRoot?.RasterizationScale ?? RailSlotLayout.PixelScaleAt1080p, MenuCardOverlays.Current);

    void ITitlePageView.DrawAll(ReadOnlySpan<byte> drawing)
    {
        _rust?.SetDetail(drawing);
        Host.SetItems(Array.Empty<string>(), append: false);
        WarmAv1();
#if DEBUG_SERVER
        // The DetailOpen breakdown (PageFrame starts it): Rust lays the page out and draws it in this call.
        var timing = DebugDetailOpenTiming.Shared;
        if (!timing.IsActive) return;
        timing.MarkHero();
        timing.RecordLayoutPass();
        timing.MarkCastRail(none: _entry.Page?.Progress().HasCast is not true);
#endif
    }

    void ITitlePageView.DrawTop(ReadOnlySpan<byte> drawing)
    {
        _rust?.SetDetailTop(drawing);
        WarmAv1();
    }

    /// <summary>
    /// An AV1 version the viewer may play warms rav1g while they read this page, once per process and off the UI thread (owner,
    /// 2026-11-26; Rav1gPrewarm).
    /// </summary>
    private void WarmAv1()
    {
        // The first drawing comes before the entry has given this view its page.
        if (!Rav1gPrewarm.Requested && _entry.Page?.Av1File() is { } shown) Rav1gPrewarm.ForDetail(shown.Files, shown.FileId);
    }

    void ITitlePageView.ShowLoading(string shape) => _rust?.SetDetailState(RustUi.DetailState.Loading, shape);

    void ITitlePageView.ShowError(string message)
    {
        _rust?.SetDetailState(RustUi.DetailState.Error, message, HomeFeedback.RetryLabel);
        Host.Clear();
    }

    /// <summary>
    /// What Auto goes by. After a failed read it stays what it was on an earlier visit, else it is the console's own setting.
    /// </summary>
    private static async Task LoadAudioPolicyAsync(TitlePage page, SiloClient client, CancellationToken token)
    {
        void Failed(Exception ex) => Log.Error("Rust detail audio policy", ex);
        AutoTracks auto;
        try
        {
            auto = await AutoTrackPolicy.ReadAsync(client, Failed, token);
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { return; }
        catch (Exception ex)
        {
            Failed(ex);
            auto = (page.Auto ?? AutoTrackPolicy.Unread) with { Audio = XboxAudioCapabilities.Current };
        }
        if (!token.IsCancellationRequested) page.GoBy(auto);
    }

    private void DeliverPictures(TitlePage page, string[] keys)
    {
        if (_rust is not { } rust || _life is not { } life) return;
        var addresses = page.Pictures(keys);
        foreach (var (key, address) in keys.Zip(addresses))
        {
            if (address is null) rust.DetailPicture(key, null);
            else _ = DeliverPictureAsync(rust, key, address, life.Token);
        }
    }

    private async Task DeliverPictureAsync(RustUi rust, string key, Uri uri, CancellationToken cancellation)
    {
        string? path;
        var cached = false;
        try
        {
            path = await Artwork.CachedFileAsync(uri, out cached);
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail artwork", ex);
            path = null;
        }
        if (!cancellation.IsCancellationRequested && ReferenceEquals(rust, _rust)) rust.DetailPicture(key, path, cached);
    }

#if DEBUG_SERVER
    /// <summary>The DetailOpen breakdown's wait for the title: the read that the title's page asks for next, which DetailFeed keeps.</summary>
    private async Task DebugTimeReadAsync(SiloClient client)
    {
        var timing = DebugDetailOpenTiming.Shared;
        timing.At("loadStart");
        if (!timing.IsActive) return;
        var read = client.Detail.GetAsync(_entry.ContentId, _entry.LibraryId);
        timing.MarkDataStart(preloaded: read.IsCompleted);
        try
        {
            await read;
        }
        catch (Exception)
        {
            // The title's page shows it.
            return;
        }
        timing.MarkDataReady();
    }
#endif
}
