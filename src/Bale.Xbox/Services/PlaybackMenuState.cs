namespace Bale.Xbox.Services;

internal interface IPlaybackMenuTree
{
    void TearDownForPlayback();
}

/// <summary>
/// UI-thread playback lifetime, shared across replacement players and independent of background/art residency.
/// Menus are weakly registered; leaving playback only opens the rebuild gate. Each returning page restores itself
/// when loaded, so Back to Detail never builds the still-hidden shell, and episodes never build menus between them.
/// </summary>
internal sealed class PlaybackMenuState(Action<Exception>? failure = null)
{
    private readonly List<WeakReference<IPlaybackMenuTree>> _menus = new();
    internal bool IsPlayback { get; private set; }

    internal void Register(IPlaybackMenuTree menu)
    {
        _menus.RemoveAll(reference => !reference.TryGetTarget(out _));
        _menus.Add(new(menu));
    }

    internal void TakeOver(bool teardown)
    {
        if (IsPlayback) return;
        IsPlayback = true;
        if (!teardown) return;
        foreach (var reference in _menus.ToArray())
            if (reference.TryGetTarget(out var menu))
            {
                try { menu.TearDownForPlayback(); }
                catch (Exception ex) { failure?.Invoke(ex); }
            }
        _menus.RemoveAll(reference => !reference.TryGetTarget(out _));
    }

    internal void NavigationChanged(bool player)
    {
        if (!player) IsPlayback = false;
    }

    internal void Restore(Action rebuild)
    {
        if (!IsPlayback) rebuild();
    }
}
