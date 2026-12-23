namespace Bale.Core.Browse;

/// <summary>What a frame's pages were opened with, as far as it holds something to let go: a title's page lives in its entry.</summary>
public static class PageEntries
{
    /// <summary>Those of <paramref name="held"/> that nothing brings back. Bale never goes forward: that stack doesn't count.</summary>
    /// <param name="shown">The entry of the page on screen.</param>
    /// <param name="backStack">Those Back returns to.</param>
    /// <param name="kept">Those that come back when a profile switch is cancelled.</param>
    public static IDisposable[] Ended(IEnumerable<IDisposable> held, object? shown, IEnumerable<object?> backStack,
        IEnumerable<object?> kept)
    {
        var alive = new HashSet<object?>(backStack.Concat(kept).Append(shown), ReferenceEqualityComparer.Instance);
        return held.Where(entry => !alive.Contains(entry)).ToArray();
    }
}
