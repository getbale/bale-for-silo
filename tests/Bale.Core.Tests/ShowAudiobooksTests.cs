using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Settings;
using UserLibrary = Bale.Core.Profiles.UserLibrary;

namespace Bale.Core.Tests;

/// <summary>
/// Settings › General › Top Menu › Show Audiobooks (TvSettingsScreen.kt:1124-1137, the manifest's client_local
/// nav.show_audiobooks): the Audiobooks tab, Search's Audiobooks chip and a person's audiobooks stay hidden until the
/// viewer turns it on, even when the server has an audiobook library (TvMediaDestinations.kt:16-24, TvMainShell.kt:327-341,
/// TvSearchViewModel.kt, TvPersonDetailViewModel.kt). Music is never gated. The shell's tabs are native/bale-app's
/// (shell/tests/visits.rs), how it is stored by native/bale-core/src/app_storage/tests/profile.rs.
/// </summary>
public class ShowAudiobooksTests
{
    private static UserLibrary L(string id, string type, int order) => new() { Id = id, Name = id, Type = type, SortOrder = order };

    private static IReadOnlyList<LibraryTab> AllTabs() =>
        LibraryTabs.From([L("books", "audiobooks", 1), L("films", "movies", 2), L("songs", "music", 3), L("shows", "series", 4)]);

    [Fact]
    public void TheAudiobooksTabShowsOnlyWhenTurnedOnAndMusicAlwaysShows()
    {
        Assert.Equal([LibraryTabType.Movies, LibraryTabType.Series, LibraryTabType.Music],
            LibraryTabs.Visible(AllTabs(), showAudiobooks: false).Select(tab => tab.Type));
        Assert.Equal([LibraryTabType.Movies, LibraryTabType.Series, LibraryTabType.Music, LibraryTabType.Audiobooks],
            LibraryTabs.Visible(AllTabs(), showAudiobooks: true).Select(tab => tab.Type));
        // The tabs shown are the same tabs, libraries and all, so the shell's selection survives a re-filter.
        var all = AllTabs();
        Assert.All(LibraryTabs.Visible(all, showAudiobooks: false), tab => Assert.Contains(tab, all));
        Assert.Empty(LibraryTabs.Visible(LibraryTabs.From([L("books", "audiobook", 1)]), showAudiobooks: false));
    }
}
