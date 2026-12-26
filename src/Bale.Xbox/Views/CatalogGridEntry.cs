using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Native;
using Bale.Xbox.Services;

namespace Bale.Xbox.Views;

/// <summary>
/// Navigation parameter for RustGridPage: one per visit. The Frame's journal keeps it, and with it the page's cards and the
/// place it was left at. Never reuse one for a different client or acting profile.
/// </summary>
public sealed class CatalogGridEntry(GridSource source, SiloClient client)
{
    private readonly string? _profileId = client.ProfileId;
    private AppPage? _page;

    public GridSource Source { get; } = source;
    public SiloClient Client { get; } = client;

    /// <summary>Where a library's Browse keeps its Sort and Filter; null for the other pages.</summary>
    internal LibraryBrowseSettings? Settings { get; init; }

    /// <summary>The page itself, made when it is first shown.</summary>
    internal AppPage Page => _page ??= Client.CreateGridPage(Source, Settings?.Filter, Settings?.Preserve == true);

    public bool IsCurrent(SiloClient? current) => ReferenceEquals(Client, current) && current?.ProfileId == _profileId;
}
