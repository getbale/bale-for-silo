using System.Runtime.CompilerServices;
using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;

namespace Bale.Core.Tests;

public sealed class PlaybackMenuTests
{
    private sealed class Menu : IPlaybackMenuTree
    {
        internal int Tears;
        internal int Rebuilds;
        internal bool HasTree = true;
        public void TearDownForPlayback() { Tears++; HasTree = false; }
        internal void Rebuild() { if (HasTree) return; HasTree = true; Rebuilds++; }
    }

    [Fact]
    public void OnlyTakeoverDropsMenusAndReturnRebuildsOnlyThePageBeingShown()
    {
        var state = new PlaybackMenuState();
        var home = new Menu();
        var detail = new Menu();
        state.Register(home);
        state.Register(detail);
        // Ordinary Home -> Detail -> Settings -> Back keeps the existing trees.
        for (var i = 0; i < 4; i++) state.NavigationChanged(player: false);
        Assert.Equal(0, home.Tears);
        Assert.Equal(0, detail.Tears);
        // Navigation/fade into Player has not yet taken over.
        state.NavigationChanged(player: true);
        Assert.True(home.HasTree);
        state.TakeOver(teardown: true);
        Assert.False(home.HasTree);
        Assert.False(detail.HasTree);
        // Retry, replan and the next episode (a new PlayerPage) keep the same hidden-menu lifetime.
        state.Restore(home.Rebuild);
        state.NavigationChanged(player: true);
        state.TakeOver(teardown: true);
        state.Restore(detail.Rebuild);
        Assert.Equal((1, 0), (home.Tears, home.Rebuilds));
        Assert.Equal((1, 0), (detail.Tears, detail.Rebuilds));
        // Back, ended without auto-play, failed advance -> Back all navigate to a non-player.
        state.NavigationChanged(player: false);
        Assert.False(home.HasTree);
        state.Restore(detail.Rebuild);
        Assert.True(detail.HasTree);
        Assert.False(home.HasTree);
        state.Restore(home.Rebuild);
        Assert.True(home.HasTree);
        Assert.Equal(1, home.Rebuilds);
        state.TakeOver(teardown: true);
        Assert.Equal(2, home.Tears);
    }

    [Fact]
    public void SuspendResumeToRetryNeverOpensTheMenuGate()
    {
        var state = new PlaybackMenuState();
        var art = new UiResidencyState();
        var home = new Menu();
        state.Register(home);
        state.TakeOver(teardown: true);
        art.Release(UiResidencyReason.Playback);
        art.Release(UiResidencyReason.Background);
        art.Resume(UiResidencyReason.Background);
        state.Restore(home.Rebuild);
        Assert.True(state.IsPlayback);
        Assert.False(home.HasTree);
        Assert.Equal(0, home.Rebuilds);
        state.NavigationChanged(player: false); // Back from Retry
        art.Resume(UiResidencyReason.Playback);
        state.Restore(home.Rebuild);
        Assert.True(home.HasTree);
    }

    [Fact]
    public void AblationKeepsTodaysTreesForTheEntirePlaybackEvenIfTheSwitchChanges()
    {
        var state = new PlaybackMenuState();
        var menu = new Menu();
        state.Register(menu);
        state.TakeOver(teardown: false);
        Assert.True(menu.HasTree);
        state.TakeOver(teardown: true);
        Assert.True(menu.HasTree);
        state.NavigationChanged(player: false);
        state.TakeOver(teardown: true);
        Assert.False(menu.HasTree);
    }

    private sealed class BrokenMenu : IPlaybackMenuTree
    {
        public void TearDownForPlayback() => throw new InvalidOperationException();
    }

    [Fact]
    public void AnAbandonedMenuIsNotRootedAndOneBadTreeDoesNotPreventOtherTeardowns()
    {
        var failures = 0;
        var state = new PlaybackMenuState(_ => failures++);
        var weak = RegisterUnowned(state);
        GC.Collect();
        GC.WaitForPendingFinalizers();
        GC.Collect();
        Assert.False(weak.TryGetTarget(out _));
        var broken = new BrokenMenu();
        var menu = new Menu();
        state.Register(broken);
        state.Register(menu);
        state.TakeOver(teardown: true);
        Assert.Equal(1, failures);
        Assert.False(menu.HasTree);
        GC.KeepAlive(broken);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static WeakReference<Menu> RegisterUnowned(PlaybackMenuState state)
    {
        var menu = new Menu();
        state.Register(menu);
        return new(menu);
    }

    private static MediaRow Row(string id, params string[] keys) => new(id, id, "recently_added", false, CardShape.Poster,
        keys.Select(key => new MediaCard(key, "movie", key, null, null, null, null, null, null, null, null, null, null, [], null, null, null)).ToList());

    [Fact]
    public void DetailReceiptRecordsActualTeardownAndItsIdentityBasedRailMemoryIsDataOnly_RT_3_RT_7()
    {
        var receipt = new PlaybackTreeReturn();
        Assert.False(receipt.TakeRebuild());
        receipt.TornDown = true;
        Assert.True(receipt.TakeRebuild());
        Assert.False(receipt.TakeRebuild());
        var memory = new FocusMemory();
        var layout = RailSlotLayout.HomeLandscape;
        memory.RememberRail("episodes", "ep-c", 4, 1, layout, focused: true);
        memory.RememberRail("cast", "person-c", 3, 1, layout, focused: false);
        var saved = new DetailTreeView(120, 32, memory);
        Assert.Equal("episodes", saved.Cards.FocusedZone);
        Assert.Equal(new FocusMemoryPosition(3, 1, 2 * layout.Pitch),
            saved.Cards.ResolveRail("episodes", ["ep-x", "ep-a", "ep-b", "ep-c", "ep-d", "ep-e"], layout));
        Assert.Equal(new FocusMemoryPosition(3, 2, layout.Pitch),
            saved.Cards.ResolveRail("cast", ["person-a", "person-b", "person-d", "person-e", "person-f"], layout));
        Assert.Equal(120, saved.VerticalOffset);
        Assert.Equal(32, saved.SeasonOffset);
    }

    [Fact]
    public void DetailStartsPlaybackProgressRefreshBeforeTheReturnFade()
    {
        static string Source(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", file));
        var detail = Source("DetailPage.Player.cs");
        var frame = Source("Services/PageFrame.xaml.cs");
        Assert.Contains("var refresh = RefreshAfterPlaybackAsync(playback, owner, client, Current);", detail);
        Assert.Contains("refresh = Task.WhenAll(refresh, RefreshEpisodesAfterPlaybackAsync(", detail);
        Assert.Contains("await refresh.WaitAsync(refreshBudget, cancellation);", detail);
        Assert.DoesNotContain("WhenTransitionSettledAsync()", detail);
        Assert.Contains("await returningDetail.PreparePlaybackReturnAsync(Fade, cancellation);", frame);
        Assert.DoesNotContain("RefreshAfterPlaybackAsync(playback)", Source("DetailPage.Sections.cs"));
    }

    [Fact]
    public void ProductionWiringTearsDownAfterFadeBeforePlayerAllocationAndRebuildsOnReturn()
    {
        static string Source(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", file));
        var player = Source("PlayerPage.xaml.cs");
        var fade = player.IndexOf("await pageFrame.WhenTransitionSettledAsync();", StringComparison.Ordinal);
        var enter = player.IndexOf("UiResidency.EnterPlayback();", StringComparison.Ordinal);
        Assert.True(fade >= 0 && fade < enter);
        Assert.True(enter < player.IndexOf("_resourceLease ??=", StringComparison.Ordinal));
        var residency = Source("Services/UiResidency.cs");
        Assert.True(residency.IndexOf("PlaybackMenus.TakeOver();", StringComparison.Ordinal)
            < residency.IndexOf("_ = PlaybackMemoryRelease.Shared.Schedule();", StringComparison.Ordinal));
        Assert.Contains("PlaybackMenus.NavigationChanged(content is PlayerPage);", residency);
        var frame = Source("Services/PageFrame.xaml.cs");
        Assert.True(frame.IndexOf("await FocusRetry.WhenSettledAsync(page, cancellation);", StringComparison.Ordinal)
            < frame.IndexOf("DebugServer.RecordDetailReturn(", StringComparison.Ordinal));
        var detail = Source("DetailPage.Memory.cs");
        Assert.Contains("RetireDetail(); // Also handles a deferred Unloaded", detail);
        Assert.Contains("PageContent.Children.Clear();", detail);
        Assert.Contains("Content = null;", detail);
        var detailSections = Source("DetailPage.Sections.cs");
        Assert.Contains("_pendingDetailReturn = saved.TreeView;", detailSections);
        Assert.Contains("RestoreDetailRailPositions(saved.TreeView.Cards);", detailSections);
        var preparePlaybackReturn = frame.IndexOf("await returningDetail.PreparePlaybackReturnAsync(Fade, cancellation);", StringComparison.Ordinal);
        Assert.True(preparePlaybackReturn >= 0 && preparePlaybackReturn < frame.IndexOf("restores.RestoreFocus();", StringComparison.Ordinal));
        var switches = new DebugReentrySwitches();
        Assert.True(switches.Enabled("playback-teardown"));
        Assert.Contains("const bool teardown = true;", Source("Services/PlaybackMenus.cs"));
    }
}
