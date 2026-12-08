using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using static System.StringComparison;

namespace Bale.Core.Tests;

/// <summary>Home's lazily built rows on return (docs/ui-memory.md, "Virtualized Home return") and its debug breakdown.</summary>
public sealed class HomeRowVirtualizationTests
{
    private static MediaCard Card(string id, string? subtitle = "2024", string type = "movie") =>
        new(id, type, id, subtitle, null, null, null, null, null, null, null, null, null, [], null, null, null);

    private static MediaRow Row(string id, CardShape shape = CardShape.Poster, bool seeAll = false, params MediaCard[] cards) =>
        new(id, seeAll ? "For You" : id, seeAll ? "for_you" : "recently_added", false, shape,
            cards.Length > 0 ? cards : [Card($"{id}-1"), Card($"{id}-2")])
        {
            ExploreSource = seeAll ? new SectionBrowseSource(id, "For You") : null,
        };

    // Continue Watching (landscape) on top, then poster rows: 195.5 / 222.5 epx tall, 200.5 / 227.5 apart.
    private static readonly double[] Heights = Enumerable.Range(0, 12).Select(i => i == 0 ? 195.5 : 222.5).ToArray();
    private static readonly double[] RailTops = Enumerable.Repeat(32d, 12).ToArray();

    [Fact]
    public void RowHeightsFollowSkylineGeometryAndMeasuredHeightsWin()
    {
        var poster = Row("recent", CardShape.Poster, false, Card("p1"));
        var noSubtitle = Row("nosub", CardShape.Poster, false, Card("n1", null));
        var landscape = Row("continue", CardShape.Landscape, false, Card("c1", "Pilot", "episode"));
        var square = Row("books", CardShape.Poster, false, Card("b1", type: "audiobook"));

        // Header line 22, gap 10, rail insets 7 + 7, 132 art, 11 caption gap, caption 15 + 2 + 13 (D10 tvOS sizes).
        Assert.Equal(32, HomeRowVirtualization.EstimateRailTop, 3);
        Assert.Equal(219, HomeRowVirtualization.EstimateInnerRowHeight(poster), 3);
        // StackPanel.Spacing keeps the 2 epx line gap for a collapsed subtitle (AGENTS.md).
        Assert.Equal(206, HomeRowVirtualization.EstimateInnerRowHeight(noSubtitle), 3);
        // The progress icon fits the shared title line; 109 epx art and a 7 epx caption gap.
        Assert.Equal(192, HomeRowVirtualization.EstimateInnerRowHeight(landscape), 3);
        // Square audiobook covers are 88 epx.
        Assert.Equal(175, HomeRowVirtualization.EstimateInnerRowHeight(square), 3);

        var resolved = HomeRowVirtualization.ResolveInnerRowHeights([landscape, poster, noSubtitle],
            new Dictionary<string, HomeRowHeight>
            {
                ["continue"] = new(HomeRowVirtualization.Geometry(landscape), 199.5),
                ["recent"] = new(HomeRowVirtualization.Geometry(poster), 0),
            });
        Assert.Equal([199.5, 219, 206], resolved.Select(height => Math.Round(height, 2)));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void ARebuiltRowKeepsItsCurrentShapeAndPitchWhenCardsRealize(bool v2)
    {
        var tokens = v2 ? LayoutTokens.Xbox : null;
        var poster = Row("row", CardShape.Poster);
        var wide = poster with { Shape = CardShape.Landscape };
        var old = new Dictionary<string, HomeRowHeight>
        {
            ["row"] = new(HomeRowVirtualization.Geometry(poster, layout: tokens), 400),
        };
        var height = Assert.Single(HomeRowVirtualization.ResolveInnerRowHeights([wide], old, tokens));
        var model = new RowView(wide, realize: false, placeholderHeight: height, layout: tokens);
        var slots = tokens is null ? RailSlotLayout.HomeLandscape
            : RailSlotLayout.FromTokens(tokens, tokens.Wide);
        Assert.Equal(slots.CardWidth, model.CardWidth);
        Assert.Equal(slots.CardHeight, model.CardHeight);
        Assert.Equal(height, model.MinimumHeight);
        Assert.True(height < 400);

        model.Realize();
        Assert.Equal(height, model.MinimumHeight);
        Assert.All(model.Cards, tile =>
        {
            var card = Assert.IsType<CardView>(tile);
            Assert.Equal(slots.CardWidth, card.Width);
            Assert.Equal(slots.CardHeight, card.Height);
        });
    }

    [Theory]
    [InlineData(CardShape.Poster, 88, 132)]
    [InlineData(CardShape.Landscape, 196, 109)]
    public void ExploreAllOccupiesTheLastSlotAndArtworkDecodesAtCardWidth(CardShape shape, int width, double height)
    {
        var layout = HomeRowVirtualization.SlotLayout(shape);
        var cards = Enumerable.Range(1, layout.VisibleSlots)
            .Select(i => Card($"item-{i}") with { ImageUrl = new Uri("art", UriKind.Relative) })
            .ToArray();
        var row = new RowView(Row("section", shape, seeAll: true, cards));
        Assert.Equal(layout.VisibleSlots + 1, row.Cards.Count);
        var card = Assert.IsType<CardView>(row.Cards[0]);
        Assert.Equal(width, card.Width);
        Assert.Equal(height, card.Height);
        Assert.Equal(width, card.Image?.Width);

        var end = Assert.IsType<ExploreAllView>(row.Cards[^1]);
        Assert.Equal(width, end.Width);
        Assert.Equal(height, end.Height);
        Assert.Equal(0, layout.ScrollOffset(layout.VisibleSlots - 1, row.Cards.Count, currentOffset: 0));
        var offset = layout.ScrollOffset(row.Cards.IndexOf(end), row.Cards.Count, currentOffset: 0);
        Assert.Equal(layout.Pitch, offset);
        Assert.Equal(layout.FrameEnd, layout.FrameStart + layout.VisibleSlots * layout.Pitch + end.Width - offset);
    }

    [Theory]
    [InlineData(CardShape.Poster)]
    [InlineData(CardShape.Landscape)]
    public void AReturnPutsTheRowBackOnItsSavedEndWithExploreAllCounted(CardShape shape)
    {
        // 0.2.882: 20 cards and Explore all, focus on card 18 with Explore all in the last slot.
        var layout = HomeRowVirtualization.SlotLayout(shape);
        var cards = Enumerable.Range(1, 20).Select(i => Card($"item-{i}")).ToArray();
        var source = Row("picks", shape, seeAll: true, cards);
        var saved = layout.MaxOffset(21);
        // The tree snapshot keeps the rail's offset on its grid, the end tile counted (Rail.CaptureSlotOffset).
        var left = new RowView(source);
        Assert.Equal(21, left.Cards.Count);
        Assert.IsType<ExploreAllView>(left.Cards[^1]);
        Assert.Equal(saved, layout.SnapOffset(left.Cards.Count, saved));

        // The rebuilt row remembers card 18 and goes back to the saved end, card 18 still showing where it was.
        var key = BrowseFocus.CardKey(source, cards[17]);
        var rows = new List<RowView> { new(source) };
        var view = new BrowseTreeView(new BrowseReturnTarget("picks", key, 0, 17), new Dictionary<string, string> { ["picks"] = key },
            new Dictionary<string, double> { ["picks"] = saved }, 0, null);
        Assert.NotNull(BrowseTreeRestore.Restore(rows, view));
        var row = rows[0];
        var index = row.Cards.IndexOf(row.LastFocused!);
        Assert.Equal(17, index);
        Assert.Equal(saved, layout.RestoreOffset(view.RowOffsets["picks"], index, row.Cards.Count, scrollableWidth: saved));
        // Counted without the end tile the offset lies a pitch past the row's end: the return waits rather than clamp.
        Assert.Null(layout.RestoreOffset(saved, index, row.Cards.Count - 1, scrollableWidth: saved - layout.Pitch));
    }

    [Fact]
    public void OnlyRailsTheViewportShowsAreBuiltNowAndTheRowsBeyondThemNext()
    {
        // Top of Home: Continue Watching and the next row's rail (its posters' tops) show.
        Assert.Equal(new RowRealizationWindow(0, 1), HomeRowVirtualization.VisibleRails(Heights, RailTops, 0, 270));
        Assert.Equal([0, 1], HomeRowVirtualization.RowsToBuild(Heights, RailTops, 0, 270, 0, buffer: 0));
        Assert.Equal([0, 1, 2], HomeRowVirtualization.RowsToBuild(Heights, RailTops, 0, 270, 0, buffer: 1));

        // Row 3 pinned under the marquee: the next row's shorter header and gap now leave part of its rail visible.
        var row3 = HomeRowVirtualization.EstimateRowTop(Heights, 3);
        Assert.Equal(200.5 + 2 * 227.5, row3, 3);
        Assert.Equal(new RowRealizationWindow(3, 4), HomeRowVirtualization.VisibleRails(Heights, RailTops, row3, 270));
        Assert.Equal([3, 4], HomeRowVirtualization.RowsToBuild(Heights, RailTops, row3, 270, 3, buffer: 0));
        // Then one beyond the visible rails, ordered by distance from the focused row.
        Assert.Equal([3, 4, 2, 5], HomeRowVirtualization.RowsToBuild(Heights, RailTops, row3, 270, 3, buffer: 1));

        // The last row clamps; a focused row away from the viewport is built as well, nearest to it first.
        var last = HomeRowVirtualization.EstimateRowTop(Heights, 11);
        Assert.Equal([11, 10], HomeRowVirtualization.RowsToBuild(Heights, RailTops, last, 270, 11, buffer: 1));
        Assert.Equal([8, 1, 0], HomeRowVirtualization.RowsToBuild(Heights, RailTops, 0, 270, 8, buffer: 0));
        // An unknown viewport is the 270 epx band; nothing to build without rows.
        Assert.Equal(new RowRealizationWindow(0, 1), HomeRowVirtualization.VisibleRails(Heights, RailTops, 0, 0));
        Assert.Empty(HomeRowVirtualization.RowsToBuild([], [], 0, 270, null, buffer: 1));
        Assert.True(HomeRowVirtualization.VisibleRails([], [], 0, 270).IsEmpty);
    }

    [Fact]
    public void AReturnOpensAtItsFocusedRowsTopInTheRebuiltStack()
    {
        var row3 = HomeRowVirtualization.EstimateRowTop(Heights, 3);
        Assert.Equal(row3, HomeRowVirtualization.ReturnVerticalOffset(Heights, 3, savedOffset: row3));
        // A row added above the focused one moved it: the page follows it rather than the saved offset.
        Assert.Equal(row3, HomeRowVirtualization.ReturnVerticalOffset(Heights, 3, savedOffset: 478));
        Assert.Equal(0, HomeRowVirtualization.ReturnVerticalOffset(Heights, 0, savedOffset: 500));
        Assert.Equal(0, HomeRowVirtualization.ReturnVerticalOffset(Heights, null, savedOffset: 500));
        Assert.Equal(HomeRowVirtualization.EstimateRowTop(Heights, 11), HomeRowVirtualization.ReturnVerticalOffset(Heights, 40, 0));
        // The re-entry "rail" ablation keeps the saved offset as it was.
        Assert.Equal(412, HomeRowVirtualization.ReturnVerticalOffset(Heights, 3, savedOffset: 412, keepSavedOffset: true));
    }

    [Fact]
    public void CompactLandingAlignsEveryHeadingAndKeepsNeighboursOutAtEveryPinAndReturn()
    {
        // The compact preview's landing page (docs/design-review.md, "Detail first screen"): every pinned row, the first
        // screen's included, puts its heading on the landing line with its neighbours off screen. Home's lazy return builds
        // just that row first. Heights are the Skyline estimates the return falls back to.
        var preview = DetailSeriesLayoutTests.CompactPreview();
        var screen = preview.Screen;
        MediaRow[] rows =
        [
            Row("continue", CardShape.Landscape, false, Card("c1", "S01E02 • Pilot", "episode")),
            Row("recent", CardShape.Poster, true, Card("r1"), Card("r2")),
            Row("books", CardShape.Poster, false, Card("b1", type: "audiobook")),
            Row("collections", CardShape.Poster, false, Card("k1", null, "collection")),
            Row("next", CardShape.Landscape, false, Card("n1", null, "episode")),
            Row("picks", CardShape.Poster, false, Card("p1")),
        ];
        var heights = rows.Select(row => HomeRowVirtualization.EstimateInnerRowHeight(row)).ToArray();
        var leads = rows.Select(preview.LandingLeadGap).ToArray();
        var railTops = Enumerable.Repeat(HomeRowVirtualization.EstimateRailTop, rows.Length).ToArray();
        var gap = preview.LandingRowGap;
        var viewport = screen.CanvasHeight - screen.LandingRowsTop;
        Assert.All(leads, lead => Assert.Equal(screen.LandingHeadingTop - screen.LandingRowsTop, lead));

        for (var i = 0; i < rows.Length; i++)
        {
            var offset = HomeRowVirtualization.ReturnVerticalOffset(heights, i, savedOffset: 0, keepSavedOffset: false,
                gap, leads[0], leads[i]);
            double ScreenTop(int row) => screen.LandingRowsTop + HomeRowVirtualization.EstimateRowTop(heights, row, gap, leads[0]) - offset;

            Assert.Equal(screen.LandingHeadingTop, ScreenTop(i));
            Assert.True(ScreenTop(i) + heights[i] <= screen.FirstRowBottom);
            // The next row's heading stays below the canvas; the row above ends at the viewport's top or above it.
            if (i + 1 < rows.Length) Assert.True(ScreenTop(i + 1) >= screen.CanvasHeight);
            if (i > 0) Assert.True(ScreenTop(i - 1) + heights[i - 1] <= screen.LandingRowsTop);

            Assert.Equal(new RowRealizationWindow(i, i),
                HomeRowVirtualization.VisibleRails(heights, railTops, offset, viewport, gap, leads[0]));
            Assert.Equal([i], HomeRowVirtualization.RowsToBuild(heights, railTops, offset, viewport, i, buffer: 0, gap, leads[0]));
            Assert.Equal(new[] { i, i + 1, i - 1 }.Where(row => row >= 0 && row < rows.Length),
                HomeRowVirtualization.RowsToBuild(heights, railTops, offset, viewport, i, buffer: 1, gap, leads[0]));
        }

        // The first screen is offset 0, and the last row pins without any trailing padding: its own gap holds it.
        Assert.Equal(0, HomeRowVirtualization.ReturnVerticalOffset(heights, 0, 0, false, gap, leads[0], leads[0]));
        var extent = HomeRowVirtualization.EstimateRowTop(heights, rows.Length, gap, leads[0]);
        Assert.True(HomeRowVirtualization.ReturnVerticalOffset(heights, rows.Length - 1, 0, false, gap, leads[0], leads[^1])
            <= extent - viewport);
    }

    [Fact]
    public void AWaitingRowHoldsItsHeightAndRemembersItsCardUntilBuilt()
    {
        var media = Row("recent", CardShape.Poster, false, Card("m1"), Card("m2"), Card("m3"));
        var row = new RowView(media, realize: false, placeholderHeight: 220);
        Assert.False(row.IsRealized);
        Assert.Empty(row.Cards);
        Assert.Equal(Visibility.Collapsed, row.RailVisibility);
        Assert.Equal(220, row.MinimumHeight);
        Assert.Equal(220, row.KnownHeight);

        // A quiet refresh updates a waiting row's data, never its cards; a measured height outlives it.
        row.NoteMeasuredHeight(222.5);
        row.Update(media with { Title = "Recently Added Movies" });
        Assert.False(row.IsRealized);
        Assert.Empty(row.Cards);
        Assert.Equal("Recently Added Movies", row.Title);
        Assert.Equal(222.5, row.MinimumHeight);

        // Restoring the dropped tree builds the focused row and leaves the others their remembered card.
        var focused = new RowView(Row("continue", CardShape.Landscape, false, Card("c1"), Card("c2")), realize: false, placeholderHeight: 194);
        var saved = new BrowseTreeView(
            new BrowseReturnTarget("continue", "c2", 0, 1),
            new Dictionary<string, string> { ["continue"] = "c2", ["recent"] = "m2" },
            new Dictionary<string, double> { ["continue"] = 180, ["recent"] = 240 },
            VerticalOffset: 0,
            MarqueeKey: "c2");
        var restored = BrowseTreeRestore.Restore([focused, row], saved);
        Assert.NotNull(restored);
        Assert.True(focused.IsRealized);
        Assert.Equal("c2", restored.Value.Card.Key);
        Assert.False(row.IsRealized);
        Assert.Equal("m2", row.PendingFocusKey);
        Assert.Null(row.LastFocused);

        // Building it applies the remembered card while keeping the footprint; a second call does nothing.
        var notified = 0;
        row.PropertyChanged += (_, _) => notified++;
        Assert.True(row.Realize());
        Assert.False(row.Realize());
        Assert.Equal(1, notified);
        Assert.Equal(Visibility.Visible, row.RailVisibility);
        Assert.Equal(222.5, row.MinimumHeight);
        Assert.Equal(["m1", "m2", "m3"], row.Cards.Select(card => card.Key));
        Assert.Equal("m2", row.LastFocused?.Key);
        Assert.Null(row.PendingFocusKey);
    }

    [Fact]
    public void ReturnBreakdownPhasesAddUpToTheTotal()
    {
        long now = 1_000;
        var timing = new DebugHomeReturnTiming(() => now, frequency: 1_000); // one tick per millisecond
        Assert.Null(timing.Complete(5));

        timing.Begin();
        now = 1_180;
        timing.RecordRowsRebuilt(started: 1_100, realized: 2, total: 12, cards: 40);
        timing.RecordDecode(started: 1_150);
        now = 1_250;
        timing.RecordLayoutPass();
        now = 1_300;
        timing.MarkLoaded();
        now = 1_400;
        timing.MarkPrepareStart();
        now = 1_450;
        timing.RecordLayoutCall(started: 1_400);
        now = 1_470;
        timing.RecordScroll(started: 1_450);
        now = 1_480;
        timing.MarkFocusStart();
        now = 1_500;
        timing.RecordRowBuilt(started: 1_480, cards: 20);
        now = 1_502;
        timing.RecordRailAttach(started: 1_500);
        now = 1_510;
        timing.MarkFocused(containers: 34);
        now = 1_520;
        timing.MarkFocused(containers: 99);
        now = 1_540;
        timing.RecordLayoutCall(started: 1_520);
        timing.MarkPrepareEnd();
        now = 1_600;
        timing.RecordLayoutPass();
        now = 1_700;

        Assert.Equal(
            "total=700ms loaded=300ms wait=100ms prepare=140ms settle=160ms | rowData=100ms(rows=3/12,cards=60) decode=30ms(1) "
            + "layout=70ms(calls=2,passes=2) firstLayout=70ms containers=34 rails=2ms(1) scroll=20ms focus=30ms",
            timing.Complete(700));
        Assert.False(timing.IsActive);
        Assert.Null(timing.Complete(700));

        // A cached return (home-tree=on) builds nothing; a missing mark reads 0 and the next phase starts earlier.
        timing.Begin();
        now = 1_900;
        Assert.Equal(
            "total=200ms loaded=0ms wait=0ms prepare=0ms settle=200ms | rowData=0ms(rows=0/0,cards=0) decode=0ms(0) "
            + "layout=0ms(calls=0,passes=0) firstLayout=0ms containers=n/a rails=0ms(0) scroll=0ms focus=0ms",
            timing.Complete(200));

        timing.Begin();
        timing.Cancel();
        timing.MarkLoaded();
        Assert.Null(timing.Complete(100));
    }

    [Fact]
    public void HomeBuildsRowsLazilyAndTheBreakdownStaysInDebugBuilds()
    {
        var xaml = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-xaml", "BrowsePage.xaml"));
        Assert.Contains("MinHeight=\"{x:Bind MinimumHeight, Mode=OneWay}\"", xaml);
        Assert.Contains("CardsVisibility=\"{x:Bind RailVisibility, Mode=OneWay}\"", xaml);

        var browse = Source("BrowsePage.xaml.cs");
        var tree = Source("BrowsePage.Tree.cs");
        var home = Source("BrowsePage.Home.cs");
        // Scrolling builds what its destination shows; a rail attaches once, when its row has cards.
        Assert.Contains("RowsScroller.ViewChanging += OnRowsViewChanging;", browse);
        Assert.Contains("RowsScroller.ViewChanged += OnRowsViewChanged;", browse);
        Assert.Contains("if (!shelf.IsAttached && row.IsRealized)", browse);
        Assert.Contains("FindChild<MediaRail>(container) is { IsAttached: false } shelf", tree);
        foreach (var handler in new[] { "private void OnRowsViewChanging(", "private void OnRowsViewChanged(", "private void BuildNextRowAhead(" })
            Assert.Contains("catch (Exception ex)", Section(tree, handler, "\n    }\n"));
        // Focus positions a rail itself: a waiting offset goes before the return/refresh guard.
        var cardFocus = Section(browse, "private void OnCardFocus(", "private void OnRowsKeyDown(");
        Assert.True(cardFocus.IndexOf("_pendingRowOffsets?.Remove(", Ordinal) < cardFocus.IndexOf("if (_updatingRows || _returning)", Ordinal));
        // A return builds what it shows and holds the rows beyond until its focus has settled.
        var rebuild = Section(tree, "private bool RebuildHomeRows(", "private void RestoreTreeOffsets()");
        Assert.Contains("_pendingVerticalOffset, RowsViewportHeight, focused, buffer: 0, LayoutV2.Tokens.GapMedium);", rebuild);
        Assert.Contains("_rowsAheadHeld = true;", rebuild);
        // The compact preview plans with its own row gap and the first row's lead gap, and every pin keeps a row
        // heading-aligned: Up/Down (PinRow), a return's re-read of the laid-out row and the reopening offset alike.
        Assert.Contains("!pinsRow, LayoutV2.Tokens.GapMedium);", rebuild);
        Assert.Contains("LayoutV2.Tokens.GapMedium);", Section(tree, "private IReadOnlyList<int> PlanRows(", "\n    }\n"));
        // Home's return re-reads the laid-out row through its focus memory (rail model phase 4: the legacy re-read is gone).
        Assert.Contains("if (RowPinOffset(index) is not { } top) return false;",
            File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", "BrowsePage.FocusMemory.cs")));
        Assert.Contains("RowPinOffset(index) is { } top", Section(browse, "private void PinRow(", "\n    }\n"));
        var focus = Section(home, "private async Task RestoreHomeFocusAsync()", "catch (Exception error)");
        Assert.True(focus.IndexOf("await FocusRetry.WhenSettledAsync(this, CancellationToken.None);", Ordinal)
            < focus.IndexOf("ReleaseRowsAhead();", Ordinal));
        Assert.True(focus.IndexOf("RestoreTreeOffsets();", Ordinal) < focus.IndexOf("FocusContent();", Ordinal));
        // Every Browse row is a rail view (phase 6): its offset comes back at once from the model, no ScrollViewer to wait for.
        Assert.DoesNotContain("TryRestoreRailOffset(", tree);

        // The breakdown is debug-server only, and only the root frame's Back to the shell starts one.
        foreach (var file in new[] { "BrowsePage.xaml.cs", "BrowsePage.Tree.cs", "Services/PageFrame.xaml.cs", "Services/Artwork.cs" })
        {
            var source = Source(file);
            Assert.Contains("DebugHomeReturnTiming", source);
            Assert.DoesNotContain("DebugHomeReturnTiming", DebugShellCacheTests.ReleaseView(source));
        }
        var frame = Source("Services/PageFrame.xaml.cs");
        var navigating = Section(frame, "private void OnNavigating(", "private void OnNavigated(");
        Assert.True(navigating.IndexOf("ReferenceEquals(Window.Current?.Content, this)", Ordinal)
            < navigating.IndexOf("DebugHomeReturnTiming.Shared.Begin();", Ordinal));
        Assert.Contains("DebugHomeReturnTiming.Shared.Complete(elapsedMs)", Source("Services/DebugServer.Navigation.cs"));
    }

    [Fact]
    public void AReturnShowsTheSavedSlotOffsetBeforeItsCardTakesFocusAndDrawsTheFocusTreatment()
    {
        // Rail.cs's slot machinery (holds, drift repair, slot snapshots) is gone: every card row is a rail view (phase 7).
        var rail = Source("Services/Rail.cs");
        foreach (var gone in new[] { "SlotLayout", "_place", "_hold", "_driftRepairs", "TrySetSlotOffset(", "ScrollToSlot(", "CaptureSlotOffset(", "Depart(" })
            Assert.DoesNotContain(gone, rail);
        Assert.False(File.Exists(Path.Combine(AppContext.BaseDirectory, "xbox-src", "Services", "RailSlotHold.cs")));
        // Chips and stock lists still pin and centre on focus.
        var gotFocus = Section(rail, "private void OnGotFocus(", "private void OnLostFocus(");
        Assert.Contains("if (Pin) PinToStart(element);", gotFocus);
        Assert.Contains("else if (Center) CenterOn(element);", gotFocus);
        // Every way a Browse page leaves fixes its return focus first: card presses, Settings, profile switches and tab changes
        // all pause through PauseHomeForNavigation (before its Home-only part), the rest when it releases its presentation.
        // Its rows are rail views (phase 3): their offsets are the model's, so nothing departs per row.
        var pause = Section(Source("BrowsePage.Home.cs"), "internal void PauseHomeForNavigation(", "private void OnHomeVisibilityChanged(");
        Assert.True(pause.IndexOf("FixDepartFocus();", Ordinal) < pause.IndexOf("if (!IsHome) return;", Ordinal));
        Assert.True(Section(Source("BrowsePage.xaml.cs"), "private void ReleaseBrowsePresentation(", "public static string LibraryParameter(")
            .IndexOf("FixDepartFocus();", Ordinal) >= 0);
        Assert.DoesNotContain("rail.Depart();", Source("BrowsePage.Tree.cs"));
        Assert.DoesNotContain(".Depart();", Source("DetailPage.Sections.cs"));
        Assert.Contains("RestoreDetailRailPositions(saved.TreeView.Cards);", Source("DetailPage.Sections.cs"));
        Assert.Contains("rail.PlaceAt(position", Source("DetailPage.Memory.cs"));
        // The return's numbers reach navlog ("rail") in debug-server builds only.
        foreach (var file in new[] { "Controls/RailView.cs", "BrowsePage.RailView.cs", "BrowsePage.Tree.cs" })
        {
            Assert.Contains("DebugNote(", Source(file));
            Assert.DoesNotContain("DebugNote(", DebugShellCacheTests.ReleaseView(Source(file)));
        }
        Assert.Contains("DebugNavigationHistory.Shared.Add(\"rail\", line);", Source("Controls/RailView.cs"));

        var browse = Source("BrowsePage.xaml.cs");
        // A slot row's return is the rail view's: its saved offset is placed and its card bound and focused in one pass, with
        // its focus treatment put on (RestoreModelCardFocus). Every Browse row is a rail view since phase 6.
        var focus = Section(browse, "private void RestoreCardFocus(", "private void PrefetchAround(");
        Assert.Contains("RestoreModelCardFocus(modelView, last.Row, last.Card, preserveScroll)", focus);
        Assert.DoesNotContain("ListView", focus);
        var model = Section(Source("BrowsePage.RailView.cs"), "private bool RestoreModelCardFocus(", "\n    }\n}");
        Assert.True(model.IndexOf("RestoreModelOffset(_rows[rowIndex], view);", Ordinal) < model.IndexOf("view.FocusItem(card, FocusState.Programmatic)", Ordinal));
        Assert.Contains("ApplyTileFocus(container, focused: true);", model);
        var entry = Section(browse, "private bool TryFocusRow(", "private int? RowIndexOf(");
        Assert.True(entry.IndexOf("RestoreModelOffset(_rows[index], modelView);", Ordinal)
            < entry.IndexOf("modelView.FocusItem(modelView.Remembered, FocusState.Keyboard, animate: true)", Ordinal));
        // Redirects take the card's bound view in the rail view, never a panel scan by Content (e66e0f58).
        Assert.Contains("TreeModelView(last.Row)?.ContainerFor(last.Card) is { } bound", Section(browse, "private void OnRowsGettingFocus(", "private bool IsInRows("));
        Assert.DoesNotContain("ReferenceEquals(c.Content, last.Card)", browse);

        var tree = Source("BrowsePage.Tree.cs");
        // Every built rail view is put back at once (its extent is the model's).
        var restoreAll = Section(tree, "private void RestoreRailOffsets(", "/// <summary>Builds the rows whose rails show at");
        Assert.Contains("if (_rows[i].IsRealized && TreeModelView(i) is { } view) RestoreModelOffset(_rows[i], view);", restoreAll);
        Assert.DoesNotContain("FinishRailSetup(", tree);
        Assert.DoesNotContain("RailSettled(", tree);
    }

    private static string Source(string path) =>
        File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", path)).ReplaceLineEndings("\n");

    private static string Section(string text, string from, string to)
    {
        var start = text.IndexOf(from, Ordinal);
        Assert.True(start >= 0, from);
        var end = text.IndexOf(to, start + from.Length, Ordinal);
        Assert.True(end > start, to);
        return text[start..end];
    }
}
