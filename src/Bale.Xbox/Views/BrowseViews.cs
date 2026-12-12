using System.Collections.ObjectModel;
using System.ComponentModel;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Media.Imaging;

namespace Bale.Xbox.Views;

// Item views handed to XAML lists. `partial` lets the CsWinRT AOT generator add the WinRT
// plumbing XAML needs to hold them (and List<T> of them) in ItemsSource.

/// <summary>A Browse row with dimensions shared by its cards, focus envelope and deferred placeholder.</summary>
public sealed partial class RowView : INotifyPropertyChanged
{
    private readonly bool _deferArtwork;
    private Services.HomeRowGeometry _geometry;
    private double _placeholderHeight;
    private double _measuredHeight;

    /// <summary>
    /// A row Home's return does not show yet (<paramref name="realize"/> false) has no cards: its rail is collapsed and
    /// it holds <paramref name="placeholderHeight"/> until <see cref="Realize"/> (docs/ui-memory.md, "Virtualized Home return").
    /// </summary>
    public RowView(MediaRow row, bool realize = true, double placeholderHeight = 0, bool deferArtwork = false)
    {
#if DEBUG_SERVER
        Services.DebugUiMemory.State.Track(this, Services.DebugUiObjectKind.Row);
#endif
        _deferArtwork = deferArtwork;
        _geometry = Services.HomeRowVirtualization.Geometry(row);
        _placeholderHeight = Math.Max(placeholderHeight, _geometry.InnerHeight);
        IsRealized = realize;
        if (realize)
        {
            Update(row);
        }
        else
        {
            Row = row;
        }
    }

    public MediaRow Row { get; private set; } = null!;

    /// <summary>The row has its cards (every row outside a rebuilt Home's waiting ones).</summary>
    public bool IsRealized { get; private set; }

    public Visibility RailVisibility => IsRealized ? Visibility.Visible : Visibility.Collapsed;

    /// <summary>Hold the same footprint before and after the rail realizes its cards.</summary>
    public double MinimumHeight => _placeholderHeight;
    internal Services.HomeRowHeight HeightHint => new(_geometry, KnownHeight);

    /// <summary>The height last measured while built, else the one it holds while waiting.</summary>
    public double KnownHeight => _measuredHeight > 0 ? _measuredHeight : _placeholderHeight;

    /// <summary>A waiting row's remembered card (BrowseFocus.CardKey), taken up as <see cref="LastFocused"/> by <see cref="Realize"/>.</summary>
    public string? PendingFocusKey { get; set; }

    internal void NoteMeasuredHeight(double height)
    {
        if (height > 0)
        {
            _measuredHeight = Math.Max(height, _geometry.InnerHeight);
            _placeholderHeight = _measuredHeight;
        }
    }

    /// <summary>Builds the cards and shows the rail; false when the row was built already.</summary>
    public bool Realize()
    {
        if (IsRealized) return false;
        IsRealized = true;
        PopulateCards(Row);
        if (PendingFocusKey is { } key)
        {
            LastFocused = Cards.FirstOrDefault(card => card.Key == key);
            PendingFocusKey = null;
        }
        // Always told, even under the "notify" ablation: without it the rail would stay collapsed.
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(string.Empty));
        return true;
    }

    public string Title => Row.Title;

    // The shared rail layout follows the same dimensions as its cards, including quiet refreshes.
    private static readonly RailSlotLayout PosterSlots = RailSlotLayout.FromTokens(LayoutTokens.Xbox, LayoutTokens.Xbox.Poster);
    private static readonly RailSlotLayout WideSlots = RailSlotLayout.FromTokens(LayoutTokens.Xbox, LayoutTokens.Xbox.Wide);
    internal RailSlotLayout SlotLayout => Row.Shape == CardShape.Landscape ? WideSlots : PosterSlots;

    public double CardWidth => _geometry.CardWidth;
    public double CardHeight => _geometry.CardHeight;

    /// <summary>Progress rows (Continue Watching, Next Up) get the play glyph before their title.</summary>
    public Visibility IconVisibility => Row.Shape == CardShape.Landscape ? Visibility.Visible : Visibility.Collapsed;

    public ObservableCollection<BrowseTileView> Cards { get; } = new();

    /// <summary>The card/end card focus last sat on: Up/Down come back to it (TvMediaRow's focusRestorer).</summary>
    public BrowseTileView? LastFocused { get; set; }

    public event PropertyChangedEventHandler? PropertyChanged;

    /// <summary>TvHomeScreen.kt refreshes quietly on resume: surviving cards keep their views and containers.</summary>
    public void Update(MediaRow row)
    {
#if DEBUG_SERVER
        Services.DebugUiMemory.State.Count(Services.DebugUiCounter.RowUpdate);
#endif
        var geometry = Services.HomeRowVirtualization.Geometry(row);
        if (_geometry != geometry)
        {
            _geometry = geometry;
            _measuredHeight = 0;
            _placeholderHeight = geometry.InnerHeight;
        }

        Row = row;
        if (!IsRealized)
        {
#if DEBUG_SERVER
            if (Services.DebugReentry.SilentBindings) return;
#endif
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(string.Empty));
            return;
        }

        PopulateCards(row);
#if DEBUG_SERVER
        if (Services.DebugReentry.SilentBindings) return;
#endif
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(string.Empty));
    }

    private void PopulateCards(MediaRow row)
    {
        var rememberedIndex = LastFocused is { } last ? Cards.IndexOf(last) : -1;
        var landscape = row.Shape == CardShape.Landscape;
        var width = CardWidth;
        var height = CardHeight;
        var index = 0;
        // TvMediaRow.kt deduplicates by its card key (contentId, or the series on a progress row) before displaying the rail.
        foreach (var card in row.Cards.DistinctBy(card => BrowseFocus.CardKey(row, card)))
        {
            var key = BrowseFocus.CardKey(row, card);
            var existing = Cards.Skip(index).OfType<CardView>().FirstOrDefault(view => view.Key == key);
            if (existing is null)
            {
                Cards.Insert(index, new CardView(card, row.Title, width, height,
                    landscape ? MediaCardKind.HomeLandscape : MediaCardKind.HomePoster, owner: null, layout: LayoutTokens.Xbox,
                    deferArtwork: _deferArtwork, artworkRow: row.Id) { FocusKey = key });
            }
            else
            {
                var oldIndex = Cards.IndexOf(existing);
                if (oldIndex != index)
                {
                    Cards.Move(oldIndex, index);
                }

                existing.Update(card, row.Title, width, height, landscape);
            }

            index++;
        }

        if (row.OffersExploreAll)
        {
            var explore = Cards.OfType<ExploreAllView>().FirstOrDefault();
            if (explore is null)
            {
                explore = new ExploreAllView();
                Cards.Insert(index, explore);
            }
            else if (Cards.IndexOf(explore) != index)
            {
                Cards.Move(Cards.IndexOf(explore), index);
            }

            // TvMediaRow.kt sizes the end card like the last rendered card, including square covers.
            var endHeight = landscape ? height : Cards.Take(index).OfType<CardView>().Last().Height;
            explore.Update(row.ExploreSource!, width, endHeight);
            index++;
        }

        while (Cards.Count > index)
        {
            Cards.RemoveAt(Cards.Count - 1);
        }

        if (LastFocused is not null && !Cards.Contains(LastFocused))
        {
            LastFocused = Cards.Count > 0 ? Cards[Math.Clamp(rememberedIndex, 0, Cards.Count - 1)] : null;
        }
    }
}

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
    CalendarWide,
}

public sealed partial class CardView : BrowseTileView, INotifyPropertyChanged
{
    private CalendarArtwork.CardArt? _calendarArtwork;
    private bool _calendarArtworkPending;
    private readonly Services.UiResourceOwner? _artworkOwner;
    private readonly bool _deferArtwork;
    private readonly string? _artworkRow;
    private readonly LayoutTokens? _layout;
    /// <summary>The row's identity for this card (<see cref="BrowseFocus.CardKey"/>); the content id elsewhere.</summary>
    public string? FocusKey { get; init; }
    public override string Key => FocusKey ?? Card.ContentId;
    public MediaCardKind Kind { get; private set; }

    public CardView(MediaCard card, string rowTitle, double width, double height, bool landscape)
        : this(card, rowTitle, width, height, landscape ? MediaCardKind.HomeLandscape : MediaCardKind.HomePoster, null) { }

    public CardView(MediaCard card, string rowTitle, double width, double height, MediaCardKind kind)
        : this(card, rowTitle, width, height, kind, null) { }

    internal CardView(MediaCard card, string rowTitle, double width, double height, MediaCardKind kind, Services.UiResourceOwner? owner, LayoutTokens? layout = null,
        bool deferArtwork = false, string? artworkRow = null)
    {
        _artworkOwner = owner;
        _deferArtwork = deferArtwork;
        _artworkRow = artworkRow;
        _layout = layout;
#if DEBUG_SERVER
        Services.DebugUiMemory.State.Track(this, Services.DebugUiObjectKind.Card);
        if (owner is not null) Services.DebugUiMemory.State.Track(this, Services.DebugUiObjectKind.DetailModel);
#endif
        Update(card, rowTitle, width, height, kind);
    }

    public void Update(MediaCard card, string rowTitle, double width, double height, bool landscape)
        => Update(card, rowTitle, width, height, landscape ? MediaCardKind.HomeLandscape : MediaCardKind.HomePoster);

    public void Update(MediaCard card, string rowTitle, double width, double height, MediaCardKind kind) =>
        Update(card, rowTitle, width, height, kind, reloadArtwork: false);

    private void Update(MediaCard card, string rowTitle, double width, double height, MediaCardKind kind, bool reloadArtwork)
    {
        var landscape = kind is MediaCardKind.HomeLandscape or MediaCardKind.CalendarWide;
        Kind = kind;
        // A quiet refresh re-signs unchanged art (ArtworkIdentity): keep the decoded bitmap, update only its URL.
        var sameImage = Services.ArtworkIdentity.SameSource(Card?.ImageUrl, card.ImageUrl);
#if DEBUG_SERVER
        if (Card is not null)
        {
            Services.DebugUiMemory.State.Count(Services.DebugUiCounter.CardUpdate);
            if (sameImage && Card.ImageUrl != card.ImageUrl) Services.DebugUiMemory.State.Count(Services.DebugUiCounter.CardArtResigned);
        }
        // "art-reuse=off" brings back the full signed-URL comparison for a console A/B (docs/ui-memory.md).
        if (!Services.DebugReentry.Switches.Enabled("art-reuse")) sameImage = Card?.ImageUrl == card.ImageUrl;
#endif
        var imageChanged = reloadArtwork || !sameImage || Width != width;
        Card = card;
        RowTitle = rowTitle;
        Width = width;
        Height = height;
        CaptionSpacing = _layout?.GapSmall ?? (kind switch
        {
            MediaCardKind.HomePoster or MediaCardKind.GridHomePoster => 11,
            MediaCardKind.HomeLandscape => 7,
            _ => 8,
        });
        CaptionAlignment = kind is MediaCardKind.GridPoster or MediaCardKind.DetailPoster
            ? TextAlignment.Center
            : TextAlignment.Left;
        if (IsGridKind(kind))
        {
            var headroom = _layout?.FocusReach ?? Services.MediaGridLayout.Headroom(height);
            var rowGap = kind == MediaCardKind.CalendarWide ? _layout!.GapMedium : _layout?.GridRowGap ?? Services.MediaGridLayout.RowGap;
            CardMargin = new Thickness(0, headroom, 0, Math.Max(0, rowGap - headroom));
        }
        else
        {
            CardMargin = new Thickness(0);
        }
        ProgressPercent = (card.Progress ?? 0) * 100;
        ProgressVisibility = card.Progress is > 0 ? Visibility.Visible : Visibility.Collapsed;
        // TvCollectionCard.kt: a collection without a poster shows the VideoLibrary glyph, not its title.
        FallbackVisibility = !landscape && card.ImageUrl is null && !card.IsCollection ? Visibility.Visible : Visibility.Collapsed;
        CollectionFallbackVisibility = card.ImageUrl is null && card.IsCollection ? Visibility.Visible : Visibility.Collapsed;
        OverlayCode = landscape ? card.EpisodeCode?.Replace(" ", " · ") ?? string.Empty : string.Empty;
        OverlayVisibility = OverlayCode.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        SubtitleVisibility = (_layout is not null && kind != MediaCardKind.CalendarWide) || string.IsNullOrEmpty(card.Subtitle) ? Visibility.Collapsed : Visibility.Visible;

        if (_layout is not null) CaptionAlignment = TextAlignment.Left;

        if (imageChanged)
        {
#if DEBUG_SERVER
            if (Image is not null) Services.DebugUiMemory.State.Count(Services.DebugUiCounter.CardArtNew);
#endif
            // Decode at the drawn size (x2 device pixels) so long rows stay light on memory.
            Image = _deferArtwork ? null : LoadArtwork();
        }
        else
        {
            // The bound bitmap restores (after a residency release) from the newest URL, whose signature is still valid.
            Services.Artwork.RefreshSource(Image, card.ImageUrl);
        }

#if DEBUG_SERVER
        if (Services.DebugReentry.SilentBindings) return;
        // Only notifications a realized container's bindings receive.
        if (PropertyChanged is not null) Services.DebugUiMemory.State.Count(Services.DebugUiCounter.CardNotify);
#endif
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(string.Empty));
    }

    public event PropertyChangedEventHandler? PropertyChanged;

    /// <summary>A personal-state write keeps the view/container, artwork and rail position intact.</summary>
    public void UpdateCard(MediaCard card) => Update(card, RowTitle, Width, Height, Kind);

    private static bool IsGridKind(MediaCardKind kind) => kind is MediaCardKind.GridPoster or MediaCardKind.GridHomePoster or MediaCardKind.CalendarWide;

    public MediaCard Card { get; private set; } = null!;

    /// <summary>Which row the card came from.</summary>
    public string RowTitle { get; private set; } = string.Empty;

    public string Title => Card.Title;

    /// <summary>The episode's title, or the year.</summary>
    public string Subtitle => Card.Subtitle ?? string.Empty;

    /// <summary>"S2 · E8" over the bottom-left of an episode thumb.</summary>
    public string OverlayCode { get; private set; } = string.Empty;

    public BitmapImage? Image { get; private set; }

    private bool HasCalendarLayer => Kind == MediaCardKind.CalendarWide
        && _calendarArtwork?.Kind is CalendarArtwork.ArtKind.Poster or CalendarArtwork.ArtKind.Logo;

    private CalendarArtwork.CardArt? WideArt => Kind switch
    {
        MediaCardKind.CalendarWide => _calendarArtwork,
        MediaCardKind.HomeLandscape => Card.LandscapeArt,
        _ => null,
    };

    public Uri? ArtPosterUrl => WideArt switch
    {
        { Kind: CalendarArtwork.ArtKind.Poster } art => art.Url,
        { Kind: CalendarArtwork.ArtKind.Logo } art => art.PosterUrl,
        _ => null,
    };

    public Uri? ArtLogoUrl => WideArt is { Kind: CalendarArtwork.ArtKind.Logo } art ? art.Url : null;

    public bool ShowArtworkSkeleton => Kind == MediaCardKind.CalendarWide
        && (_calendarArtworkPending || Image is { } bitmap && !Services.Artwork.CardReady(bitmap).IsCompleted);

    public double ArtworkSkeletonRadius => (_layout ?? LayoutTokens.Xbox).CardRadius;

    /// <summary>The Calendar art this card shows, and whether it is still on its way (the Rust Calendar reads them).</summary>
    internal CalendarArtwork.CardArt? CalendarArt => _calendarArtwork;
    internal bool CalendarArtPending => _calendarArtworkPending;

    internal void UpdateCalendarArtwork(CalendarArtwork.CardArt? artwork, bool pending = false)
    {
        if (_calendarArtworkPending == pending && _calendarArtwork?.Kind == artwork?.Kind
            && _calendarArtwork?.Url.OriginalString == artwork?.Url.OriginalString
            && _calendarArtwork?.PosterUrl?.OriginalString == artwork?.PosterUrl?.OriginalString) return;

        var hadCalendarLayer = HasCalendarLayer;
        _calendarArtworkPending = pending;
        _calendarArtwork = artwork;
        var url = artwork?.Url;
        Update(Card with { ImageUrl = url, BackdropUrl = HasCalendarLayer ? null : url },
            RowTitle, Width, Height, Kind, reloadArtwork: hadCalendarLayer != HasCalendarLayer);
        if (Image is { } bitmap && !Services.Artwork.CardReady(bitmap).IsCompleted) _ = FinishCalendarDecodeAsync(bitmap);
    }

    private async Task FinishCalendarDecodeAsync(BitmapImage bitmap)
    {
        await Services.Artwork.CardReady(bitmap);
        if (ReferenceEquals(Image, bitmap))
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(ShowArtworkSkeleton)));
    }

    private BitmapImage? LoadArtwork() => !HasCalendarLayer && Card.ImageUrl is { } image
        ? Services.Artwork.Load(image, width: (int)Math.Ceiling(Width), owner: _artworkOwner,
            kind: Kind is MediaCardKind.HomeLandscape or MediaCardKind.CalendarWide ? "wide" : "poster", row: _artworkRow)
        : null;

    internal void EnsureArtwork(double scale, bool diskOnly)
    {
        if (Image is not null || HasCalendarLayer || Card.ImageUrl is not { } uri) return;
        Image = Services.Artwork.LoadMenuCard(uri, (int)Math.Ceiling(Width), (int)Math.Ceiling(Height), scale,
            Kind is MediaCardKind.HomeLandscape or MediaCardKind.CalendarWide ? "wide" : "poster", _artworkRow, diskOnly);
        if (Image is not null) PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Image)));
    }

    internal BitmapImage? DetachViewportArtwork()
    {
        var image = Image;
        if (image is null) return null;
        Image = null;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Image)));
        return image;
    }

    public double Width { get; private set; }

    public double Height { get; private set; }

    /// <summary>TvMediaCardActions: off where the official row passes its cards no actions (a title page's collections row).</summary>
    public bool HasCardMenu { get; init; } = true;

    /// <summary>
    /// On a media grid (Services.MediaGridLayout): the focus headroom above the art, the rest of the 30 epx
    /// row gap below the caption. On rails, RailLayout provides the focus envelope.
    /// </summary>
    public Thickness CardMargin { get; private set; }

    /// <summary>Gap between the art and its caption: 11 Home cards (rails and grids), 7 Home landscape, 8 grid posters and Detail rails.</summary>
    public double CaptionSpacing { get; private set; }

    /// <summary>D3: centred on grids and Detail poster rails, left-aligned on Home rails and pushed catalog pages.</summary>
    public TextAlignment CaptionAlignment { get; private set; } = TextAlignment.Left;

    public double ProgressPercent { get; private set; }

    /// <summary>The progress fill spans the bottom edge of the art.</summary>
    // The keyline bar is inset 10 on each side (SkylineWatchProgressStyle).
    public double ProgressFillWidth => Math.Max(0, (Width - 2 * (_layout?.ProgressInset ?? 10)) * ProgressPercent / 100);

    public Visibility ProgressVisibility { get; private set; }

    // TvMediaCard.kt / RowDimens: poster watched badges scale with width, clamped to 20..32 dp.
    public Visibility WatchedVisibility => Card.Flags.Played && Height >= Width ? Visibility.Visible : Visibility.Collapsed;
    public double WatchedSize => Math.Clamp(Width * 0.24, 20, 32);
    public double WatchedIconSize => WatchedSize * 0.55;
    public CornerRadius WatchedRadius => new(WatchedSize / 2);
    public Thickness WatchedInset => new(Math.Clamp(Width * 0.06, 4, 8));

    // CardWatchStatusBadge.kt: the same corner shows the episodes a started series or season has left.
    public Visibility EpisodesLeftVisibility => !Card.Flags.Played && Card.EpisodesLeft > 0 && Height >= Width ? Visibility.Visible : Visibility.Collapsed;
    public string EpisodesLeftText => Card.EpisodesLeft?.ToString(System.Globalization.CultureInfo.InvariantCulture) ?? string.Empty;
    public double EpisodesLeftFontSize => WatchedSize * 0.5;

    public Visibility FallbackVisibility { get; private set; }

    public Visibility CollectionFallbackVisibility { get; private set; } = Visibility.Collapsed;

    public Visibility OverlayVisibility { get; private set; }

    public Visibility SubtitleVisibility { get; private set; }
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

