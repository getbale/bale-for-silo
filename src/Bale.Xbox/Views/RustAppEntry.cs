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
    internal const string RequestsKind = "requests";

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
        new(client, () => client.CreateGridPage(source, settings?.Filter, settings?.Preserve == true)) { Kind = "grid", Source = source, Settings = settings };

    internal static RustAppEntry Person(string personId, SiloClient client) => new(client, () => client.CreatePersonPage(personId)) { Kind = "person" };

    internal static RustAppEntry Requests(SiloClient client) => new(client, () => client.CreateRequestsPage()) { Kind = RequestsKind };

    /// <summary>The page of a title that can be requested.</summary>
    internal static RustAppEntry RequestTitle(string type, long tmdbId, SiloClient client) =>
        new(client, () => client.CreateRequestTitlePage(type, tmdbId)) { Kind = $"request-title type={type} tmdb={tmdbId}" };

#if DEBUG_SERVER
    /// <summary>The Requests page with built-in rows, of which nothing is sent.</summary>
    internal static RustAppEntry RequestsSample(SiloClient client) => new(client, () => client.CreateRequestsPage(sample: true)) { Kind = "requests-sample" };
#endif

    public SiloClient Client { get; }

    /// <summary>Which page, for the debug server.</summary>
    public required string Kind { get; init; }

    /// <summary>What a grid page shows; null for the other pages.</summary>
    internal GridSource? Source { get; private init; }

    internal LibraryBrowseSettings? Settings { get; private init; }

    /// <summary>The page itself, made when it is first shown.</summary>
    internal AppPage Page => _page ??= _make();

    public bool IsCurrent(SiloClient? current) => ReferenceEquals(Client, current) && current?.ProfileId == _profileId;
}
