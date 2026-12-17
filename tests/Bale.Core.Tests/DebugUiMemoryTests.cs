using System.Runtime.CompilerServices;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public class DebugUiMemoryTests
{
    [Fact]
    public void RepeatedNavigationOfACachedPageCountsItsIdentityOnce()
    {
        var state = new DebugUiMemoryState();
        var home = new object();
        var detail = new object();
        state.Track(home, DebugUiObjectKind.Page);
        state.Track(home, DebugUiObjectKind.Page);
        state.Track(detail, DebugUiObjectKind.DetailPage);
        state.Track(detail, DebugUiObjectKind.DetailPage);
        Assert.Contains("live pages=2 Detail=1 Detail models=0 Detail created=1", state.Describe());
        GC.KeepAlive(home);
        GC.KeepAlive(detail);
    }

    [Fact]
    public void LifetimeDiagnosticsDoNotKeepPagesModelsOrArtRecipesAliveAfterGc()
    {
        var state = new DebugUiMemoryState();
        var targets = RegisterDepartedDetail(state);
        for (var i = 0; i < 2; i++)
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
        }
        Assert.All(targets, target => Assert.False(target.TryGetTarget(out _)));
        Assert.Equal("live pages=0 Detail=0 Detail models=0 Detail created=1; registered recipes images=0 surfaces=0 shadows=0 samples=0; cards=0/0 rows=0/0 bitmaps=0/0 shells=0/0 landings=0/0 (alive/created)", state.Describe());
    }

    [Fact]
    public void ActivityTotalsAndCreatedObjectsSurviveCollectionWithoutRootingTheObjects()
    {
        var state = new DebugUiMemoryState();
        var targets = RegisterCards(state);
        Parallel.For(0, 1000, _ => state.Count(DebugUiCounter.BitmapFill));
        state.Count(DebugUiCounter.ShadowCreated);
        state.Count(DebugUiCounter.ShadowDisposed);
        for (var i = 0; i < 2; i++)
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
        }
        Assert.All(targets, target => Assert.False(target.TryGetTarget(out _)));
        Assert.Contains("cards=0/1 rows=0/1 bitmaps=0/1 shells=0/0 landings=0/0 (alive/created)", state.Describe());
        Assert.Contains("bitmap-fill=1000", state.DescribeActivity());
        Assert.Contains("shadow-created=1 shadow-disposed=1", state.DescribeActivity());
    }

    [Fact]
    public void EveryCounterHasOneDistinctNameInEnumOrder()
    {
        var counters = Enum.GetValues<DebugUiCounter>();
        Assert.Equal(counters.Length, DebugUiMemoryState.CounterNames.Length);
        Assert.Equal(DebugUiMemoryState.CounterNames.Length, DebugUiMemoryState.CounterNames.Distinct().Count());
        // Each name is the enum member in kebab case, so a reordered or missing entry cannot mislabel a total.
        for (var i = 0; i < counters.Length; i++)
        {
            var kebab = string.Concat(counters[i].ToString().Select((c, index) =>
                char.IsUpper(c) ? (index > 0 ? "-" : "") + char.ToLowerInvariant(c) : c.ToString()));
            Assert.Equal(kebab, DebugUiMemoryState.CounterNames[i]);
        }
        var state = new DebugUiMemoryState();
        state.Count(DebugUiCounter.RailAttach);
        state.Count(counters[^1]);
        Assert.Contains(" rail-attach=1 ", state.DescribeActivity());
        Assert.EndsWith(DebugUiMemoryState.CounterNames[^1] + "=1", state.DescribeActivity());
        Assert.StartsWith("shell-return=0 home-read=0", state.DescribeActivity());
    }

    [Fact]
    public void ShellAndHomePagesCountAsPagesByIdentityAndGoAfterCollection()
    {
        var state = new DebugUiMemoryState();
        var targets = TrackShells(state);
        for (var i = 0; i < 2; i++)
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
        }
        Assert.All(targets, target => Assert.False(target.TryGetTarget(out _)));
        Assert.StartsWith("live pages=0 Detail=0", state.Describe());
        Assert.EndsWith("shells=0/2 landings=0/1 (alive/created)", state.Describe());
    }

    /// <summary>PageFrame tracks every navigation: a cached shell coming back is one identity, a fresh one (shell-cache=off) another.</summary>
    [MethodImpl(MethodImplOptions.NoInlining)]
    private static WeakReference<object>[] TrackShells(DebugUiMemoryState state)
    {
        var cached = new object();
        var fresh = new object();
        var home = new object();
        state.Track(cached, DebugUiObjectKind.ShellPage);
        state.Track(home, DebugUiObjectKind.LandingPage);
        state.Track(cached, DebugUiObjectKind.ShellPage);
        state.Track(fresh, DebugUiObjectKind.ShellPage);
        Assert.StartsWith("live pages=3 Detail=0", state.Describe());
        Assert.EndsWith("shells=2/2 landings=1/1 (alive/created)", state.Describe());
        return [new(cached), new(fresh), new(home)];
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static WeakReference<object>[] RegisterCards(DebugUiMemoryState state)
    {
        var card = new object();
        var row = new object();
        var bitmap = new object();
        state.Track(card, DebugUiObjectKind.Card);
        state.Track(row, DebugUiObjectKind.Row);
        state.Track(bitmap, DebugUiObjectKind.Bitmap);
        Assert.Contains("cards=1/1 rows=1/1 bitmaps=1/1 shells=0/0 landings=0/0 (alive/created)", state.Describe());
        return [new(card), new(row), new(bitmap)];
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static WeakReference<object>[] RegisterDepartedDetail(DebugUiMemoryState state)
    {
        var page = new object();
        var model = new object();
        var art = new object();
        state.Track(page, DebugUiObjectKind.DetailPage);
        state.Track(model, DebugUiObjectKind.DetailModel);
        state.Track(art, DebugUiObjectKind.Resource, new(Images: 24, Surfaces: 1, Shadows: 2));
        Assert.Contains("Detail=1 Detail models=1 Detail created=1", state.Describe());
        Assert.Contains("registered recipes images=24 surfaces=1 shadows=2 samples=0", state.Describe());
        return [new(page), new(model), new(art)];
    }
}
