using Bale.Core.Browse;
using Bale.Core.Layout;

namespace Bale.Xbox.Views;

// Item views handed to XAML lists. `partial` lets the CsWinRT AOT generator add the WinRT
// plumbing XAML needs to hold them (and List<T> of them) in ItemsSource.

/// <summary>Card family that chooses caption gap, alignment (D3), and whether the card sits in a vertical media grid.</summary>
public enum MediaCardKind
{
    /// <summary>Home / library landing poster rail: 11 epx caption gap, left-aligned (MediaCard.swift:663,700).</summary>
    HomePoster,
    /// <summary>Home / library landing landscape rail: 7 epx caption gap, left-aligned (EpisodeThumbCard.swift:62,87).</summary>
    HomeLandscape,
    /// <summary>TVMediaCard in a grid (Library Browse, Library Collections, Search, Person): 8 epx gap, centred (TVMediaCard.swift:67,271).</summary>
    GridPoster,
    /// <summary>
    /// Home card (MediaCard) in a grid: CatalogGrid's History, Section catalog and Collection detail, and the Watchlist /
    /// Favorites grids. Its own 11 epx gap, left-aligned (MediaCard.swift:566,663,700; CatalogGrid.swift:255-277).
    /// </summary>
    GridHomePoster,
    /// <summary>Detail poster rail (Similar, Collections preview, Also in, box sets): 8 epx gap, centred (TVMediaCard.swift:67,271).</summary>
    DetailPoster,
}

/// <summary>A top-bar tab: Home (no library tab) or a library type.</summary>
public sealed partial class TabView
{
    public TabView(string title, LibraryTab? libraryTab, string? page = null)
    {
        Title = title;
        LibraryTab = libraryTab;
        Page = page;
    }

    public string Title { get; }

    public LibraryTab? LibraryTab { get; }

    internal TopBarTab Destination => TopBarLayout.Destination(Page, LibraryTab?.Type);

    /// <summary>A fixed destination that isn't a library (TvRootDestination).</summary>
    public string? Page { get; }
}

/// <summary>A library row in the cascade panel (guide §5.3).</summary>
public sealed partial class LibraryChoiceView
{
    public LibraryChoiceView(string id, string name, bool current, LibraryTabType type, bool mixed)
    {
        Id = id;
        Name = name;
        IsCurrent = current;
        // TVTopMenuBar.swift:109-118 and TVCascadeSelector.swift:255-265. Use the Xbox glyphs
        // for the same media types, including a stack for a mixed Movies & Series library.
        Icon = mixed ? "\uE8C8" : type switch
        {
            LibraryTabType.Movies => "\uE8B2",
            LibraryTabType.Series => "\uE7F4",
            LibraryTabType.Music => "\uEC4F",
            LibraryTabType.Audiobooks => "\uE736",
            _ => string.Empty,
        };
    }

    public string Id { get; }

    public string Name { get; }

    public bool IsCurrent { get; }

    public string Icon { get; }

    /// <summary>A checkmark on the current scope, a chevron on the others.</summary>
    public string Trailing => IsCurrent ? "" : "";
}

