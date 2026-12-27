using System.Globalization;
using Bale.Core.Browse;
using Bale.Core.Native;

namespace Bale.Core;

public sealed partial class SiloClient
{
    /// <summary>Makes a grid page, which reads as the acting profile and shows nothing before it is opened.</summary>
    /// <param name="filter">A library's kept choices, as the page gave them.</param>
    /// <param name="preserve">Whether the library keeps its choices.</param>
    public AppPage CreateGridPage(GridSource source, string? filter = null, bool preserve = false) =>
        _native.CreatePage(AppPage.GridStart(source, ProfileId, filter, preserve));

    /// <summary>Makes a person's page.</summary>
    public AppPage CreatePersonPage(string personId) => _native.CreatePage(AppPage.PersonStart(personId));

    /// <summary>Makes a Search page, with nothing in its field.</summary>
    public AppPage CreateSearchPage() => _native.CreatePage(AppPage.SearchStart());

    /// <summary>Makes the Calendar.</summary>
    /// <param name="filter">The view that was kept: following, trending or all.</param>
    /// <param name="language">The viewer's.</param>
    public AppPage CreateCalendarPage(string? filter, CultureInfo language) => _native.CreatePage(AppPage.CalendarStart(filter, language));

    /// <summary>Makes the shell: the bar with its menus, and which page is under it (<see cref="AppPage.ShellStart"/>).</summary>
    public AppPage CreateShell(string name, string server, Uri? picture) =>
        _native.CreatePage(AppPage.ShellStart(ProfileId, name, server, picture));

    /// <summary>Who may request what: the number that the shell needs whenever it goes on screen.</summary>
    public long RequestsViewer => Requests.Viewer;

    /// <summary>Makes Home, which follows what the acting profile does on other devices while it is on screen.</summary>
    public AppPage CreateHomePage() => _native.CreatePage(AppPage.HomeStart(ProfileId));

    /// <summary>Makes a library's Recommended.</summary>
    /// <param name="mediaScope">"movie" or "series" on a page of a mixed library that shows only those.</param>
    public AppPage CreateRecommendedPage(string libraryId, string title, string? mediaScope) =>
        _native.CreatePage(AppPage.RecommendedStart(libraryId, title, mediaScope));

    /// <summary>Makes For You.</summary>
    public AppPage CreateForYouPage() => _native.CreatePage(AppPage.ForYouStart());

    /// <summary>Makes the Requests page.</summary>
    /// <param name="sample">With built-in rows, of which nothing is sent (debug server).</param>
    public AppPage CreateRequestsPage(bool sample = false) => _native.CreatePage(AppPage.RequestsStart(Requests.Viewer, sample));

    /// <summary>Makes the page of a title (<see cref="AppPage.TitleStart"/>).</summary>
    public AppPage CreateTitlePage(string id, string? kind, long? season, string? episode, string? library) =>
        _native.CreatePage(AppPage.TitleStart(id, kind, season, episode, library));

    /// <summary>Makes the page of a title that can be requested.</summary>
    /// <param name="type">"movie" or "series".</param>
    public AppPage CreateRequestTitlePage(string type, long tmdbId) => _native.CreatePage(AppPage.RequestTitleStart(Requests.Viewer, type, tmdbId));

    /// <summary>Makes Who's watching (<see cref="AppPage.ProfilesStart"/>).</summary>
    public AppPage CreateProfilesPage(bool adds = false, bool sample = false, bool opensPad = false) =>
        _native.CreatePage(AppPage.ProfilesStart(adds, sample, opensPad));

    /// <summary>Makes New profile, or Edit profile (<see cref="AppPage.ProfileEditorStart"/>).</summary>
    public AppPage CreateProfileEditorPage(string? profile, bool sample = false) => _native.CreatePage(AppPage.ProfileEditorStart(profile, sample));

    /// <summary>Makes Choose a picture (<see cref="AppPage.ProfilePictureStart"/>).</summary>
    public AppPage CreateProfilePicturePage(string? profile = null, bool sample = false) => _native.CreatePage(AppPage.ProfilePictureStart(profile, sample));

    /// <summary>Makes Settings.</summary>
    public AppPage CreateSettingsPage() => _native.CreatePage(AppPage.SettingsStart());

    /// <summary>Customize Home.</summary>
    public AppPage CreateHomeSectionsPage() => _native.CreatePage(AppPage.HomeSectionsStart());

    /// <summary><see cref="PlayerFace.Open"/>, which reads as the acting profile.</summary>
    internal unsafe int OpenPlayerFace(BaleCorePage title, byte[] start, PlayerFace.HostCalls* calls, ulong* player) =>
        _native.OpenPlayerFace(title, start, calls, player);
}
