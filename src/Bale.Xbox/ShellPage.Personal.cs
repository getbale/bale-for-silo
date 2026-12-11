using Bale.Core;
using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

public sealed partial class ShellPage
{
    private bool _personalReturnToProfile;
    private readonly Dictionary<string, (LibraryCatalogSource Source, SiloClient Client, string? ProfileId)> _personalSources = new();

    private LibraryCatalogSource PersonalSource(string kind, SiloClient client)
    {
        // TvPersonalListControlsViewModel: selections survive leaving/re-entering the same list,
        // independently per source and acting profile, without persisting library preferences.
        if (_personalSources.TryGetValue(kind, out var saved)
            && ReferenceEquals(saved.Client, client) && saved.ProfileId == client.ProfileId) return saved.Source;
        var source = LibraryCatalogSource.Personal(kind, client.LibraryBrowse);
        _personalSources[kind] = (source, client, client.ProfileId);
        return source;
    }

    /// <summary>
    /// TvMainShell.kt: profile shortcuts are secondary routes on the outer journal. For You's
    /// saved lists instead use ShowForYouSavedList, keeping Back on that selected tab root.
    /// </summary>
    public static void OpenPersonalList(string kind)
    {
        if (Current is not { } shell || Session.Client is not { } client) return;
        ICatalogGridSource source = kind switch
        {
            "watchlist" or "favorites" => shell.PersonalSource(kind, client),
            "history" => new HistoryCatalogSource(),
            _ => throw new ArgumentException("Unknown personal list.", nameof(kind)),
        };
        shell._personalReturnToProfile = IsWithin(FocusManager.GetFocusedElement() as DependencyObject, shell.ProfilePanel);
        shell.ClosePanels();
#if DEBUG_SERVER
        // The debug switch rust-grid: Watch History drawn by native/bale-ui (docs/debug-tools.md).
        if (source is HistoryCatalogSource && DebugRustGrid.Enabled)
        {
            shell.Frame.Navigate(typeof(RustGridPage), new CatalogGridEntry(source, client));
            return;
        }
#endif
        shell.Frame.Navigate(typeof(CatalogGridPage), new CatalogGridEntry(source, client));
    }
}
