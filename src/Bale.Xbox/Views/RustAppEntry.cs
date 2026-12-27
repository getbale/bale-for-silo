using System.Globalization;
using Bale.Core.Settings;
using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Xbox.Services;

namespace Bale.Xbox.Views;

/// <summary>
/// Navigation parameter for RustAppPage: which page, one entry per visit. The Frame's journal keeps it, and with it what the
/// page has read and the place it was left at, until PageFrame ends it. Never reuse one for a different client or acting
/// profile.
/// </summary>
public sealed partial class RustAppEntry : IDisposable
{
    internal const string SearchKind = "search";
    internal const string RequestsKind = "requests";
    internal const string HomeKind = "home";
    internal const string ForYouKind = "foryou";
    internal const string RecommendedKind = "recommended";
    internal const string ProfilesKind = "profiles";
    internal const string ProfileEditorKind = "profile-editor";
    internal const string ProfilePictureKind = "profile-picture";
    internal const string SettingsKind = "settings";
    internal const string HomeSectionsKind = "home-sections";
    internal const string AccountsKind = "accounts";
    internal const string ChangeAccountKind = "change-account";
    internal const string SignInKind = "sign-in";

    private readonly SiloClient? _client;
    private readonly string? _profileId;
    private readonly Func<AppPage> _make;
    private AppPage? _page;

    private RustAppEntry(SiloClient client, Func<AppPage> make)
    {
        _client = client;
        _profileId = client.ProfileId;
        _make = make;
    }

    /// <summary>A page that is nobody's: whoever is signed in can change under it.</summary>
    private RustAppEntry(Func<AppPage> make) => _make = make;

    /// <summary>A page with a grid of titles or collections.</summary>
    /// <param name="settings">Where a library's Browse keeps its Sort and Filter; null for the other pages.</param>
    internal static RustAppEntry Grid(GridSource source, SiloClient client, LibraryBrowseSettings? settings = null) =>
        new(client, () => client.CreateGridPage(source, settings?.Filter, settings?.Preserve == true)) { Kind = "grid", Source = source, Browse = settings };

    internal static RustAppEntry Search(SiloClient client) => new(client, client.CreateSearchPage) { Kind = SearchKind, PlacesFocus = true };

    internal static RustAppEntry Person(string personId, SiloClient client) => new(client, () => client.CreatePersonPage(personId)) { Kind = "person" };

    internal static RustAppEntry Calendar(SiloClient client) =>
        new(client, () => client.CreateCalendarPage(StoredSettings.CalendarFilter, CultureInfo.CurrentUICulture))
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

    /// <summary>The page of a title.</summary>
    /// <param name="contentId">An episode's and a season's page shows their series.</param>
    /// <param name="kind">Its type, when what opens the page knows it: the page then loads in its type's shape.</param>
    /// <param name="season">The season a series opens on; null for the one of its play target.</param>
    /// <param name="episode">The episode of that season.</param>
    /// <param name="library">The library the title is opened from; null for a list of no one library.</param>
    /// <param name="isSimilar">Whether it is opened from the similar titles of the page below it.</param>
    internal static RustAppEntry OfTitle(string contentId, SiloClient client, string? kind = null, long? season = null, string? episode = null,
        string? library = null, bool isSimilar = false) =>
        new(client, () => client.CreateTitlePage(contentId, kind, season, episode, library))
        {
            Kind = "title", ReadsArt = true, Title = new RustTitleEntry(contentId, episode, library) { IsSimilar = isSimilar },
        };

    /// <summary>Who's watching.</summary>
    /// <param name="adds">The viewer chose to add a profile: that comes first.</param>
    /// <param name="opened">The profile that a switch has just closed: focus starts on it.</param>
    internal static RustAppEntry Profiles(SiloClient client, bool adds = false, string? opened = null) =>
        OfHousehold(client, () => client.CreateProfilesPage(adds), ProfilesKind, opened: opened);

    /// <summary>New profile, or Edit profile.</summary>
    /// <param name="from">The page it is opened from: Who's watching.</param>
    /// <param name="profile">The profile to change; null for a new one.</param>
    internal static RustAppEntry ProfileEditor(RustAppEntry from, string? profile) =>
        OfHousehold(from.Client, () => from.Client.CreateProfileEditorPage(profile, from.IsPreview), ProfileEditorKind, from.IsPreview);

    /// <summary>The pictures that a profile can have.</summary>
    /// <param name="from">The page it is opened from: the profile's form.</param>
    /// <param name="profile">The profile whose form it is, when that was never on screen (debug server).</param>
    internal static RustAppEntry ProfilePicture(RustAppEntry from, string? profile = null) =>
        OfHousehold(from.Client, () => from.Client.CreateProfilePicturePage(profile, from.IsPreview), ProfilePictureKind, from.IsPreview);

    private static RustAppEntry OfHousehold(SiloClient client, Func<AppPage> make, string kind, bool isPreview = false, string? opened = null) =>
        new(client, make) { Kind = kind, PlacesFocus = true, HasOwnBar = true, IsPreview = isPreview, Opened = opened };

    internal static RustAppEntry Settings(SiloClient client) => new(client, client.CreateSettingsPage) { Kind = SettingsKind, CoversPage = true };

    /// <summary>Customize Home.</summary>
    internal static RustAppEntry HomeSections(SiloClient client) =>
        new(client, client.CreateHomeSectionsPage) { Kind = HomeSectionsKind, ReadsArt = true };

    /// <summary>Settings › Accounts.</summary>
    internal static RustAppEntry Accounts() => new(AppPage.Accounts) { Kind = AccountsKind, Servers = AppSettings.Servers };

    /// <summary>Change account.</summary>
    internal static RustAppEntry ChangeAccount() =>
        new(AppPage.ChangeAccount) { Kind = ChangeAccountKind, Servers = AppSettings.Servers, PlacesFocus = true, HasOwnBar = true };

    /// <summary>Sign-in. While the list of servers can't be read, the page has none.</summary>
    /// <param name="choose">An account was just chosen on Change account: once it is open, its picker waits for a choice.</param>
    internal static RustAppEntry SignIn(SignInReason reason, bool choose = false) => new(() => AppPage.SignIn(reason))
    {
        Kind = SignInKind, Servers = reason == SignInReason.UnreadableList ? null : AppSettings.Servers, PlacesFocus = true, HasOwnBar = true,
        SignsIn = new(reason, choose),
    };

#if DEBUG_SERVER
    /// <summary>Sign-in with made-up servers.</summary>
    /// <param name="first">What it shows first.</param>
    internal static RustAppEntry SignInPreview(ConnectionPreview preview, SignInSample first) => new(() => AppPage.SignIn(SignInReason.Address, first))
    {
        Kind = SignInKind, Servers = preview.Servers, PlacesFocus = true, HasOwnBar = true, SignsIn = new(SignInReason.Address, Choose: false),
        Preview = preview, IsPreview = true,
    };

    /// <summary>Change account with made-up servers and accounts.</summary>
    internal static RustAppEntry ChangeAccountPreview(ConnectionPreview preview) => new(AppPage.ChangeAccount)
    {
        Kind = ChangeAccountKind, Servers = preview.Servers, PlacesFocus = true, HasOwnBar = true, Preview = preview, IsPreview = true,
    };

    /// <summary>Accounts with made-up servers and accounts.</summary>
    internal static RustAppEntry AccountsPreview(ConnectionPreview preview) =>
        new(AppPage.Accounts) { Kind = AccountsKind, Servers = preview.Servers, Preview = preview, IsPreview = true };

    /// <summary>Who's watching with made-up profiles. It has a client of its own, which no server and no saved account knows.</summary>
    /// <param name="opensPad">With the PIN pad of the first profile that has one.</param>
    internal static RustAppEntry ProfilesPreview(bool opensPad)
    {
        var client = new SiloClient(new Uri("http://localhost"), DeviceIdentity.Current());
        return new(client, () => client.CreateProfilesPage(sample: true, opensPad: opensPad))
        {
            Kind = ProfilesKind, PlacesFocus = true, HasOwnBar = true, IsPreview = true, OwnsClient = true,
        };
    }

    /// <summary>The Requests page with built-in rows, of which nothing is sent.</summary>
    internal static RustAppEntry RequestsSample(SiloClient client) => new(client, () => client.CreateRequestsPage(sample: true)) { Kind = "requests-sample" };
#endif

    /// <summary>The client of the viewer it is for; a page that is nobody's has none.</summary>
    public SiloClient Client => _client ?? throw new InvalidOperationException("This page is nobody's.");

    /// <summary>Which page, for the debug server.</summary>
    public required string Kind { get; init; }

    /// <summary>What a grid page shows; null for the other pages.</summary>
    internal GridSource? Source { get; private init; }

    internal LibraryBrowseSettings? Browse { get; private init; }

    /// <summary>A page of rows that a tab of the shell opens: Home, a library's Recommended, For You.</summary>
    internal bool IsLanding { get; private init; }

    /// <summary>Whose Recommended it is; null for the other pages.</summary>
    internal string? LibraryId { get; private init; }

    /// <summary>What the host knows of a title's page; null for the other pages.</summary>
    internal RustTitleEntry? Title { get; private init; }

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

    /// <summary>
    /// The page has a bar of its own. Who's watching, a profile's form and its pictures are the account's, whichever profile is
    /// open; Change account and sign-in are nobody's.
    /// </summary>
    internal bool HasOwnBar { get; private init; }

    /// <summary>Its profiles, or its servers and accounts, are made up (debug server).</summary>
    internal bool IsPreview { get; private init; }

    /// <summary>Whoever is signed in can change under it: Accounts, Change account and sign-in.</summary>
    internal bool IsNobodys => _client is null;

    /// <summary>What sign-in is opened for; null for the other pages.</summary>
    internal SignInVisit? SignsIn { get; private init; }

    /// <summary>For a page about the servers and accounts on this Xbox; null for the others.</summary>
    internal SavedServerRegistry? Servers { get; private init; }

#if DEBUG_SERVER
    /// <summary>Whose <see cref="Servers"/> it has, for the pages that it opens.</summary>
    internal ConnectionPreview? Preview { get; private init; }
#endif

    /// <summary>For Who's watching: the profile that a switch has just closed.</summary>
    internal string? Opened { get; private init; }

    private bool OwnsClient { get; init; }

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

    /// <summary>Null until it was first shown.</summary>
    internal AppPage? Made => _page;

    public void Dispose()
    {
        _page?.Dispose();
        if (OwnsClient) _client?.Dispose();
    }

    public bool IsCurrent(SiloClient? current) =>
        IsPreview || _client is null || (ReferenceEquals(_client, current) && (HasOwnBar || current?.ProfileId == _profileId));
}

/// <param name="Choose">Once the account is open, its picker waits for a choice.</param>
internal sealed record SignInVisit(SignInReason Reason, bool Choose);
