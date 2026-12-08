#if DEBUG_SERVER
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Windows.Storage;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Services;

/// <summary>Persists the layout comparison switches and applies them before the first page loads.</summary>
internal static class DebugLayoutPreview
{
    private const string V2Key = "debug.layout.v2";
    private const string MarginKey = "debug.layout.margin";
    private const string LandingOffsetKey = "debug.layout.landingOffset";
    private const string TextKey = "debug.layout.text";
    private const string DetailScrimKey = "debug.layout.detailScrim";
    private const string DetailLayoutKey = "debug.layout.detailLayout";

    private static string _activeMargin = "48";
    private static string _activeOffset = "0";
    private static string _activeText = "default";
    private static string _activeDetailScrim = "default";
    private static string _activeDetailLayout = "default";
    internal static bool UseV2 { get; private set; }
    internal static bool UseSharedHero => UseV2 || CompactDetail is not null;
    private static string SavedV2 => ReadSaved(V2Key, "on");
    internal static DetailPreviewLayout? CompactDetail { get; private set; }
    internal static bool UseArtDetailScrim => _activeDetailScrim == "art";
    private static string SavedMargin => ReadSaved(MarginKey, "default");
    private static string SavedOffset => ReadSaved(LandingOffsetKey, "0");
    private static string SavedText => ReadSaved(TextKey, "default");
    private static string SavedDetailScrim => ReadSaved(DetailScrimKey, "default");
    private static string SavedDetailLayout => ReadSaved(DetailLayoutKey, "default");

    private static string ReadSaved(string key, string fallback) =>
        ApplicationData.Current.LocalSettings.Values.TryGetValue(key, out var value) && value is string saved ? saved : fallback;

    internal static void ApplySaved(Func<ResourceDictionary> getResources)
    {
        UseV2 = SavedV2 == "on";
        var margin = SavedMargin;
        var offset = SavedOffset;
        var text = SavedText;
        var detailScrim = SavedDetailScrim;
        var detailLayout = SavedDetailLayout;
        if (margin != "tvos" && offset != "28" && text != "floor" && detailScrim != "art" && detailLayout != "compact")
            return;

        try
        {
            // Pages search the last app-level merged dictionary first. Skyline's own styles still
            // resolve tokens in their source dictionary, so shadow those styles with typed setters.
            // Build the overlay before attaching it so a failed style lookup leaves the default layout.
            var resources = getResources();
            var preview = new ResourceDictionary();
            void Override(string key, object value) => preview[key] = value;

            void OverrideStyled(string key, object value, Type targetType, DependencyProperty property, params string[] styleKeys)
            {
                Override(key, value);
                foreach (var styleKey in styleKeys)
                {
                    if (preview.TryGetValue(styleKey, out var existing) && existing is Style shadow)
                    {
                        shadow.Setters.Add(new Setter(property, value));
                        continue;
                    }

                    if (resources[styleKey] is not Style basedOn)
                        throw new InvalidOperationException($"Skyline layout style is missing: {styleKey}");

                    var style = new Style(targetType) { BasedOn = basedOn };
                    style.Setters.Add(new Setter(property, value));
                    preview.Add(styleKey, style);
                }
            }

            void OverrideInset(string key, Thickness value, Type targetType, DependencyProperty property, params string[] styleKeys)
                => OverrideStyled(key, value, targetType, property, styleKeys);

            void OverrideDouble(string key, double value, Type targetType, DependencyProperty property, params string[] styleKeys)
                => OverrideStyled(key, value, targetType, property, styleKeys);

            if (margin == "tvos")
            {
                // Keep the pre-48 epx Bale layout for comparisons with the same build.
                const double chrome = 44;
                const double content = 40;
                const double detail = 50;
                const double auth = 45;
                const double pushed = 40;
                Override("SkylineSafeXChrome", chrome);
                Override("SkylineSafeXContent", content);
                Override("SkylineSafeXDetail", detail);
                Override("SkylineSafeXAuth", auth);
                Override("SkylineSafeXPushed", pushed);
                Override("SkylineTopBarInset", new Thickness(chrome, 28, chrome, 0));
                OverrideInset("SkylineProfilePanelInset", new Thickness(0, 66, chrome, 0),
                    typeof(SkylinePanel), FrameworkElement.MarginProperty, "SkylineProfilePanelStyle");
                Override("SkylineMarqueeInset", new Thickness(chrome, 0, 0, 0));
                OverrideInset("SkylineBrowseRailInset", new Thickness(chrome, 7, content, 7),
                    typeof(ListView), RailLayout.ContentInsetProperty, "SkylineBrowseRailStyle");
                OverrideInset("SkylineBrowseHeaderInset", new Thickness(chrome, 0, content, 0),
                    typeof(StackPanel), FrameworkElement.MarginProperty, "SkylineBrowseHeaderLayoutStyle");
                OverrideInset("SkylineRequestsRailInset", new Thickness(chrome, 13, chrome, 13),
                    typeof(ListView), RailLayout.ContentInsetProperty, "SkylineRequestRailStyle");
                OverrideInset("SkylineRequestsHeaderInset", new Thickness(chrome, 0, chrome, 0),
                    typeof(StackPanel), FrameworkElement.MarginProperty, "SkylineRequestsHeaderLayoutStyle");
                OverrideInset("SkylineRequestMarqueeInset", new Thickness(chrome, 70, 0, 0),
                    typeof(StackPanel), FrameworkElement.MarginProperty, "SkylineRequestMarqueeStyle", "SkylineRequestPreviewSkeletonStyle");
                OverrideInset("SkylineRequestSkeletonRowInset", new Thickness(chrome, 270, 0, 0),
                    typeof(StackPanel), FrameworkElement.MarginProperty, "SkylineRequestSkeletonRowStyle");
                OverrideInset("SkylineRequestToastInset", new Thickness(chrome, 0, chrome, 20),
                    typeof(Border), FrameworkElement.MarginProperty, "SkylineRequestToastStyle");
                OverrideInset("SkylineSettingsLayoutInset", new Thickness(chrome, 40, chrome, 40),
                    typeof(Grid), Grid.PaddingProperty, "SkylineSettingsLayoutStyle");
                OverrideInset("SkylineMediaRailHeaderInset", new Thickness(content, 0, content, 0),
                    typeof(StackPanel), FrameworkElement.MarginProperty, "SkylineMediaRailHeaderLayoutStyle");
                // A grid container already contributes the final 20 epx horizontal gap.
                Override("SkylineLibraryBrowseGridPadding", new Thickness(content, 108, 20, 40));
                OverrideInset("SkylineLibraryCollectionsInset", new Thickness(content, 125, content - 20, 40),
                    typeof(ScrollViewer), Control.PaddingProperty, "SkylineCollectionsScrollerStyle");
                Override("SkylinePersonalInlineGridPadding", new Thickness(content, 12, content - 20, 24));
                OverrideInset("SkylinePersonalFallbackCaptionInset", new Thickness(content, 94, content, 0),
                    typeof(TextBlock), FrameworkElement.MarginProperty, "SkylinePersonalFallbackCaptionStyle");
                Override("SkylinePersonPagePadding", new Thickness(content, 24, content - 20, 36));
                Override("SkylineProfilesPickerInset", new Thickness(content, 30, content, 30));
                OverrideInset("SkylineProfileEditorInset", new Thickness(content, 30, content, 0),
                    typeof(Grid), FrameworkElement.MarginProperty, "SkylineProfileEditorLayoutStyle");
                Override("SkylineCatalogPagePadding", new Thickness(pushed, 30, pushed - 20, 40));
                Override("SkylinePersonalGridPadding", new Thickness(12, 11, 20, 40));
                OverrideInset("SkylinePersonalHeaderInset", new Thickness(12, 94, content, 8),
                    typeof(StackPanel), FrameworkElement.MarginProperty, "SkylinePersonalHeaderStyle");
                OverrideInset("SkylineLibraryRefillWarningInset", new Thickness(content, 16, content, 16),
                    typeof(Border), Border.PaddingProperty, "SkylineLibraryRefillWarningStyle");
                OverrideInset("SkylineLibraryAlphabetCollapsedMargin", new Thickness(0, 72, 16, 48),
                    typeof(ScrollViewer), FrameworkElement.MarginProperty, "SkylineLibraryAlphabetRailStyle");
                Override("SkylineLibraryAlphabetExpandedMargin", new Thickness(0, 110, 16, 80));
                OverrideInset("SkylineAuthLayoutInset", new Thickness(auth, 30, auth, 30),
                    typeof(Grid), FrameworkElement.MarginProperty, "SkylineAuthLayoutStyle");
                Override("SkylineSearchResultsPadding", new Thickness(content, 2, content - 20, 40));
                Override("SkylineSearchPeopleSectionMargin", new Thickness(-content, 12, 20 - content, 0));
                OverrideInset("SkylineSearchPeopleRailInset", new Thickness(content, 6, content, 6),
                    typeof(ListView), RailLayout.ContentInsetProperty, "SkylineSearchPeopleRailStyle");
                OverrideInset("SkylineDetailHeaderInset", new Thickness(detail, 0, detail, 0),
                    typeof(StackPanel), FrameworkElement.MarginProperty, "SkylineDetailRailHeaderLayoutStyle");
                Override("SkylineDetailHeroInset", new Thickness(detail, 58, detail, 0));
                Override("SkylineDetailSeriesHeroInset", new Thickness(detail, 37, detail, 0));
                Override("SkylineDetailSeasonInset", new Thickness(detail, 4, detail, 4));
                OverrideInset("SkylineDetailCastInset", new Thickness(detail, 6, detail, 6),
                    typeof(ListView), RailLayout.ContentInsetProperty, "SkylineDetailCastRailStyle");
                OverrideInset("SkylineDetailEpisodeSkeletonInset", new Thickness(detail, 6, detail, 6),
                    typeof(StackPanel), StackPanel.PaddingProperty, "SkylineDetailEpisodeSkeletonRailStyle");
                OverrideInset("SkylineDetailNoEpisodesInset", new Thickness(detail, 8, detail, 8),
                    typeof(TextBlock), TextBlock.PaddingProperty, "SkylineDetailNoEpisodesStyle");
                OverrideInset("SkylineDetailEpisodeRailInset", new Thickness(detail, 6, 0, 6),
                    typeof(ListView), RailLayout.ContentInsetProperty, "SkylineDetailEpisodeRailStyle");
                OverrideInset("SkylineDetailTrailerRailInset", new Thickness(detail, 6, detail, 6),
                    typeof(ListView), RailLayout.ContentInsetProperty, "SkylineDetailExtraRailStyle");
                OverrideInset("SkylineDetailRelatedRailInset", new Thickness(detail, 6, detail, 6),
                    typeof(ListView), RailLayout.ContentInsetProperty, "SkylineDetailRelatedRailStyle");
                OverrideInset("SkylineDetailFactsInset", new Thickness(detail - 20, 0, detail - 20, 0),
                    typeof(Button), FrameworkElement.MarginProperty, "SkylineDetailFactsStopStyle");
                OverrideInset("SkylineRequestHeroInset", new Thickness(detail, 58, detail, 0),
                    typeof(StackPanel), FrameworkElement.MarginProperty, "SkylineRequestHeroStyle");
                OverrideInset("SkylineRequestDetailRailInset", new Thickness(detail, 0, detail, 0),
                    typeof(ListView), RailLayout.ContentInsetProperty, "SkylineRequestDetailRailStyle");
            }

            if (offset == "28")
                Override("SkylineLandingOffset", new Thickness(0, 28, 0, 0));

            if (text == "floor")
            {
                // D10 A/B comparison: tvOS sizes are now the default; "floor" restores Microsoft Xbox minimums (>=15 main, >=12 minor).
                const double captionTitle = 15d;
                const double captionTitleLine = 18d;
                const double captionSubtitle = 12d;
                const double captionSubtitleLine = 15.5d;
                const double episodeTitle = 15d;
                const double episodeTitleLine = 18d;
                const double episodeMeta = 12d;
                const double episodeMetaLine = 15d;
                const double trailerTitle = 15d;
                const double trailerSecondary = 12d;
                const double settingsHeader = 12.04d;
                const double pickerSubtitle = 12.04d;
                const double pickerSubtitleLine = 15.48d;
                const double pickerHint = 12.04d;
                const double pickerHintLine = 15.48d;
                const double pickerDetail = 12.04d;
                const double pickerDetailLine = 15.48d;
                const double dialogMessage = 12.04d;
                const double dialogMessageLine = 17d;
                const double actionPopoverRow = 12d;
                const double monoEyebrow = 12.04d;
                const double collectionsEyebrow = 12.04d;
                const double requestEyebrow = 12.04d;
                const double gridEmptyTitle = 15.48d;
                const double gridEmptyBody = 12.04d;

                OverrideDouble("SkylineCaptionTitleSize", captionTitle, typeof(TextBlock), TextBlock.FontSizeProperty,
                    "SkylineMediaCardTitleStyle", "SkylineDetailPosterTitleStyle", "SkylineCatalogCardTitleStyle",
                    "SkylineRequestCardTitleStyle", "SkylineRequestFocusedTitleStyle");
                OverrideDouble("SkylineCaptionTitleLineHeight", captionTitleLine, typeof(TextBlock), TextBlock.LineHeightProperty,
                    "SkylineMediaCardTitleStyle", "SkylineCatalogCardTitleStyle",
                    "SkylineRequestCardTitleStyle", "SkylineRequestFocusedTitleStyle");
                OverrideDouble("SkylineCaptionSubtitleSize", captionSubtitle, typeof(TextBlock), TextBlock.FontSizeProperty,
                    "SkylineMediaCardSubtitleStyle", "SkylineMediaCardFallbackStyle", "SkylineDetailPosterSubtitleStyle",
                    "SkylineCatalogCardSubtitleStyle", "SkylineRequestCardSubtitleStyle");
                OverrideDouble("SkylineCaptionSubtitleLineHeight", captionSubtitleLine, typeof(TextBlock), TextBlock.LineHeightProperty,
                    "SkylineMediaCardSubtitleStyle", "SkylineCatalogCardSubtitleStyle", "SkylineRequestCardSubtitleStyle");
                OverrideDouble("SkylineDetailEpisodeTitleSize", episodeTitle, typeof(TextBlock), TextBlock.FontSizeProperty,
                    "SkylineDetailEpisodeTitleStyle");
                OverrideDouble("SkylineDetailEpisodeTitleLineHeight", episodeTitleLine, typeof(TextBlock), TextBlock.LineHeightProperty,
                    "SkylineDetailEpisodeTitleStyle");
                OverrideDouble("SkylineDetailEpisodeTitleLineHeight", episodeTitleLine, typeof(Border), FrameworkElement.HeightProperty,
                    "SkylineDetailEpisodeSkeletonTitleStyle");
                OverrideDouble("SkylineDetailEpisodeMetadataSize", episodeMeta, typeof(TextBlock), TextBlock.FontSizeProperty,
                    "SkylineDetailEpisodeMetadataStyle");
                OverrideDouble("SkylineDetailEpisodeMetadataLineHeight", episodeMetaLine, typeof(TextBlock), TextBlock.LineHeightProperty,
                    "SkylineDetailEpisodeMetadataStyle");
                OverrideDouble("SkylineDetailEpisodeMetadataLineHeight", episodeMetaLine, typeof(Border), FrameworkElement.HeightProperty,
                    "SkylineDetailEpisodeSkeletonMetadataStyle");
                OverrideDouble("SkylineDetailTrailerTitleSize", trailerTitle, typeof(TextBlock), TextBlock.FontSizeProperty,
                    "SkylineDetailTrailerTitleStyle");
                OverrideDouble("SkylineDetailTrailerSecondarySize", trailerSecondary, typeof(TextBlock), TextBlock.FontSizeProperty,
                    "SkylineDetailTrailerSecondaryStyle");
                OverrideDouble("SkylineSettingsGroupHeaderSize", settingsHeader, typeof(TextBlock), TextBlock.FontSizeProperty,
                    "SkylineSettingsGroupHeaderStyle");
                OverrideDouble("SkylineSettingsPickerSubtitleSize", pickerSubtitle, typeof(TextBlock), TextBlock.FontSizeProperty,
                    "SkylineSettingsPickerSubtitleStyle");
                OverrideDouble("SkylineSettingsPickerSubtitleLineHeight", pickerSubtitleLine, typeof(TextBlock), TextBlock.LineHeightProperty,
                    "SkylineSettingsPickerSubtitleStyle");
                OverrideDouble("SkylineSettingsPickerHintSize", pickerHint, typeof(TextBlock), TextBlock.FontSizeProperty,
                    "SkylineSettingsPickerHintTextStyle");
                OverrideDouble("SkylineSettingsPickerHintLineHeight", pickerHintLine, typeof(TextBlock), TextBlock.LineHeightProperty,
                    "SkylineSettingsPickerHintTextStyle");
                OverrideDouble("SkylineSettingsPickerDetailSize", pickerDetail, typeof(TextBlock), TextBlock.FontSizeProperty,
                    "SkylineSettingsPickerDetailStyle");
                OverrideDouble("SkylineSettingsPickerDetailLineHeight", pickerDetailLine, typeof(TextBlock), TextBlock.LineHeightProperty,
                    "SkylineSettingsPickerDetailStyle");
                OverrideDouble("SkylineDialogMessageSize", dialogMessage, typeof(TextBlock), TextBlock.FontSizeProperty,
                    "SkylineDialogMessageStyle", "SkylineLinkQrAddressStyle");
                OverrideDouble("SkylineDialogMessageLineHeight", dialogMessageLine, typeof(TextBlock), TextBlock.LineHeightProperty,
                    "SkylineDialogMessageStyle", "SkylineLinkQrAddressStyle");
                OverrideDouble("SkylineActionPopoverRowTextSize", actionPopoverRow, typeof(Button), Control.FontSizeProperty,
                    "SkylineActionPopoverRowStyle");
                OverrideDouble("SkylineMonoEyebrowSize", monoEyebrow, typeof(TextBlock), TextBlock.FontSizeProperty,
                    "SkylineMonoEyebrowStyle", "SkylineLibraryCascadeHeaderStyle");
                OverrideDouble("SkylineCollectionsEyebrowSize", collectionsEyebrow, typeof(TextBlock), TextBlock.FontSizeProperty,
                    "SkylineCollectionsGroupHeaderStyle");
                OverrideDouble("SkylineRequestEyebrowSize", requestEyebrow, typeof(TextBlock), TextBlock.FontSizeProperty,
                    "SkylineRequestEyebrowStyle");
                OverrideDouble("SkylineGridEmptyTitleSize", gridEmptyTitle, typeof(TextBlock), TextBlock.FontSizeProperty,
                    "SkylineGridEmptyTitleStyle");
                OverrideDouble("SkylineGridEmptyBodySize", gridEmptyBody, typeof(TextBlock), TextBlock.FontSizeProperty,
                    "SkylineGridEmptyBodyStyle");
            }

            if (detailScrim == "art")
            {
                // Art-forward Detail top band preview (owner 2026-12-01): expand Detail/RequestDetail ArtBox
                // to the full 960x540 canvas so MaskedArt's elliptical scrim reveals artwork across the top band.
                const double detailArtWidth = 960d;
                const double detailArtHeight = 540d;
                OverrideDouble("SkylineDetailArtBoxWidth", detailArtWidth, typeof(Grid), FrameworkElement.WidthProperty,
                    "SkylineDetailArtBoxStyle");
                OverrideDouble("SkylineDetailArtBoxHeight", detailArtHeight, typeof(Grid), FrameworkElement.HeightProperty,
                    "SkylineDetailArtBoxStyle");
            }

            DetailPreviewLayout? compact = null;
            if (detailLayout == "compact" && !UseV2)
            {
                compact = new DetailPreviewLayout(key => (double)(preview.TryGetValue(key, out var value) ? value : resources[key]));
                var screen = compact.Screen;
                // Detail first rows that run past the bottom line with this type ramp (docs/design-review.md, "Detail first screen").
                var past = compact.Shortfalls.Where(pair => pair.Value > 0)
                    .Select(pair => FormattableString.Invariant($"{pair.Key} {pair.Value} epx")).ToList();
                if (past.Count > 0)
                    Log.Info(FormattableString.Invariant($"Compact Detail runs past y={screen.FirstRowBottom}: ") + string.Join(", ", past));
                const double side = RailSlotLayout.XboxSafeInset;
                // Compact geometry takes precedence over the optional legacy landing offset.
                Override("SkylineLandingOffset", new Thickness(0));
                Override("SkylineLandingMarqueeHeight", screen.LandingRowsTop);
                Override("SkylineLandingRowsInset", new Thickness(0, screen.LandingRowsTop, 0, 0));
                // One complete landing row per screen: neighbours stay off it while a row is heading-aligned.
                Override("SkylineRowGap", new Thickness(0, 0, 0, compact.LandingRowGap));
                Override("SkylineDetailHeroInset", new Thickness(side, screen.ActionsTop, side, 0));
                Override("SkylineDetailSeriesHeroInset", new Thickness(side, screen.ActionsTop, side, 0));
                Override("SkylineDetailLeafBodyInset", new Thickness(0));
                Override("SkylineDetailSeriesBodyInset", new Thickness(0));
                Override("SkylineDetailSeasonInset", new Thickness(side, screen.SeasonInset, side, screen.SeasonInset));
                OverrideInset("SkylineDetailHeaderInset", new Thickness(side, 0, side, 0),
                    typeof(StackPanel), FrameworkElement.MarginProperty, "SkylineDetailRailHeaderLayoutStyle");
                Override("SkylineDetailPreviewHeaderGap", screen.HeaderGap);
                Override("SkylineDetailPreviewTrailerGap", compact.Trailers.CaptionGap);
                OverrideDouble("SkylineDetailTrailerTitleHeight", compact.Trailers.Caption,
                    typeof(TextBlock), FrameworkElement.HeightProperty, "SkylineDetailTrailerTitleStyle");
                OverrideDouble("SkylineDetailTrailerSecondaryHeight", compact.Trailers.Secondary,
                    typeof(TextBlock), FrameworkElement.HeightProperty, "SkylineDetailTrailerSecondaryStyle");
                RailSlotTokens.AddDetailPreview(resources, preview, compact);
            }

            resources.MergedDictionaries.Add(preview);
            CompactDetail = compact;
            _activeMargin = margin == "tvos" ? "tvos" : "48";
            _activeOffset = offset;
            _activeText = text == "floor" ? "floor" : "default";
            _activeDetailScrim = detailScrim == "art" ? "art" : "default";
            _activeDetailLayout = compact is not null ? "compact" : "default";
            Log.Info($"Debug layout preview applied: margin={_activeMargin} landing-offset={_activeOffset} text={_activeText} detail-scrim={_activeDetailScrim} detail-layout={_activeDetailLayout} v2={(UseV2 ? "on" : "off")}");
        }
        catch (Exception ex)
        {
            Log.Error("Debug layout preview", ex);
        }
    }

    internal static string BottomHint { get; private set; } = "off";

    private static void SetBottomHint(string mode)
    {
        if (BottomHint == mode) return;
        BottomHint = mode;
        if (ShellPage.Current?.DebugContentPage is BrowsePage browse) browse.RefreshBottomHint();
    }

    internal static string Describe() =>
        $"layout active: margin={_activeMargin} landing-offset={_activeOffset} text={_activeText} detail-scrim={_activeDetailScrim} detail-layout={_activeDetailLayout} v2={(UseV2 ? "on" : "off")} bottom-hint={BottomHint}\n" +
        $"layout next launch: margin={SavedMargin} landing-offset={SavedOffset} text={SavedText} detail-scrim={SavedDetailScrim} detail-layout={SavedDetailLayout} v2={SavedV2}\n";

    internal static bool TrySet(IReadOnlyDictionary<string, string> query)
    {
        var values = ApplicationData.Current.LocalSettings.Values;
        if (query.Count == 1 && query.GetValueOrDefault("reset") == "1")
        {
            values.Remove(V2Key);
            values.Remove(MarginKey);
            values.Remove(LandingOffsetKey);
            values.Remove(TextKey);
            values.Remove(DetailScrimKey);
            values.Remove(DetailLayoutKey);
            SetBottomHint("off");
            return true;
        }

        if (query.Count == 0 || query.Any(option => option.Key switch
        {
            "bottom-hint" => option.Value is not ("glow" or "ghost" or "off"),
            "v2" => option.Value is not ("on" or "off"),
            "margin" => option.Value is not ("tvos" or "48"),
            "landing-offset" => option.Value is not ("0" or "28"),
            "text" => option.Value is not ("tvos" or "floor" or "default"),
            "detail-layout" => option.Value is not ("default" or "compact"),
            "detail-scrim" => option.Value is not ("default" or "art"),
            _ => true,
        }))
            return false;

        if (query.TryGetValue("v2", out var v2)) values[V2Key] = v2;
        if (query.TryGetValue("margin", out var margin)) values[MarginKey] = margin;
        if (query.TryGetValue("landing-offset", out var offset)) values[LandingOffsetKey] = offset;
        if (query.TryGetValue("text", out var text)) values[TextKey] = text;
        if (query.TryGetValue("detail-scrim", out var detailScrim)) values[DetailScrimKey] = detailScrim;
        if (query.TryGetValue("detail-layout", out var detailLayout)) values[DetailLayoutKey] = detailLayout;
        if (query.TryGetValue("bottom-hint", out var hint)) SetBottomHint(hint);
        return true;
    }
}
#endif
