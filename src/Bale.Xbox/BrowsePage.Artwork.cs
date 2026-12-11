using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.Graphics.Display;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

public sealed partial class BrowsePage
{
    private HashSet<CardView> _homeArtworkWindow = new();
    private bool _homeArtworkQueued;
    private bool _preparePlaybackArtwork;
    private bool _prepareReturnArtwork;
    private DispatcherTimer? _artworkSettle;
    private ArtworkRequest[] _artworkPlan = [];
    private int _artworkPlanVersion;
    private int _artworkWaiting;

    private sealed record ArtworkRequest(Artwork.HomeCardKey Key, Uri Uri, string Kind, string Row);

    private void QueueHomeArtwork()
    {
        if (!IsHome || !CanFocusHome || _homeArtworkQueued || _prepareReturnArtwork || UiResidency.IsSuppressed) return;
        _homeArtworkQueued = true;
        _ = Dispatcher.RunAsync(CoreDispatcherPriority.Low, async () =>
        {
            await UiResidency.UntilMotionEndsAsync();
            _homeArtworkQueued = false;
            if (_prepareReturnArtwork) return;
            try { LoadHomeArtwork(); }
            catch (Exception ex) { Log.Error("Home artwork viewport", ex); }
        });
    }

    internal async Task PrepareReturnArtworkAsync(CancellationToken cancellation)
    {
        if (!_prepareReturnArtwork) return;
        try
        {
            // PageFrame has restored the focus and layout. Bind decoded hits now, then wait
            // for the rest of this viewport's disk artwork while the page is still hidden.
            await Task.WhenAll(LoadHomeArtwork(diskOnly: true)).WaitAsync(cancellation);
            UpdateLayout();
        }
        finally
        {
            _preparePlaybackArtwork = false;
            _prepareReturnArtwork = false;
            if (!cancellation.IsCancellationRequested) QueueHomeArtwork();
        }
    }

    private IReadOnlyList<Task> LoadHomeArtwork(bool diskOnly = false)
    {
        if (!CanFocusHome || UiResidency.IsSuppressed || RowsScroller.ViewportHeight <= 0) return [];
        var scale = RowsScroller.XamlRoot?.RasterizationScale ?? DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;
        var top = RowsScroller.VerticalOffset;
        var bottom = top + RowsScroller.ViewportHeight;
        var heading = LayoutV2.Tokens.HeadingRailTop;
        var geometry = new ArtworkRow[_rows.Count];
        for (var index = 0; index < _rows.Count; index++)
        {
            var row = _rows[index];
            var layout = row.SlotLayout;
            var count = row.IsRealized ? row.Cards.Count : FocusMemory.ItemCount(row.Row);
            geometry[index] = new(count, layout.VisibleSlots, default, default);
            if (!row.IsRealized || RowTop(index) is not { } rowTop) continue;
            var artTop = rowTop + heading;
            if (artTop >= bottom || artTop + row.CardHeight <= top) continue;
            if (TreeModelView(index) is not { } view) continue;
            // The rail view's windows at its offset (the destination of a running scroll), from the Rust model.
            var windows = view.RowWindows;
            geometry[index] = new(count, layout.VisibleSlots, windows.Visible, windows.WithEdges);
        }

        ArtworkSlot? focus = _lastCard is { } lastCard && lastCard.Row >= 0 && lastCard.Row < _rows.Count
            && IsInRows(FocusManager.GetFocusedElement() as DependencyObject)
            ? new(lastCard.Row, _rows[lastCard.Row].Cards.IndexOf(lastCard.Card)) : null;
        var plan = MenuArtworkPlan.For(geometry, focus);
        if (plan.Visible.Count == 0 && _rows.Count > 0) return [];
        var nextWindow = new HashSet<CardView>();
        var pending = new List<Task>();
        foreach (var slot in plan.Visible)
        {
            if (_rows[slot.Row].Cards[slot.Item] is not CardView card) continue;
            nextWindow.Add(card);
            card.EnsureArtwork(scale, diskOnly);
            if (card.Image is not { } image) continue;
            Artwork.Track(image)?.Restore();
            if (diskOnly) pending.Add(Artwork.CardReady(image));
        }
        foreach (var departed in _homeArtworkWindow)
        {
            if (!nextWindow.Contains(departed) && departed.DetachViewportArtwork() is { } image
                && !Artwork.TryParkMenuCard(image)) Artwork.Track(image)?.Release();
        }
        _homeArtworkWindow = nextWindow;
        if (!diskOnly) PlanHomePrefetch(plan.Prefetch, scale);
#if DEBUG_SERVER
        if (!diskOnly) RefreshBottomHint();
#endif
        return pending;
    }

    private ArtworkRequest? Request(ArtworkSlot slot, double scale)
    {
        var row = _rows[slot.Row];
        var wide = row.Row.Shape == CardShape.Landscape;
        var card = row.Row.Cards.DistinctBy(card => BrowseFocus.CardKey(row.Row, card)).ElementAtOrDefault(slot.Item);
        if (card?.ImageUrl is not { } uri) return null;
        if (row.IsRealized && row.Cards.ElementAtOrDefault(slot.Item) is CardView { Image: not null }) return null;
        var height = row.CardHeight;
        var key = Artwork.HomeCardKey.From(uri, (int)Math.Ceiling(row.CardWidth), (int)Math.Ceiling(height), scale);
        return new(key, uri, wide ? "wide" : "poster", row.Row.Id);
    }

    private void PlanHomePrefetch(IReadOnlyList<ArtworkSlot> slots, double scale)
    {
        var requests = Artwork.CardCacheEnabled
            ? slots.Select(slot => Request(slot, scale)).OfType<ArtworkRequest>().DistinctBy(request => request.Key).ToArray() : [];
        // Re-signed URLs and newly parked entries must not reset the same focus position's debounce.
        if (requests.Select(request => request.Key).SequenceEqual(_artworkPlan.Select(request => request.Key)))
        {
            _artworkPlan = requests;
            return;
        }
        CancelHomePrefetch();
        if (requests.Length == 0) return;
        _artworkPlan = requests;
        if (_artworkSettle is null)
        {
            _artworkSettle = new DispatcherTimer { Interval = MenuArtworkPlan.Settle };
            _artworkSettle.Tick += RunHomePrefetch;
        }
        _artworkSettle.Start();
    }

    private async void RunHomePrefetch(object? sender, object args)
    {
        _artworkSettle?.Stop();
        var version = _artworkPlanVersion;
        if (!CanFocusHome || UiResidency.IsSuppressed) return;
        // Only enqueue missing artwork once the focus has settled. Layout passes and cache hits
        // do not count as jobs. The plan's order gives the next row its entire first viewport.
        var plan = _artworkPlan.Where(request => Artwork.NeedsHomePrefetch(request.Key)).ToArray();
        _artworkWaiting = plan.Length;
        Artwork.CountPrefetchQueued(plan.Length);
        try
        {
            foreach (var entry in plan)
            {
                if (version != _artworkPlanVersion) return;
                if (!CanFocusHome || UiResidency.IsSuppressed)
                {
                    CancelHomePrefetch();
                    return;
                }
                _artworkWaiting--;
                await Artwork.PrefetchHomeCardAsync(entry.Key, entry.Uri, entry.Kind, entry.Row);
            }
        }
        catch (Exception ex)
        {
            if (version == _artworkPlanVersion) CancelHomePrefetch();
            Log.Error("Home artwork prefetch", ex);
        }
    }

    private void CancelHomePrefetch()
    {
        _artworkPlanVersion++;
        _artworkSettle?.Stop();
        Artwork.CountPrefetchCancelled(_artworkWaiting);
        _artworkWaiting = 0;
        _artworkPlan = [];
    }
}
