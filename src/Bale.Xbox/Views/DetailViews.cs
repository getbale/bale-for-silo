using System.ComponentModel;
using Bale.Core.Browse;
using Bale.Core.Settings;
using Bale.Core.Detail;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Media.Imaging;

namespace Bale.Xbox.Views;

/// <summary>
/// The Explore all card that ends a title page's collection preview and opens the collection (TvItemCollectionsRow.kt,
/// SectionExploreAllCard.swift:39): the preview's poster bounds, no caption, no card menu.
/// </summary>
public sealed partial class CollectionExploreAllView : ExploreAllView
{
    public CollectionExploreAllView(double width, double height)
    {
        Width = width;
        Height = height;
    }

    public override string Key => ItemCollectionsRow.ExploreAllKey;
}

/// <summary>An episode card on the series page (TvDetailEpisodeRail, series geometry): 180x101 still, "S01E02 · Title", date and runtime.</summary>
public sealed partial class EpisodeView : INotifyPropertyChanged
{
    public EpisodeView(EpisodeCard episode, bool isCurrent) : this(episode, isCurrent, null, 180, 101) { }

    private readonly bool _layoutV2;
    private readonly UiResourceOwner? _owner;
    private BitmapImage? _still;
    private CalendarArtwork.CardArt? _art;
    private readonly ItemDetail? _series;
    private readonly bool _showTitleArt;
    private readonly EpisodeImagePreference _episodeImages;

    internal EpisodeView(EpisodeCard episode, bool isCurrent, UiResourceOwner? owner, double width, double height, bool layoutV2 = false,
        ItemDetail? series = null, bool showTitleArt = true, EpisodeImagePreference episodeImages = EpisodeImagePreference.Unknown)
    {
        _layoutV2 = layoutV2;
        _owner = owner;
#if DEBUG_SERVER
        if (owner is not null) Services.DebugUiMemory.State.Track(this, Services.DebugUiObjectKind.DetailModel);
#endif
        CardWidth = width;
        CardHeight = height;
        Episode = episode;
        _series = series;
        _showTitleArt = showTitleArt;
        _episodeImages = episodeImages;
        _art = episode.RailArtwork(series, showTitleArt, episodeImages);
        CurrentVisibility = isCurrent && !_layoutV2 ? Visibility.Visible : Visibility.Collapsed;
    }

    public double CardWidth { get; }
    public double CardHeight { get; }

    public EpisodeCard Episode { get; private set; }

    public void Update(EpisodeCard episode)
    {
        var previousStill = StillUrl;
        Episode = episode;
        _art = episode.RailArtwork(_series, _showTitleArt, _episodeImages);
        if (!ArtworkIdentity.SameSource(previousStill, StillUrl)) ReleaseStill();
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(string.Empty));
    }

    public string Caption => _layoutV2 && Episode.EpisodeNumber > 0
        ? $"{Episode.EpisodeNumber}{(Episode.LastEpisodeNumber > Episode.EpisodeNumber ? $"\u2013{Episode.LastEpisodeNumber}" : "")}  {Episode.Title}"
        : Episode.Caption;

    public string CaptionMeta => Episode.CaptionMeta;

    /// <summary>The active Play target retains its 2px border after focus leaves the rail (TvDetailEpisodeRail.kt).</summary>
    public Visibility CurrentVisibility { get; private set; }

    public event PropertyChangedEventHandler? PropertyChanged;

    public void SetCurrent(bool current)
    {
        var visibility = current && !_layoutV2 ? Visibility.Visible : Visibility.Collapsed;
        if (CurrentVisibility != visibility)
        {
            CurrentVisibility = visibility;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(CurrentVisibility)));
        }
    }

    private Uri? StillUrl => _art?.Kind == CalendarArtwork.ArtKind.Still ? _art.Value.Url : null;

    public Uri? ArtLogoUrl => _art?.Kind == CalendarArtwork.ArtKind.Logo ? _art.Value.Url : null;
    public Uri? ArtPosterUrl => _art?.PosterUrl;
    public Uri? ArtWideUrl => _art?.WideBackgroundUrl;
    public Visibility WatchedStillVisibility => StillUrl is not null ? WatchedVisibility : Visibility.Collapsed;

    public BitmapImage? Still => StillUrl is { } url
        ? _still ??= Services.Artwork.Load(url, width: (int)CardWidth, owner: _owner, kind: "wide")
        : null;

    internal void ReleaseStill()
    {
        if (_still is { } image) Services.Artwork.Track(image)?.Release();
        _still = null;
    }

    public Visibility ProgressVisibility => (!_layoutV2 || !Episode.Played) && Episode.Progress is > 0 ? Visibility.Visible : Visibility.Collapsed;

    // The keyline bar is inset 10 on each side (SkylineWatchProgressStyle).
    public double ProgressFillWidth => Math.Max(0, (CardWidth - 2 * (_layoutV2 ? LayoutV2.Tokens.ProgressInset : 10))
        * Math.Clamp(Episode.Progress ?? 0, 0, 1));

    public Visibility WatchedVisibility => Episode.Played ? Visibility.Visible : Visibility.Collapsed;
}

/// <summary>A cast member with a round photo, name and role.</summary>
public sealed partial class CastView
{
    public CastView(CastMember member) : this(member, null, 100, false) { }

    internal CastView(CastMember member, UiResourceOwner? owner, double width, bool reserveRole)
    {
#if DEBUG_SERVER
        if (owner is not null) Services.DebugUiMemory.State.Track(this, Services.DebugUiObjectKind.DetailModel);
#endif
        CardWidth = width;
        Member = member;
        RoleVisibility = reserveRole || !string.IsNullOrWhiteSpace(member.Role) ? Visibility.Visible : Visibility.Collapsed;
        PlaceholderVisibility = member.PhotoUrl is null ? Visibility.Visible : Visibility.Collapsed;
        if (member.PhotoUrl is not null)
        {
            Photo = Services.Artwork.Load(member.PhotoUrl, width: (int)CardWidth, owner: owner);
        }
    }

    public double CardWidth { get; }

    public CastMember Member { get; }

    public string Name => Member.Name;

    public string Role => Member.Role ?? string.Empty;

    public Visibility RoleVisibility { get; }

    public BitmapImage? Photo { get; }

    public Visibility PlaceholderVisibility { get; }
}

/// <summary>A local extra or supported remote trailer (TvDetailTrailersSection).</summary>
public sealed partial class TrailerView
{
    public TrailerView(TrailerCard card) : this(card, null, 235, 132) { }

    internal TrailerView(TrailerCard card, UiResourceOwner? owner, double width, double height)
    {
#if DEBUG_SERVER
        if (owner is not null) Services.DebugUiMemory.State.Track(this, Services.DebugUiObjectKind.DetailModel);
#endif
        CardWidth = width;
        CardHeight = height;
        Card = card;
        Thumbnail = card.ThumbnailUrl is { } url ? Services.Artwork.Load(url, width: (int)CardWidth, owner: owner, kind: "wide") : null;
    }

    public double CardWidth { get; }
    public double CardHeight { get; }

    public TrailerCard Card { get; }
    public string Title => Card.Title;
    public string Secondary => Card.Secondary ?? string.Empty;
    public BitmapImage? Thumbnail { get; }
    public Visibility PlaceholderVisibility => Thumbnail is null ? Visibility.Visible : Visibility.Collapsed;
    public Visibility SecondaryVisibility => Card.Secondary is null ? Visibility.Collapsed : Visibility.Visible;
}

public sealed partial class DetailFactView(DetailFact fact, int index)
{
    public string Label => fact.Label.ToUpperInvariant();
    public string Value => fact.Value;
    public Visibility DividerVisibility => index == 0 ? Visibility.Collapsed : Visibility.Visible;
}

/// <summary>A selector row preserves its catalog identity while subtitle rows are sorted for display.</summary>
public sealed partial class PlaybackOptionView(PlaybackSelectorOption option, int index)
{
    public PlaybackSelectorOption Option { get; } = option;
    public int Index { get; } = index;
    public Visibility CheckVisibility => Option.IsSelected ? Visibility.Visible : Visibility.Collapsed;
    public Visibility DetailVisibility => string.IsNullOrWhiteSpace(Option.Detail) ? Visibility.Collapsed : Visibility.Visible;
    public string AutomationName => string.IsNullOrWhiteSpace(Option.Detail) ? Option.Title : Option.Title + ", " + Option.Detail;
}

/// <summary>A tab in the series mode row: "Show" (no season), then each season (TvSeriesModePicker).</summary>
public sealed partial class SeasonView
{
    public SeasonView(SeasonChoice? season) => Season = season;

    /// <summary>
    /// Always set: the season row lists seasons only, and More > Show Series Info replaced the
    /// former Show tab (TvSeasonPicker.kt). Nullable for the empty-row case.
    /// </summary>
    public SeasonChoice? Season { get; private set; }

    public string Title => Season?.Title ?? string.Empty;

    /// <summary>A re-read of the same season (its watched state changed); the tab's title is unchanged.</summary>
    public void Refresh(SeasonChoice season)
    {
        if (Season?.Number == season.Number) Season = season;
    }
}
