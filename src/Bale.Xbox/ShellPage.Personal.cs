using Bale.Core;
using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;

namespace Bale.Xbox;

public sealed partial class ShellPage
{
    private bool _personalReturnToProfile;

    /// <summary>
    /// TvMainShell.kt: profile shortcuts are secondary routes on the outer journal. For You's
    /// saved lists instead use ShowForYouSavedList, keeping Back on that selected tab root.
    /// </summary>
    public static void OpenPersonalList(string kind)
    {
        if (Current is not { } shell || Session.Client is not { } client) return;
        var source = kind switch
        {
            "watchlist" or "favorites" => GridSource.Personal(kind),
            "history" => GridSource.History(),
            _ => throw new ArgumentException("Unknown personal list.", nameof(kind)),
        };
        // A profile-menu row returns to the avatar (as the menu's own focus did).
        shell._personalReturnToProfile = shell.ShellProfileActivating;
        shell.ClosePanels();
        shell.Frame.Navigate(typeof(RustGridPage), new CatalogGridEntry(source, client));
    }
}
