using System.Globalization;
using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Native;
using Bale.Xbox.Services;

namespace Bale.Xbox.Views;

/// <summary>
/// Navigation parameter for RustAppPage: which page, one entry per visit. The Frame's journal keeps it, and with it what the
/// page has read and the place it was left at. Never reuse one for a different client or acting profile.
/// </summary>
public sealed class RustAppEntry
{
    internal const string SearchKind = "search";
    internal const string RequestsKind = "requests";
    internal const string HomeKind = "home";
    internal const string ForYouKind = "foryou";
    internal const string RecommendedKind = "recommended";
    internal const string SettingsKind = "settings";
    internal const string HomeSectionsKind = "home-sections";

    private readonly string? _profileId;
    private readonly Func<AppPage> _make;
    private AppPage? _page;

    private RustAppEntry(SiloClient client, Func<AppPage> make)
    {
        Client = client;
        _profileId = client.ProfileId;
        _make = make;
    }

    /// <summary>A page with a grid of titles or collections.</summary>
    /// <param name="settings">Where a library's Browse keeps its Sort and Filter; null for the other pages.</param>
    internal static RustAppEntry Grid(GridSource source, SiloClient client, LibraryBrowseSettings? settings = null) =>
        new(client, () => client.CreateGridPage(source, settings?.Filter, settings?.Preserve == true)) { Kind = "grid", Source = source, Browse = settings };

    internal static RustAppEntry Search(SiloClient client) => new(client, client.CreateSearchPage) { Kind = SearchKind, PlacesFocus = true };

    internal static RustAppEntry Person(string personId, SiloClient client) => new(client, () => client.CreatePersonPage(personId)) { Kind = "person" };

    internal static RustAppEntry Calendar(SiloClient client) =>
        new(client, () => client.CreateCalendarPage(AppSettings.CalendarFilter, CultureInfo.CurrentUICulture))
        {
            Kind = "calendar", PlacesFocus = true, ReadsFlagsForMenu = true, ShowsTimes = true, ReadsArt = true, Renew = Calendar,
        };

    internal static RustAppEntry Home(SiloClient client) =>
        new(client, client.CreateHomePage) { Kind = HomeKind, IsLanding = true, ReadsArt = true, Renew = Home };

    /// <summary>A library's Recommended.</summary>
    /// <param name="mediaScope">"movie" or "series" on a page of a mixed library that shows only those.</param>
    internal static RustAppEntry Recommended(string libraryId, string title, string? mediaScope, SiloClient client) =>
        new(client, () => client.CreateRecommendedPage(libraryId, title, mediaScope))
        {
            Kind = RecommendedKind, IsLanding = true, LibraryId = libraryId, Renew = current => Recommended(libraryId, title, mediaScope, current),
        };

    internal static RustAppEntry ForYou(SiloClient client) =>
        new(client, client.CreateForYouPage) { Kind = ForYouKind, IsLanding = true, Renew = ForYou };

    internal static RustAppEntry Requests(SiloClient client) => new(client, () => client.CreateRequestsPage()) { Kind = RequestsKind };

    /// <summary>The page of a title that can be requested.</summary>
    internal static RustAppEntry RequestTitle(string type, long tmdbId, SiloClient client) =>
        new(client, () => client.CreateRequestTitlePage(type, tmdbId)) { Kind = $"request-title type={type} tmdb={tmdbId}" };

    internal static RustAppEntry Settings(SiloClient client) => new(client, client.CreateSettingsPage) { Kind = SettingsKind, CoversPage = true };

    /// <summary>Customize Home.</summary>
    internal static RustAppEntry HomeSections(SiloClient client) =>
        new(client, client.CreateHomeSectionsPage) { Kind = HomeSectionsKind, ReadsArt = true };

#if DEBUG_SERVER
    /// <summary>The Requests page with built-in rows, of which nothing is sent.</summary>
    internal static RustAppEntry RequestsSample(SiloClient client) => new(client, () => client.CreateRequestsPage(sample: true)) { Kind = "requests-sample" };
#endif

    public SiloClient Client { get; }

    /// <summary>Which page, for the debug server.</summary>
    public required string Kind { get; init; }

    /// <summary>What a grid page shows; null for the other pages.</summary>
    internal GridSource? Source { get; private init; }

    internal LibraryBrowseSettings? Browse { get; private init; }

    /// <summary>A page of rows that a tab of the shell opens: Home, a library's Recommended, For You.</summary>
    internal bool IsLanding { get; private init; }

    /// <summary>Whose Recommended it is; null for the other pages.</summary>
    internal string? LibraryId { get; private init; }

    /// <summary>
    /// The page says when it takes the focus, and on what (host.rs's <c>FocusPage</c>); the others take it as they open.
    /// </summary>
    internal bool PlacesFocus { get; private init; }

    /// <summary>The page's cards don't say what is in the watchlist and what is a favorite: a card's menu reads it first.</summary>
    internal bool ReadsFlagsForMenu { get; private init; }

    /// <summary>The page needs the viewer's time zone and clock.</summary>
    internal bool ShowsTimes { get; private init; }

    /// <summary>The page reads the settings that its cards' art follows itself.</summary>
    internal bool ReadsArt { get; private init; }

    /// <summary>It comes on screen at once: while it faded in, the page it covers would show through it.</summary>
    internal bool CoversPage { get; private init; }

    /// <summary>The same page for another viewer; null for one that is only ever shown to its own.</summary>
    private Func<SiloClient, RustAppEntry>? Renew { get; init; }

    /// <summary>
    /// The entry to show to <paramref name="current"/>: a tab's page can come on screen once more after the viewer changed,
    /// before the shell shows another.
    /// </summary>
    internal RustAppEntry For(SiloClient? current) => current is null || IsCurrent(current) || Renew is null ? this : Renew(current);

    /// <summary>The page itself, made when it is first shown.</summary>
    internal AppPage Page => _page ??= _make();

    public bool IsCurrent(SiloClient? current) => ReferenceEquals(Client, current) && current?.ProfileId == _profileId;
}
