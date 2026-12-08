#if DEBUG_SERVER
using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;

namespace Bale.Xbox;

/// <summary>
/// Home's side of the debug "shell-cache=off" experiment (docs/ui-memory.md, "Fresh shell and Home tree").
/// A fresh shell builds Home from rows already read and restores remembered focus and offsets.
/// Ordinary Home tree rebuilding is production behavior in BrowsePage.Tree.cs; "home-tree=on" keeps the old tree.
/// </summary>
public sealed partial class BrowsePage
{
    /// <summary>"shell-cache": what the next shell's Home needs from this one, or null when it has no rows to give.</summary>
    internal DebugHomeHandoff? DebugHomeHandoff() =>
        IsHome && _homeClient is { } client && _homeState.AvailableRows.Count > 0
            ? new DebugHomeHandoff(client, _homeProfile, _homeState.AvailableRows, CaptureTreeView())
            : null;

    /// <summary>
    /// "shell-cache": a fresh shell's Home (OnNavigatedTo) starts from the dropped Home's rows and view instead of its first
    /// read. False when there is nothing for it, and the ordinary first load runs.
    /// </summary>
    private bool DebugSeedHome()
    {
        if (!IsHome || Session.Client is not { } client
            || DebugShellHandoffs.TakeHome(client, client.ProfileId) is not { } home) return false;
        try
        {
            DebugSeed(client, home);
            return true;
        }
        catch (Exception ex)
        {
            // The ordinary first load fills Home instead.
            Log.Error("Home seed", ex);
            return false;
        }
    }

    private void DebugSeed(Bale.Core.SiloClient client, DebugHomeHandoff home)
    {
        _homeClient = client;
        _homeProfile = client.ProfileId;
        _homeState.SetLayout(HomeSectionSettings.Load(client));
        _homeState.SetRows(home.AvailableRows);
        // The state the dropped page was left in: shown, then hidden by the navigation with return focus pending. Loaded's
        // ShowHome then holds the return read behind focus restoration, as it does on the cached page.
        _homeState.OnShown();
        _homeState.OnHidden();
        _homeReturnPending = true;
        if (RebuildTreeRows(_homeState.Rows, home.View))
            ShowMarquee((_lastCard?.Card as CardView) ?? FirstCard(), refresh: true);
        else
            ShowEmpty(focus: false);
        DebugUiMemory.State.Count(DebugUiCounter.HomeSeeded);
        Log.Info($"Home: seeded {_rows.Count} rows from the dropped shell (no read)");
    }

    /// <summary>"shell-cache": this page's shell was dropped and has unloaded; release its rails for good.</summary>
    internal int DebugRetireRails()
    {
        _detachedTree = null;
        _pendingTreeOffsets = null;
        return _rows.Count == 0 ? 0 : ReleaseTreeRows();
    }
}
#endif
