using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.Graphics.Display;
using Windows.UI.Core;

namespace Bale.Xbox;

public sealed partial class CatalogGridPage
{
    private Task? _initialRead;
    private bool _prepareSectionArtwork;
    private bool _sectionArtworkQueued;
    private HashSet<CardView> _sectionArtworkWindow = [];

    private bool IsSectionGrid => _entry?.Source is SectionBrowseSource;

    internal async Task WaitForSectionReadAsync(TimeSpan wait, CancellationToken cancellation)
    {
        if (!_prepareSectionArtwork || _initialRead is not { } read) return;
        // Keep the loading skeleton off the transition for an ordinary quick read.
        // A slow server still has the usual loading and error states, with input available.
        try { await read.WaitAsync(wait, cancellation); }
        catch (TimeoutException) { }
    }

    internal async Task PrepareSectionArtworkAsync(CancellationToken cancellation)
    {
        if (!_prepareSectionArtwork) return;
        try
        {
            await Task.WhenAll(LoadSectionArtwork(diskOnly: true)).WaitAsync(cancellation);
            UpdateLayout();
        }
        finally
        {
            _prepareSectionArtwork = false;
            if (!cancellation.IsCancellationRequested) QueueSectionArtwork();
        }
    }

    private void QueueSectionArtwork()
    {
        if (!IsSectionGrid || !_active || _prepareSectionArtwork || _sectionArtworkQueued) return;
        _sectionArtworkQueued = true;
        _ = Dispatcher.RunAsync(CoreDispatcherPriority.Low, async () =>
        {
            await UiResidency.UntilMotionEndsAsync();
            _sectionArtworkQueued = false;
            if (_prepareSectionArtwork) return;
            try { LoadSectionArtwork(diskOnly: false); }
            catch (Exception ex) { Log.Error("Section artwork viewport", ex); }
        });
    }

    private IReadOnlyList<Task> LoadSectionArtwork(bool diskOnly)
    {
        if (!_active || !_entry.IsCurrent(Session.Client) || UiResidency.IsSuppressed) return [];
        var visible = _grid.VisibleCards().ToHashSet();
        if (visible.Count == 0 && _cards.Count != 0) return [];
        var scale = Cards.XamlRoot?.RasterizationScale ?? DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;
        var pending = new List<Task>();
        foreach (var card in visible.OrderBy(card => _cards.IndexOf(card) == _lastFocusedIndex ? -1 : _cards.IndexOf(card)))
        {
            card.EnsureArtwork(scale, diskOnly);
            if (card.Image is not { } image) continue;
            Artwork.Track(image)?.Restore();
            if (diskOnly) pending.Add(Artwork.CardReady(image));
        }
        foreach (var departed in _sectionArtworkWindow)
            if (!visible.Contains(departed)) ParkSectionCard(departed);
        _sectionArtworkWindow = visible;
        return pending;
    }

    private async Task ReleaseSectionArtworkAsync()
    {
        await PageFrame.WhenPageTransitionsSettleAsync(Frame as PageFrame);
        if (_active) return;
        foreach (var card in _sectionArtworkWindow) ParkSectionCard(card);
        _sectionArtworkWindow.Clear();
    }

    private static void ParkSectionCard(CardView card)
    {
        if (card.DetachViewportArtwork() is { } image && !Artwork.TryParkMenuCard(image))
            Artwork.Track(image)?.Release();
    }
}
