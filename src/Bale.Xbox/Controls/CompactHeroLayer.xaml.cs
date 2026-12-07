using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Imaging;

namespace Bale.Xbox.Controls;

/// <summary>The root PageFrame keeps this visual tree mounted across a landing/Detail handoff.</summary>
public sealed partial class CompactHeroLayer : UserControl
{
    private readonly DispatcherTimer _logoGrace = new() { Interval = TimeSpan.FromMilliseconds(700) };
    private readonly TranslateTransform _scroll = new();
    private UiResourceOwner? _logoOwner;
    private MaskedArt? _art;
    private AmbientTint.WashAnimation? _wash;
    private Uri? _backdrop;
    private Uri? _logo;
    private HeroMetadata? _metadata;
    private MediaCard? _landingCard;
    private HeroMetadata? _landingMetadata;
    private string? _landingCredit;
    private bool _loaded;
    private bool _detail;
    private LayoutTokens? _layoutV2;
    private EdgeFade? _infoFade;
    private string? _detailCredit;
    private PlaybackSummaryValues? _playback;

    public CompactHeroLayer()
    {
        InitializeComponent();
        Loaded += OnLoaded;
        _logoGrace.Tick += (_, _) => ShowFallback();
        Editorial.Logo.ImageOpened += (_, _) =>
        {
#if DEBUG_SERVER
            DebugDetailOpenTiming.Shared.MarkArt(logo: true);
#endif
            _logoGrace.Stop();
            Editorial.Logo.Opacity = 1;
            Editorial.HeadingGroup.Opacity = 0;
        };
        Editorial.Logo.ImageFailed += (_, _) =>
        {
#if DEBUG_SERVER
            DebugDetailOpenTiming.Shared.MarkArt(logo: true);
#endif
            ShowFallback();
        };
    }

    internal void Configure(DetailFirstScreenLayout layout)
    {
        Editorial.UseCompactLayout(layout);
        Info.Margin = new Thickness(RailSlotLayout.XboxSafeInset, layout.HeroTop, 0, 0);
        Info.Spacing = layout.SectionGap;
        Info.RenderTransform = _scroll;
        VideoDetails.Height = layout.Type.VideoDetails;
    }

    internal void ConfigureV2(LayoutTokens tokens)
    {
        _layoutV2 = tokens;
        UseLayoutRounding = false;
        Editorial.UseLayoutV2(tokens);
        Info.Margin = new Thickness(tokens.ContentLeft, tokens.InfoBox.Logo.Top, 0, 0);
        Info.RenderTransform = _scroll;
        VideoDetails.Visibility = Visibility.Collapsed;
        Wash.Fill = LayoutV2.Surface;
        ArtBox.Width = tokens.BackdropWidth;
        ArtBox.Height = tokens.Backdrop.Height;
    }

    internal TitleBlock EditorialBlock => Editorial;

    internal string? ContentId { get; private set; }

    internal void ShowLanding(MediaCard card)
    {
        if (_landingCard?.ContentId != card.ContentId)
        {
            _landingMetadata = null;
            _landingCredit = null;
        }
        if (_layoutV2 is null && (_detail || _landingCard is null || !_landingCard.SpecBadges.SequenceEqual(card.SpecBadges)))
            VideoDetails.ShowBadges(card.SpecBadges);
        _detail = false;
        _playback = null;
        _landingCard = card;
        Editorial.SetTitle(card.Title);
        Editorial.SetOverview(card.Type == "episode" ? HeroMetadata.EpisodeSynopsis(card.EpisodeTitle, card.Overview) : card.Overview);
        UpdateLandingDetails();
        SetMetadata(_landingMetadata ?? card.CompactMetadata);
        SetArtwork(card.ContentId, card.LogoUrl, card.BackdropUrl);
    }

    internal void EnrichLanding(string contentId, HeroMetadata? metadata, string? credit)
    {
        if (_detail || ContentId != contentId) return;
        _landingMetadata = metadata;
        _landingCredit = credit;
        SetMetadata(metadata ?? _landingCard?.CompactMetadata);
        UpdateLandingDetails();
    }

    private void UpdateLandingDetails() => Editorial.SetCredit(_layoutV2 is null ? _landingCredit
        : DetailsLine.Landing(_landingCredit, _landingCard?.OverlayResolution, _landingCard?.OverlayAudioChannels));

    internal void ReturnToLanding()
    {
        SetScrollOffset(0);
        _infoFade?.Dispose();
        _infoFade = null;
        if (_landingCard is { } card) ShowLanding(card);
    }

    internal void ShowDetail(ItemDetail detail, EpisodeCard? episode, ItemDetail? routedEpisode, bool keepLandingArt)
    {
        _detail = true;
        // Only the editorial block scrolls. The wash and backdrop sit outside this viewport.
        if (_layoutV2 is { } tokens)
            _infoFade ??= EdgeFade.Attach(InfoViewport, vertical: true, topFade: tokens.InfoBoxTopFade);
        if (!keepLandingArt)
            SetArtwork(detail.ContentId, detail.LogoUrl, detail.BackdropUrl);
        if (!keepLandingArt || detail.ContentId == ContentId)
            Editorial.SetTitle(detail.Title);
        _detailCredit = detail.CreditLine;
        if (_layoutV2 is null) Editorial.SetCredit(_detailCredit);
        ShowEditorial(detail, episode, routedEpisode);
    }

    internal void ShowEditorial(ItemDetail detail, EpisodeCard? episode, ItemDetail? routedEpisode)
    {
        SetMetadata(_layoutV2 is not null ? HeroMetadata.FromDetail(detail)
            : routedEpisode is null ? HeroMetadata.FromDetail(detail, episode) : HeroMetadata.FromEpisode(routedEpisode, detail));
        Editorial.SetOverview(episode?.HeroSynopsis ??
            (routedEpisode is not null ? HeroMetadata.EpisodeSynopsis(routedEpisode.Subtitle, routedEpisode.Overview)
                : detail.Type == "episode" ? HeroMetadata.EpisodeSynopsis(detail.Subtitle, detail.Overview) : detail.Overview));
    }

    internal void ShowPlayback(PlaybackSummaryValues values)
    {
        var changed = _playback != values;
        _playback = values;
        if (_layoutV2 is not null)
            Editorial.SetCredit(LayoutV2Editorial.Details(_detailCredit, values));
        else if (changed)
            VideoDetails.ShowPlayback(values);
    }

    internal void SetScrollOffset(double offset) => _scroll.Y = -offset;

    private void SetMetadata(HeroMetadata? metadata)
    {
        if (_metadata == metadata) return;
        _metadata = metadata;
        Editorial.SetMetadata(metadata);
    }

    private void SetArtwork(string contentId, Uri? logo, Uri? backdrop)
    {
        if (ContentId != contentId)
        {
            ContentId = contentId;
#if DEBUG_SERVER
            DebugUiMemory.State.Count(DebugUiCounter.HeroLayerRebuild);
#endif
        }

        if (!Equals(_logo, logo)) SetLogo(logo);

        if (!Equals(_backdrop, backdrop))
        {
            var same = ArtworkIdentity.SameSource(_backdrop, backdrop);
            _backdrop = backdrop;
            if (_loaded)
            {
                if (same && backdrop is not null) _art?.Show(backdrop); // Refresh the signed URL for a later restore.
                else ShowBackdrop();
            }
        }
    }

    private void SetLogo(Uri? logo)
    {
        var same = ArtworkIdentity.SameSource(_logo, logo);
        _logo = logo;
        if (same)
        {
            Artwork.RefreshSource(Editorial.Logo.Source as BitmapImage, logo);
            return;
        }

        _logoGrace.Stop();
        Editorial.Logo.Source = null;
        _logoOwner?.Close();
        _logoOwner = null;
        Editorial.Logo.Opacity = 0;
        Editorial.HeadingGroup.Opacity = logo is null ? 1 : 0;
        if (logo is null) return;
        _logoOwner = new(ex => Log.Info($"Hero art release hr=0x{unchecked((uint)ex.HResult):X8}"));
#if DEBUG_SERVER
        DebugDetailOpenTiming.Shared.ArtRequested(logo: true);
#endif
        Editorial.Logo.Source = Artwork.Load(logo, width: (int)Editorial.Logo.MaxWidth,
            height: (int)Math.Ceiling(Editorial.Logo.MaxHeight), priority: true, owner: _logoOwner, kind: "logo");
        _logoGrace.Start();
    }

    private void OnLoaded(object sender, RoutedEventArgs args)
    {
        if (_loaded) return;
        _loaded = true;
        try
        {
            Editorial.AttachTitleShadows();
            if (_layoutV2 is null) _wash = new AmbientTint.WashAnimation(Wash);
            _art = new MaskedArt(ArtBox, detail: true, layoutV2: _layoutV2);
            ShowBackdrop();
        }
        catch (Exception ex) { Log.Error("Compact hero art", ex); }
        Surface.Opacity = 1;
    }

    private void ShowBackdrop()
    {
        if (_backdrop is { } backdrop) _art?.Show(backdrop);
        else _art?.Hide();
        if (_wash is not null) AmbientTint.Apply(Wash, _backdrop, tint => _wash?.Show(tint));
    }

    private void ShowFallback()
    {
        _logoGrace.Stop();
        if (Editorial.Logo.Opacity == 0) Editorial.HeadingGroup.Opacity = 1;
    }

    internal void Release()
    {
        Loaded -= OnLoaded;
        _logoGrace.Stop();
        _logoOwner?.Close();
        Editorial.Logo.Source = null;
        _wash?.Dispose();
        _infoFade?.Dispose();
        _infoFade = null;
        UiResidency.RetirePage(this);
        _art = null;
        _wash = null;
    }
}
