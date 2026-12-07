using Bale.Core.Browse;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

public sealed partial class DetailPage
{
    private PlaybackTreeReturn? _playbackTreeReturn;
    private bool _playbackTreeTornDown;
    private DetailTreeView? _pendingDetailReturn;
    private string? _returnRail;
    private bool _restoringDetailFocus;
    private const string CastZone = "cast";
    private const string TrailersZone = "trailers";
    private const string CollectionsZone = "collections";
    private const string SimilarZone = "similar";

    internal async Task PrepareEntryArtworkAsync(CancellationToken cancellation)
    {
        // Warm the first visible rows when the Detail models are already available during
        // the transition. A slower Detail data read keeps its existing loading path.
        if (_detail is null) return;
        try { await UiResidency.PrepareVisibleDiskArtworkAsync(this, cancellation); }
        finally { _artworkOwner.PreparingFromDisk = false; }
    }

    private RailView AttachDetailRail(MediaRail section, string zone, RailSlotLayout v2, RailSlotLayout compact,
        Action<object> invoke, Action? enter = null)
    {
        var slots = UsesLayoutV2 ? v2 : CompactLayout ? compact : section.FixedCardSlots(LayoutV2.Tokens.Platform.Width);
        var rail = section.UseModelView(slots)!;
        section.AttachModel();
        rail.SuppressEntryRedirect = () => true;
        rail.Entered += () =>
        {
            if (_restoringDetailFocus) return;
            if (enter is null) AnchorSection(section);
            else enter();
        };
        rail.ItemInvoked += invoke;
        rail.ItemFocused += (container, _) => ApplyCardFocus(container, focused: true);
        rail.LostFocus += (_, args) => ApplyCardFocus(args.OriginalSource as ContentControl, focused: false);
#if DEBUG_SERVER
        rail.DebugName = zone;
        rail.OffsetChanged += () => rail.DebugNote("shown", "");
#endif
        return rail;
    }

    private (string Zone, RailView Rail)[] DetailRails() =>
        [(FocusMap.Episodes, _episodesRail), (CastZone, _castRail), (TrailersZone, _trailersRail),
         (CollectionsZone, _collectionsRail), (SimilarZone, _similarRail)];

    private static string DetailCardIdentity(object? card) => card switch
    {
        EpisodeView episode => episode.Episode.ContentId,
        CastView cast => cast.Member.PersonId ?? string.Empty,
        TrailerView trailer => trailer.Card.Key,
        BrowseTileView tile => tile.Key,
        _ => string.Empty, // Skeletons and cast without a server id use only the index hint.
    };

    private static void RememberRail(FocusMemory memory, string zone, RailView rail, object? card, bool focused)
    {
        var index = rail.IndexOf(card);
        if (index < 0) return;
        var slot = RailRealization.SlotOf(index, rail.Offset, rail.Layout.Pitch);
        memory.RememberRail(zone, DetailCardIdentity(card), index, slot, rail.Layout, focused);
    }

    private static object? PlaceRememberedRail(FocusMemory memory, string zone, RailView rail,
        int firstCard = 0, int? cardCount = null)
    {
        if (memory.ResolveRail(zone, rail.Cards.Select(DetailCardIdentity).ToArray(), rail.Layout) is not { } position
            || (cardCount ?? rail.Count) is not > 0) return null;
        var index = Math.Clamp(position.Index, firstCard, firstCard + (cardCount ?? rail.Count) - 1);
        rail.PlaceAt(position with { Index = index });
        var item = rail.CardAt(index);
        rail.Remembered = item;
#if DEBUG_SERVER
        rail.DebugNote("restore", $"card={index} slot={position.Slot}");
#endif
        return item;
    }

    private void RecordReturnRail(string zone, RailView rail, object card)
    {
        _returnPlaybackFocus = null;
        _returnRail = zone;
        rail.Remembered = card;
    }

    private DetailTreeView CaptureDetailTreeView()
    {
        var memory = new FocusMemory();
        foreach (var (zone, rail) in DetailRails())
            RememberRail(memory, zone, rail, rail.Remembered, zone == _returnRail);
        return new(PageScroller.VerticalOffset, FindChild<ScrollViewer>(Seasons)?.HorizontalOffset ?? 0, memory);
    }

    private void RestoreDetailRailPositions(FocusMemory memory)
    {
        foreach (var (zone, rail) in DetailRails())
        {
            if (rail == _episodesRail) PlaceRememberedRail(memory, zone, rail, _episodeStart, _episodeCount);
            else PlaceRememberedRail(memory, zone, rail);
        }
    }

    private void RestoreDetailPagePosition()
    {
        if (_pendingDetailReturn is not { } saved) return;
        UpdateLayout();
        StopSeasonScroll();
        StopSeasonTabMotions();
        FindChild<ScrollViewer>(Seasons)?.ChangeView(saved.SeasonOffset, null, null, true);
        PageScroller.ChangeView(null, saved.VerticalOffset, null, true);
        UpdateLayout();
    }

#if DEBUG_SERVER
    internal string DescribeFocusMemory()
    {
        var memory = CaptureDetailTreeView().Cards;
        var source = FocusManager.GetFocusedElement() as DependencyObject;
        var zone = DetailRails().FirstOrDefault(entry => entry.Rail.IndexAtSource(source) is not null).Zone;
        return XamlFocusRouter.DescribeMemory("Detail", memory, zone);
    }
#endif

    void IPlaybackMenuTree.TearDownForPlayback()
    {
        // The journal owns only DetailReturnEntry. This departing instance is terminal; Back constructs a new page.
        if (_active || _playbackTreeTornDown || _playbackTreeReturn is not { } receipt) return;
        // Close artwork and remove every rail ItemsSource, then sever the remaining hero/section/root
        // trees before decoder allocation. Usually Unloaded has already retired the page; repeat safely.
        RetireDetail(); // Also handles a deferred Unloaded after PageFrame removed its fade slot.
        Hero.Children.Clear();
        SupportingSections.Children.Clear();
        PageContent.Children.Clear();
        PageScroller.Content = null;
        Root.Children.Clear();
        Content = null;
        _playbackTreeTornDown = true;
        receipt.TornDown = true;
#if DEBUG_SERVER
        DebugUiMemory.State.Count(DebugUiCounter.PlaybackDetailDetached);
#endif
        Log.Info("Detail: tree detached (playback)");
    }

    private readonly UiResourceOwner _artworkOwner = new(ex =>
        Log.Info($"Detail art release hr=0x{unchecked((uint)ex.HResult):X8}"));
    private readonly CancellationTokenSource _pageWork = new();
    private readonly CancellationToken _pageCancellation;
    private readonly DispatcherTimer _logoGrace = new() { Interval = TimeSpan.FromMilliseconds(350) };

    private void OnDetailLoaded(object sender, RoutedEventArgs args)
    {
#if DEBUG_SERVER
        DebugDetailOpenTiming.Shared.At("loaded");
#endif
        if (_artworkOwner.IsClosed) return;
        if (CompactLayout)
        {
            if (_detail is { } detail) PublishCompactHero(detail);
            return;
        }
        try
        {
            Editorial.AttachTitleShadows();
            _art ??= new MaskedArt(ArtBox, detail: true);
            if (_detail?.BackdropUrl is { } pending) _art.Show(pending);
        }
        catch (Exception ex) { Log.Error("Detail art", ex); }
    }

    private void OnLogoGrace(object? sender, object args)
    {
        _logoGrace.Stop();
        if (TitleLogo.Opacity == 0) TextTitle.Opacity = 1;
    }

    private void OnLogoOpened(object sender, RoutedEventArgs args)
    {
#if DEBUG_SERVER
        DebugDetailOpenTiming.Shared.MarkArt(logo: true);
#endif
        _logoGrace.Stop();
        TitleLogo.Opacity = 1;
        TextTitle.Opacity = 0;
    }

    private void OnLogoFailed(object sender, ExceptionRoutedEventArgs args)
    {
#if DEBUG_SERVER
        DebugDetailOpenTiming.Shared.MarkArt(logo: true);
#endif
        _logoGrace.Stop();
        TextTitle.Opacity = 1;
    }

    private void OnDetailUnloaded(object sender, RoutedEventArgs args)
    {
        StopSeasonScroll();
        StopSeasonTabMotions();
        // Unloaded follows PageFrame's outgoing fade. A temporary unload of the active page is
        // reversible; navigation away is terminal because Detail uses data-only return entries.
        if (_active)
        {
            _art?.Dispose();
            _art = null;
            return;
        }
        RetireDetail();
    }

    private void RetireDetail()
    {
        if (_artworkOwner.IsClosed) return;
        var released = _artworkOwner.Close() + UiResidency.RetirePage(this);
        _art = null;
        if (!CompactLayout)
        {
            _logoGrace.Stop();
            _logoGrace.Tick -= OnLogoGrace;
            TitleLogo.ImageOpened -= OnLogoOpened;
            TitleLogo.ImageFailed -= OnLogoFailed;
            TitleLogo.Source = null;
        }

        // Retire the bounded pools and their bound artwork before the decoder allocates.
        Seasons.ItemsSource = null;
        _seasonsRail.Remembered = null;
        foreach (var section in new[] { CastSection, TrailersSection, CollectionsSection, SimilarSection })
            section.ItemsSource = null;
        foreach (var (_, rail) in DetailRails()) rail.Release();
        _episodeSeasons.Clear();
        DetailFacts.ItemsSource = null;
        _tabs.Clear();
        _selectedTab = null;
        _collectionTiles = [];
        _similarCards = [];
        _collections = null;
        _detail = null;
        _playEpisode = null;
        _nextUpPlaybackDetail = null;
        _lastFocused = null;
        _actionEntryTarget = null;
        _sectionLoad?.Dispose();
        _collectionsLoad?.Dispose();
        _pageWork.Dispose();
        Loaded -= OnDetailLoaded;
        Unloaded -= OnDetailUnloaded;
        Log.Info($"ui resources: detail retired {released}");
    }
}
