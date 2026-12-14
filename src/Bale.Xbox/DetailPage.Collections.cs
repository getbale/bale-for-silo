using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// The collections row of a movie or series page (Android TV cb2c32d8a: TvItemCollectionsRow.kt, TvItemDetailScreen.kt,
/// TvItemDetailViewModel.loadCollections). It is read after the hero, never in its way, and shows nothing until its read
/// answers; a later read that fails keeps it, and every return to the page reads it again.
/// </summary>
public sealed partial class DetailPage
{
    private double DetailPosterWidth => CollectionsSection.CardWidth;
    private double DetailPosterHeight => CollectionsSection.CardHeight;

    private CardView DetailPoster(MediaCard card, string title, bool hasCardMenu = true) =>
        new(card, title, DetailPosterWidth, DetailPosterHeight, MediaCardKind.DetailPoster, owner: _artworkOwner,
            layout: LayoutV2.Tokens) { HasCardMenu = hasCardMenu };

    private readonly RailView _collectionsRail;
    private List<BrowseTileView> _collectionTiles = [];
    private ItemCollectionsRow? _collections;
    private CancellationTokenSource? _collectionsLoad;
    private bool _collectionsShown;

    private async Task LoadCollectionsAsync(ItemDetail detail)
    {
        _collectionsLoad?.Cancel();
        _collectionsLoad?.Dispose();
        var load = _collectionsLoad = new CancellationTokenSource();
        if (!ItemCollections.Asks(detail.Type) || Session.Client is not { } client) return;
        try
        {
            var row = await client.Detail.CollectionsAsync(detail, load.Token);
            if (!load.IsCancellationRequested && _active && _detail?.ContentId == detail.ContentId) ShowCollections(row);
        }
        catch (OperationCanceledException) when (load.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            // TvItemDetailViewModel.loadCollections: a failed read keeps the row on screen (none on a first load).
            Log.Error("Detail collections", ex);
        }
    }

    /// <summary>
    /// TvItemCollectionsRowSection: the collection's name or "Also in" over one of two rails. A read that keeps the same
    /// cards updates them in place, so focus and the rail's position stay; one that changes them while the row has focus
    /// puts focus back on the same card, or on the rail.
    /// </summary>
    private void ShowCollections(ItemCollectionsRow? row)
    {
        var focused = FocusManager.GetFocusedElement() as DependencyObject;
        var hadFocus = _collectionsShown && IsWithin(focused, CollectionsSection);
        if (row is null)
        {
            // The row went away under focus: go to the section above it, as Up would.
            if (hadFocus) MoveSectionFocus(focused, FocusNavigationDirection.Up);
            _collections = null;
            CollectionsSection.ItemsSource = _collectionTiles = [];
            _collectionsRail.Remembered = null;
            PlaceCollectionsSection(false);
            return;
        }

        var previous = _collections;
        _collections = row;
        CollectionsSection.Title = row.Title;
        if (previous is not null && previous.IsPreview == row.IsPreview
            && previous.Cards.Select(card => card.ContentId).SequenceEqual(row.Cards.Select(card => card.ContentId), StringComparer.Ordinal))
        {
            // The same cards: refresh what RelatedTemplate binds one way (watched, episodes left), keeping the art it shows.
            var views = _collectionTiles.OfType<CardView>().ToList();
            for (var index = 0; index < views.Count && index < row.Cards.Count; index++)
            {
                var shown = views[index].Card;
                var card = row.Cards[index];
                if (shown.Flags != card.Flags || shown.EpisodesLeft != card.EpisodesLeft) views[index].UpdateCard(card with { ImageUrl = shown.ImageUrl });
            }

            PlaceCollectionsSection(true);
            return;
        }

        var memory = new FocusMemory();
        RememberRail(memory, CollectionsZone, _collectionsRail,
            _collectionsRail.ItemAtSource(focused) ?? _collectionsRail.Remembered, hadFocus);
        var oldCards = previous?.IsPreview == row.IsPreview
            ? _collectionTiles.OfType<CardView>().ToLookup(card => card.Key, StringComparer.Ordinal)
            : null;
        _collectionTiles = row.Cards.Select(card =>
        {
            var view = oldCards?[card.ContentId].FirstOrDefault();
            if (view is null) return DetailPoster(card, row.Title, hasCardMenu: !row.IsPreview);
            view.UpdateCard(card);
            return view;
        }).Cast<BrowseTileView>().ToList();
        if (row.IsPreview)
            _collectionTiles.Add(new CollectionExploreAllView(DetailPosterWidth, DetailPosterHeight));

        CollectionsSection.ItemsSource = _collectionTiles;
        PlaceCollectionsSection(true);
        var target = PlaceRememberedRail(memory, CollectionsZone, _collectionsRail);
        if (hadFocus)
        {
            UpdateLayout();
            _collectionsRail.FocusItem(target, FocusState.Keyboard);
        }
    }

    /// <summary>
    /// TVSeriesDetailView.swift:302-309 places Collections after Cast. The XAML declares the movie order
    /// (TVMovieDetailView.swift:121-139). Only add Collections when it has cards, since StackPanel.Spacing counts
    /// collapsed children.
    /// </summary>
    private void PlaceCollectionsSection(bool shown)
    {
        var children = SupportingSections.Children;
        var index = children.IndexOf(CollectionsSection);
        _collectionsShown = shown;
        if (!shown)
        {
            if (index >= 0)
            {
                children.RemoveAt(index);
                UpdateV2SupportingGaps();
            }
            return;
        }

        var afterCast = _detail?.IsSeries == true;
        if (index >= 0 && (afterCast
            ? index == children.IndexOf(CastSection) + 1
            : index == children.IndexOf(SimilarSection) - 1)) return;

        if (index >= 0) children.RemoveAt(index);
        var target = afterCast ? children.IndexOf(CastSection) + 1 : children.IndexOf(SimilarSection);
        children.Insert(target, CollectionsSection);
        UpdateV2SupportingGaps();
    }

    private bool IsCollectionsItem(object item) =>
        item is BrowseTileView tile && _collectionTiles.Contains(tile);

    /// <summary>
    /// TvAppNavigation.kt onOpenCollection / onCollectionItem: Explore all and "Also in" cards open their collection; a
    /// preview title opens with no library, since a collection's titles can live in other libraries. Back lands on the
    /// card that opened the page (TvItemDetailScreen.kt recordReturn).
    /// </summary>
    private void OpenCollectionsItem(object item)
    {
        if (_collections is not { } row || Session.Client is not { } client) return;
        switch (item)
        {
            case CollectionExploreAllView when row.Collection is { } collection:
                OpenCollection(row, collection, item, client);
                break;
            case CardView { Card: { IsCollection: true } card }:
                OpenCollection(row, card, item, client);
                break;
            case CardView { Card: var card }:
                RecordReturnRail(CollectionsZone, _collectionsRail, item);
                var (page, parameter) = DetailRoute.Target(card.ContentId, card.Type, card.ContentId);
                NavigateWithReturn(page, parameter);
                break;
        }
    }

    private void OpenCollection(ItemCollectionsRow row, MediaCard collection, object item, SiloClient client)
    {
        RecordReturnRail(CollectionsZone, _collectionsRail, item);
        var source = row.Open(collection, client.LibraryBrowse);
        NavigateWithReturn(GridPages.For(source), new CatalogGridEntry(source, client));
    }
}
