#if DEBUG_SERVER
using Bale.Core.Browse;

namespace Bale.Xbox.Services;

/// <summary>One root tab of a dropped shell, as data: the fresh shell builds its own tab views from it.</summary>
internal sealed record DebugShellTab(string Title, LibraryTab? LibraryTab, string? Page);

/// <summary>What a shell dropped by "shell-cache=off" leaves for the fresh one a Back builds (docs/ui-memory.md).</summary>
internal sealed record DebugShellHandoff(
    object Client,
    string? ProfileId,
    IReadOnlyList<DebugShellTab> RootTabs,
    int Selected,
    bool SearchSelected,
    bool SettingsReturnHome,
    bool PersonalReturnToProfile,
    IReadOnlyCollection<string>? LibrariesWithCollections)
{
    /// <summary>
    /// The root tab to open (an index into <see cref="RootTabs"/>): Home on the way back from Settings, as the cached shell
    /// does (TvSettingsScreen.kt onNavigateHome), else the selected tab while the bar still shows it, else Home.
    /// </summary>
    internal int SelectedRoot(Func<int, bool> shown) =>
        !SettingsReturnHome && Selected > 0 && Selected < RootTabs.Count && shown(Selected) ? Selected : 0;

    /// <summary>Search was the shell's content (it is not a tab); Settings' return to Home wins over it.</summary>
    internal bool OpensSearch => SearchSelected && !SettingsReturnHome;
}

/// <summary>
/// The hand-over slots, UI thread only. A shell dropped from the Frame's page cache leaves one; only a Back navigation to
/// a new ShellPage for the same session and profile takes it, at most once, and any other shell navigation drops it.
/// </summary>
internal static class DebugShellHandoffs
{
    private static DebugShellHandoff? _shell;

    internal static bool Pending => _shell is not null;

    internal static void Leave(DebugShellHandoff? handoff)
    {
        _shell = handoff;
    }

    /// <summary>The waiting hand-over when it belongs to <paramref name="client"/> and its profile; either way it is used up.</summary>
    internal static DebugShellHandoff? TakeShell(object? client, string? profileId)
    {
        var handoff = _shell;
        _shell = null;
        return handoff is not null && client is not null && ReferenceEquals(handoff.Client, client) && handoff.ProfileId == profileId
            ? handoff : null;
    }

    internal static void Drop()
    {
        _shell = null;
    }
}
#endif
