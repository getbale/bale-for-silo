using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text.Json;
using System.Text.RegularExpressions;
using Bale.Core.Browse;
using Bale.Core.Layout;

namespace Bale.Core.Tests;

public sealed class UiTokensSpecTests
{
    // Implementation-only members with no independent value in the spec.
    private static readonly Dictionary<string, string> NotInSpec = new()
    {
        [nameof(LayoutTokens.CalendarTriangleWidth)] = "The mock derives the Calendar disclosure triangle width from its optical shape.",
        [nameof(LayoutTokens.CalendarTriangleHeight)] = "The mock derives the Calendar disclosure triangle height from its optical shape.",
        [nameof(LayoutTokens.CalendarTriangleOffset)] = "The mock shifts the triangle by one sixth of its height.",
        [nameof(LayoutTokens.Xbox)] = "Convenience instance. The Xbox fixture covers its platform and values.",
        [nameof(LayoutTokens.Snap)] = "General operation, exercised by the snapped sizes and positions.",
        [nameof(LayoutTokens.RowHeaderToViewport)] = "The viewport starts before the artwork so the app can draw the focus ring.",
        [nameof(LayoutTokens.HeadingRailTop)] = "The app's viewport coordinate, while the spec places the artwork.",
        [nameof(LayoutTokens.SeasonRailGap)] = "The app's viewport gap includes blank space for the focus ring.",
        [nameof(LayoutTokens.EpisodeRailHeight)] = "The app's viewport size includes the focus ring; the episode band is mapped.",
        [nameof(LayoutTokens.LandingViewportHeight)] = "The app's pinned first-row viewport extends to the screen edge.",
        [nameof(LayoutTokens.PinnedRowMinimumHeight)] = "The XAML row uses this minimum to implement first-screen pinning.",
        [nameof(LayoutTokens.LandingRowInnerHeight)] = "The XAML row uses this function for short or deferred rails.",
        [nameof(LayoutTokens.DialogInnerMaxHeight)] = "The app caps scrolling to the padded safe area; the static dialog render does not scroll.",
        [nameof(LayoutTokens.MenuDividerLine)] = "The overlay renderer draws a one-pixel divider inside the S gap.",
        [nameof(LayoutTokens.MenuHeaderTopInset)] = "The overlay renderer offsets its title by half the S gap.",
    };

    [Theory]
    [InlineData("xbox")]
    [InlineData("tvos")]
    [InlineData("roku")]
    public void CoreMatchesResolvedSpec(string platform)
    {
        using var document = ReadSpec(platform);
        var spec = document.RootElement;
        var t = new LayoutTokens(platform switch
        {
            "xbox" => LayoutPlatform.Xbox,
            "tvos" => LayoutPlatform.TvOs,
            "roku" => LayoutPlatform.Roku,
            _ => throw new ArgumentOutOfRangeException(nameof(platform)),
        });

        var tokens = new HashSet<string>();
        var colors = new HashSet<string>();

        void Token(string member, string path, object actual)
        {
            tokens.Add(member);
            Match(spec, path, actual);
        }
        void Color(string member, string path, object actual)
        {
            colors.Add(member);
            Match(spec, path, actual);
        }
        void Text(string member, string path, LayoutText text)
        {
            Token(member, path + ".size", text.Size);
            Token(member, path + ".line", text.LineHeight);
        }
        void Band(string member, string path, LayoutBand band)
        {
            Token(member, path + ".top", band.Top);
            Token(member, path + ".bottom", band.Bottom);
        }
        void Slots(string member, string kind, CardSlots slots)
        {
            string path = "derived.slots." + kind;
            string height = "derived.art." + kind + "_height";
            Token(member, path + ".minimum_width", slots.MinimumWidth);
            Token(member, path + ".width", slots.Width);
            Token(member, height, slots.Height);
            Token(member, path + ".pitch", slots.Pitch);
            Token(member, path + ".count", slots.Count);
            Token(member, path + ".left_positions", slots.LeftPositions);
            Token(member, kind == "cast" ? height : path + ".width", slots.ArtworkWidth);
            if (kind == "cast")
                Token(member, "derived.art.cast_left_offset", slots.ArtworkLeftOffset);
            else
                Assert.Equal(0, slots.ArtworkLeftOffset);
        }

        Token(nameof(t.Platform), "platform.canvas", new[] { t.Platform.Width, t.Platform.Height });
        Token(nameof(t.Platform), "platform.safe", new[] { t.Platform.SafeSide, t.Platform.SafeTop });
        Token(nameof(t.Platform), "platform.step", t.Platform.Step);
        Token(nameof(t.Unit), "unit", t.Unit);
        Token(nameof(LayoutTokens.DialogScrimOpacity), "colors.scrim.dialog.alpha", LayoutTokens.DialogScrimOpacity);
        Token(nameof(LayoutTokens.MenuScrimOpacity), "colors.scrim.menu.alpha", LayoutTokens.MenuScrimOpacity);
        Token(nameof(LayoutTokens.SynopsisLines), "tokens.count.synopsis_lines", LayoutTokens.SynopsisLines);
        Token(nameof(LayoutTokens.CardCaptionLines), "tokens.count.card_caption_lines", LayoutTokens.CardCaptionLines);
        Token(nameof(LayoutTokens.PosterAspect), "tokens.aspect.poster", LayoutTokens.PosterAspect);
        Token(nameof(LayoutTokens.WideAspect), "tokens.aspect.wide", LayoutTokens.WideAspect);
        Token(nameof(LayoutTokens.CastAspect), "tokens.aspect.cast", LayoutTokens.CastAspect);
        Token(nameof(LayoutTokens.InterUnitsPerEm), "tokens.inter.units_per_em", LayoutTokens.InterUnitsPerEm);
        Token(nameof(LayoutTokens.InterCapHeightUnits), "tokens.inter.cap_height", LayoutTokens.InterCapHeightUnits);
        Token(nameof(LayoutTokens.InterXHeightUnits), "tokens.inter.x_height", LayoutTokens.InterXHeightUnits);
        Token(nameof(LayoutTokens.InterAscentUnits), "tokens.inter.ascent", LayoutTokens.InterAscentUnits);
        Token(nameof(LayoutTokens.InterDescentUnits), "tokens.inter.descent", LayoutTokens.InterDescentUnits);
        Token(nameof(t.LogoMaxWidth), "pages.info.logo_max_width", t.LogoMaxWidth);
        Token(nameof(t.BackdropLeft), "pages.backdrop.left", t.BackdropLeft);
        Token(nameof(t.BackdropWidth), "pages.backdrop.width", t.BackdropWidth);
        Token(nameof(t.ProgressHeight), "tokens.card_progress_height", t.ProgressHeight);
        Token(nameof(t.ProgressInset), "pages.card_progress.inset", t.ProgressInset);
        Token(nameof(t.LabelOpticalCentreAboveBaseline), "derived.label.optical_centre_above_baseline", t.LabelOpticalCentreAboveBaseline);
        Token(nameof(t.LabelBoxLift), "derived.label.box_lift", t.LabelBoxLift);
        Token(nameof(t.ButtonLabelMarginBottom), "derived.label.margin_bottom", t.ButtonLabelMarginBottom);
        Token(nameof(t.ButtonIconSize), "tokens.button_icon_size", t.ButtonIconSize);
        Token(nameof(t.WatchBadgeSize), "tokens.watch_badge_size", t.WatchBadgeSize);
        Token(nameof(t.WatchCheckSize), "pages.card_progress.check_size", t.WatchCheckSize);
        Token(nameof(t.GapSmall), "tokens.gap.S", t.GapSmall);
        Token(nameof(t.GapMedium), "tokens.gap.M", t.GapMedium);
        Token(nameof(t.GapLarge), "tokens.gap.L", t.GapLarge);
        Token(nameof(t.ButtonHeight), "tokens.button_height", t.ButtonHeight);
        Token(nameof(t.MenuRowHeight), "tokens.menu_row_height", t.MenuRowHeight);
        Token(nameof(t.MenuDetailRowHeight), "tokens.menu_detail_row_height", t.MenuDetailRowHeight);
        Token(nameof(t.TabHeight), "tokens.tab_height", t.TabHeight);
        Token(nameof(t.PillHeight), "tokens.pill_height", t.PillHeight);
        Token(nameof(t.TopBarHeight), "tokens.top_bar_height", t.TopBarHeight);
        Token(nameof(t.TopBarIconSize), "tokens.top_bar_icon_size", t.TopBarIconSize);
        Token(nameof(t.TopBarLabelGap), "tokens.top_bar_label_gap", t.TopBarLabelGap);
        Token(nameof(t.TopBarLabelEndPadding), "tokens.top_bar_label_end_padding", t.TopBarLabelEndPadding);
        Token(nameof(t.TopBarMarkHeight), "tokens.top_bar_mark_height", t.TopBarMarkHeight);
        Token(nameof(t.TopBarCursor), "tokens.top_bar_cursor", t.TopBarCursor);
        Token(nameof(t.TopBarWordmarkShadowBlur), "tokens.top_bar_wordmark_shadow_blur", t.TopBarWordmarkShadowBlur);
        Token(nameof(LayoutTokens.TopBarFadeMilliseconds), "tokens.top_bar_fade_ms", LayoutTokens.TopBarFadeMilliseconds);
        Token(nameof(t.TopBarBottom), "derived.top_bar_bottom", t.TopBarBottom);
        Token(nameof(t.LogoSlotMaxHeight), "tokens.logo_slot_max_height", t.LogoSlotMaxHeight);
        Token(nameof(t.FocusLine), "tokens.focus.line", t.FocusLine);
        Token(nameof(t.FocusOffset), "tokens.focus.offset", t.FocusOffset);
        Token(nameof(t.FocusReach), "derived.focus_reach", t.FocusReach);
        Token(nameof(t.CardRadius), "tokens.radius.card", t.CardRadius);
        Token(nameof(t.PosterRadius), "tokens.radius.poster", t.PosterRadius);
        Token(nameof(t.DialogWidth), "pages.dialog.width", t.DialogWidth);
        Token(nameof(t.DialogPadding), "pages.dialog.padding", t.DialogPadding);
        Token(nameof(t.DialogInnerWidth), "pages.dialog.inner_width", t.DialogInnerWidth);
        Token(nameof(t.DialogRadius), "tokens.radius.dialog", t.DialogRadius);
        Token(nameof(t.PanelRadius), "tokens.radius.panel", t.PanelRadius);
        Token(nameof(t.FloatingSurfaceShadowOffsetY), "tokens.shadow.offset_y", t.FloatingSurfaceShadowOffsetY);
        Token(nameof(t.FloatingSurfaceShadowBlur), "tokens.shadow.blur", t.FloatingSurfaceShadowBlur);
        Token(nameof(t.ArtworkTextShadowOffsetY), "tokens.artwork_text_shadow.offset_y", t.ArtworkTextShadowOffsetY);
        Token(nameof(t.ArtworkTextShadowBlur), "tokens.artwork_text_shadow.blur", t.ArtworkTextShadowBlur);
        Token(nameof(t.ArtworkTextShadowContactBlur), "tokens.artwork_text_shadow.contact_blur", t.ArtworkTextShadowContactBlur);
        Token(nameof(t.RatingBoxHeight), "tokens.rating_box.height", t.RatingBoxHeight);
        Token(nameof(t.RatingBoxPaddingX), "tokens.rating_box.padding_x", t.RatingBoxPaddingX);
        Token(nameof(t.RatingBoxRadius), "tokens.rating_box.radius", t.RatingBoxRadius);
        Token(nameof(t.RatingBoxOutline), "tokens.rating_box.outline", t.RatingBoxOutline);
        Token(nameof(t.PillRadius), "derived.pill_radius", t.PillRadius);
        Token(nameof(t.TabRadius), "derived.tab_radius", t.TabRadius);
        Token(nameof(t.ButtonRadius), "derived.button_radius", t.ButtonRadius);
        Token(nameof(t.RingRadius), "derived.ring_radius", t.RingRadius);
        Token(nameof(t.PosterRingRadius), "derived.poster_ring_radius", t.PosterRingRadius);
        Token(nameof(t.MenuPanelWidth), "pages.menu.width", t.MenuPanelWidth);
        Token(nameof(t.MenuPanelPadding), "pages.menu.padding", t.MenuPanelPadding);
        Token(nameof(t.MenuPanelInnerWidth), "pages.menu.inner_width", t.MenuPanelInnerWidth);
        Token(nameof(t.MenuHeaderHeight), "pages.menu.header_height", t.MenuHeaderHeight);
        Token(nameof(t.MenuPanelLeft), "pages.menu.left", t.MenuPanelLeft);
        Token(nameof(t.MenuPanelBottom), "pages.menu.bottom", t.MenuPanelBottom);
        Token(nameof(t.SafeLeft), "derived.safe_left", t.SafeLeft);
        Token(nameof(t.SafeRight), "derived.safe_right", t.SafeRight);
        Token(nameof(t.SafeTop), "derived.safe_top", t.SafeTop);
        Token(nameof(t.SafeBottom), "derived.safe_bottom", t.SafeBottom);
        Token(nameof(t.ContentLeft), "derived.content_left", t.ContentLeft);
        Token(nameof(t.ContentRight), "derived.content_right", t.ContentRight);
        Token(nameof(t.ContentWidth), "derived.content_width", t.ContentWidth);
        Token(nameof(t.CalendarRowHeight), "derived.rows.calendar", t.CalendarRowHeight);
        Token(nameof(t.FirstRowLine), "derived.first_row_line", t.FirstRowLine);
        Token(nameof(t.GridFirstArtTop), "pages.grid.first_art_top", t.GridFirstArtTop);
        Token(nameof(t.GridSecondArtTop), "pages.grid.second_art_top", t.GridSecondArtTop);
        Token(nameof(t.GridRowPitch), "pages.grid.pitch", t.GridRowPitch);
        Token(nameof(t.GridRowGap), "pages.grid.row_gap", t.GridRowGap);
        Token(nameof(t.EmptyMessageHeight), "pages.empty.height", t.EmptyMessageHeight);
        Token(nameof(t.EmptyCentreX), "pages.empty.centre_x", t.EmptyCentreX);
        Token(nameof(t.EmptyCentreY), "pages.empty.centre_y", t.EmptyCentreY);
        Token(nameof(t.SearchHeaderTop), "pages.search.header_top", t.SearchHeaderTop);
        Token(nameof(t.SearchFieldWidth), "pages.search.field_width", t.SearchFieldWidth);
        Token(nameof(t.AzColumnWidth), "tokens.az_width", t.AzColumnWidth);
        Token(nameof(t.AzColumnLeft), "pages.az_column.left", t.AzColumnLeft);
        Token(nameof(t.AzScrimStart), "pages.az_column.scrim_start", t.AzScrimStart);
        Token(nameof(t.AzChipRadius), "tokens.az_chip_radius", t.AzChipRadius);
        Token(nameof(LayoutTokens.AzGlyphBox), "tokens.az_glyph_box", LayoutTokens.AzGlyphBox);
        Token(nameof(LayoutTokens.AzFadeDuration), "pages.az_column.fade_ms", LayoutTokens.AzFadeDuration.TotalMilliseconds);
        Token(nameof(LayoutTokens.AzMagnificationDuration), "pages.az_column.magnification_ms", LayoutTokens.AzMagnificationDuration.TotalMilliseconds);
        Token(nameof(t.ButtonGap), "tokens.gap.S", t.ButtonGap);
        Token(nameof(t.DetailLeadGap), "tokens.gap.L", t.DetailLeadGap);

        Text(nameof(t.Caption), "tokens.text.caption", t.Caption);
        Text(nameof(t.Body), "tokens.text.body", t.Body);
        Text(nameof(t.Heading), "tokens.text.heading", t.Heading);
        Text(nameof(t.PageTitle), "tokens.text.page_title", t.PageTitle);
        Text(nameof(t.DialogTitle), "tokens.text.dialog_title", t.DialogTitle);
        Text(nameof(t.AzHighlightText), "tokens.az_highlight_text", t.AzHighlightText);
        Text(nameof(t.AzAdjacentText), "tokens.az_adjacent_text", t.AzAdjacentText);
        Text(nameof(t.AzNearText), "tokens.az_near_text", t.AzNearText);
        Text(nameof(t.AzRestText), "tokens.az_rest_text", t.AzRestText);

        Slots(nameof(t.Poster), "poster", t.Poster);
        Slots(nameof(t.Wide), "wide", t.Wide);
        Slots(nameof(t.Cast), "cast", t.Cast);
        Token(nameof(t.CalendarDayWidth), "tokens.calendar_day_width", t.CalendarDayWidth);
        Token(nameof(t.CalendarDayHeight), "tokens.calendar_day_height", t.CalendarDayHeight);
        Token(nameof(t.CalendarTodayWidth), "tokens.calendar_today_width", t.CalendarTodayWidth);
        Token(nameof(t.CalendarTodayHeight), "tokens.calendar_today_height", t.CalendarTodayHeight);
        Token(nameof(t.CalendarTodayBottom), "tokens.calendar_today_bottom", t.CalendarTodayBottom);
        Token(nameof(t.CalendarEmptyIconSize), "tokens.calendar_empty_icon_size", t.CalendarEmptyIconSize);
        Token(nameof(t.CalendarPickerCellWidth), "tokens.calendar_picker_cell_width", t.CalendarPickerCellWidth);
        Token(nameof(t.CalendarPickerCellGap), "tokens.calendar_picker_cell_gap", t.CalendarPickerCellGap);
        Token(nameof(t.CalendarWeekdayOpacity), "colors.calendar.weekday_alpha", LayoutTokens.CalendarWeekdayOpacity);
        Token(nameof(t.CalendarEmptyIconOpacity), "colors.calendar.empty_icon_alpha", LayoutTokens.CalendarEmptyIconOpacity);
        Token(nameof(t.CalendarPickerOriginOpacity), "colors.calendar.picker_origin_alpha", LayoutTokens.CalendarPickerOriginOpacity);

        // The Calendar's poster treatment is specified in prose in B.2.6 (docs/ui/ui-pages.md).
        var specText = File.ReadAllText(FindUiSpecFile("ui-pages.md"));
        var poster = Regex.Match(specText,
            @"whole poster,[\s\S]*?blurred ([0-9]+) px and dimmed to ([0-9]+) %");
        Assert.True(poster.Success, "Could not read the Calendar poster treatment from the UI spec.");
        Assert.Equal(LayoutTokens.CalendarPosterEdgeBlur, double.Parse(poster.Groups[1].Value, CultureInfo.InvariantCulture));
        Assert.Equal(LayoutTokens.CalendarPosterEdgeBrightness,
            double.Parse(poster.Groups[2].Value, CultureInfo.InvariantCulture) / 100);
        tokens.Add(nameof(LayoutTokens.CalendarPosterEdgeBlur));
        tokens.Add(nameof(LayoutTokens.CalendarPosterEdgeBrightness));
        var logo = Regex.Match(specText,
            @"portrait poster, the poster filling the card blurred (\d+) px and dimmed to (\d+) %[\s\S]*?The logo box \(3, 4\) is\s+(\d+) % of the card's width and (\d+) % of its height[\s\S]*?shadow \(black (\d+) %, ([\d.]+)u blur\)");
        Assert.True(logo.Success, "Could not read the Calendar logo treatment from the UI spec.");
        double LogoValue(int group) => double.Parse(logo.Groups[group].Value, CultureInfo.InvariantCulture);
        Assert.Equal(LayoutTokens.CalendarLogoPosterBlur, LogoValue(1));
        Assert.Equal(LayoutTokens.CalendarLogoPosterBrightness, LogoValue(2) / 100);
        Assert.Equal(LayoutTokens.CalendarLogoWidth, LogoValue(3) / 100);
        Assert.Equal(LayoutTokens.CalendarLogoHeight, LogoValue(4) / 100);
        Assert.Equal(LayoutTokens.CalendarLogoShadowOpacity, LogoValue(5) / 100);
        Assert.Equal(LogoValue(6) * t.Unit, t.CalendarLogoShadowBlur);
        tokens.UnionWith([nameof(LayoutTokens.CalendarLogoPosterBlur), nameof(LayoutTokens.CalendarLogoPosterBrightness),
            nameof(LayoutTokens.CalendarLogoWidth), nameof(LayoutTokens.CalendarLogoHeight),
            nameof(LayoutTokens.CalendarLogoShadowOpacity), nameof(t.CalendarLogoShadowBlur)]);
        Token(nameof(t.CalendarHeaderTop), "pages.calendar.header_top", t.CalendarHeaderTop);
        Token(nameof(t.CalendarStripTop), "pages.calendar.strip_top", t.CalendarStripTop);
        Token(nameof(t.CalendarGridTop), "pages.calendar.grid_top", t.CalendarGridTop);
        Token(nameof(t.CalendarGridPitch), "pages.calendar.grid_pitch", t.CalendarGridPitch);
        Token(nameof(t.CalendarPickerWidth), "pages.calendar.picker_width", t.CalendarPickerWidth);
        Slots(nameof(t.CalendarWide), "calendar_wide", t.CalendarWide);
        Token(nameof(t.Rows), "derived.rows.poster", t.Rows.Poster);
        Token(nameof(t.Rows), "derived.rows.wide", t.Rows.Wide);
        Token(nameof(t.Rows), "derived.rows.episodes", t.Rows.Episodes);
        Token(nameof(t.Rows), "derived.rows.cast", t.Rows.Cast);
        Token(nameof(t.Rows), "derived.rows.tallest", t.Rows.Tallest);
        // ui-layout-pages.py works_row(): these positions combine the resolved landing and pill tokens.
        double Number(string path) => Read(spec, path).GetDouble();
        var personHeadingTop = Number("derived.first_row_line");
        var personHeadingToArt = Number("derived.heading_to_art");
        Assert.Equal(personHeadingTop - (Number("tokens.pill_height") - Number("tokens.text.heading.line")) / 2,
            t.PersonFilterTop);
        Assert.Equal(personHeadingTop + personHeadingToArt, t.PersonFirstArtTop);
        tokens.UnionWith([nameof(t.PersonFilterTop), nameof(t.PersonFirstArtTop)]);
        Band(nameof(t.InfoBox), "pages.info.logo", t.InfoBox.Logo);
        Token(nameof(t.InfoBoxTopFade), "derived.top_bar_bottom", t.InfoBoxTopFade.Top);
        Token(nameof(t.InfoBoxTopFade), "pages.info.logo.top", t.InfoBoxTopFade.Bottom);
        Band(nameof(t.InfoBox), "pages.info.metadata", t.InfoBox.Metadata);
        Band(nameof(t.InfoBox), "pages.info.synopsis", t.InfoBox.Synopsis);
        Band(nameof(t.InfoBox), "pages.info.details", t.InfoBox.Details);
        Band(nameof(t.InfoBox), "pages.info.buttons", t.InfoBox.Buttons);
        Token(nameof(t.InfoBox), "pages.info.synopsis_width", t.InfoBox.SynopsisWidth);
        Token(nameof(t.Backdrop), "pages.backdrop.left", t.Backdrop.OpaqueThroughX);
        Token(nameof(t.Backdrop), "pages.backdrop.height", t.Backdrop.Height);
        Token(nameof(t.Backdrop), "pages.backdrop.middle_scrim_x", t.Backdrop.MiddleScrimX);
        Token(nameof(t.Backdrop), "pages.backdrop.clear_from_x", t.Backdrop.ClearFromX);
        Token(nameof(t.Backdrop), "pages.backdrop.clear_through_y", t.Backdrop.ClearThroughY);
        Token(nameof(t.Backdrop), "pages.backdrop.row_scrim_y", t.Backdrop.RowScrimY);
        Band(nameof(t.GridTitleLine), "pages.grid.title", t.GridTitleLine);
        Band(nameof(t.GridTopFade), "pages.grid.top_fade", t.GridTopFade);
        Band(nameof(t.AzColumnBand), "pages.az_column.band", t.AzColumnBand);

        Token(nameof(t.MenuRowHeightFor), "tokens.menu_row_height", t.MenuRowHeightFor(false));
        Token(nameof(t.MenuRowHeightFor), "tokens.menu_detail_row_height", t.MenuRowHeightFor(true));
        Token(nameof(t.MenuRowRadius), "pages.menu.one_line_radius", t.MenuRowRadius(t.MenuRowHeight));
        Token(nameof(t.MenuRowRadius), "pages.menu.two_line_radius", t.MenuRowRadius(t.MenuDetailRowHeight));
        Token(nameof(t.MenuHint), "pages.menu.one_line_hint", t.MenuHint(t.MenuRowHeight));
        Token(nameof(t.MenuHint), "pages.menu.two_line_hint", t.MenuHint(t.MenuDetailRowHeight));
        Token(nameof(t.DialogButtonWidth), "pages.dialog.one_button_width", t.DialogButtonWidth(1));
        Token(nameof(t.DialogButtonWidth), "pages.dialog.two_button_width", t.DialogButtonWidth(2));

        Color(nameof(LayoutColors.PageBackground), "colors.page_background", LayoutColors.PageBackground);
        Color(nameof(LayoutColors.TextPrimary), "colors.text.primary", LayoutColors.TextPrimary);
        Color(nameof(LayoutColors.TextSecondary), "colors.text.secondary", LayoutColors.TextSecondary);
        Color(nameof(LayoutColors.TextTertiary), "colors.text.tertiary", LayoutColors.TextTertiary);
        Color(nameof(LayoutColors.TextQuaternary), "colors.text.quaternary", LayoutColors.TextQuaternary);
        Color(nameof(LayoutColors.Accent), "accent.default", LayoutColors.Accent);
        Color(nameof(LayoutColors.AccentText), "accent.default", LayoutColors.AccentText);
        Color(nameof(LayoutColors.AccentTintOpacity), "accent.tint_alpha", LayoutColors.AccentTintOpacity);
        Color(nameof(LayoutColors.AzScrimOpacity), "colors.scrim.az.alpha", LayoutColors.AzScrimOpacity);
        Color(nameof(LayoutColors.DestructiveOnLight), "colors.destructive.light", LayoutColors.DestructiveOnLight);
        Color(nameof(LayoutColors.DestructiveOnDark), "colors.destructive.dark", LayoutColors.DestructiveOnDark);
        Color(nameof(LayoutColors.DialogSurface), "colors.surface.dialog", LayoutColors.DialogSurface);
        Color(nameof(LayoutColors.PanelSurface), "colors.surface.panel", LayoutColors.PanelSurface);
        Color(nameof(LayoutColors.FloatingSurfaceShadow), "colors.shadow.color", LayoutColors.FloatingSurfaceShadow);
        Color(nameof(LayoutColors.FillOnDark), "colors.fill.rest.color", LayoutColors.FillOnDark);
        Color(nameof(LayoutColors.FocusedFill), "colors.fill.focused", LayoutColors.FocusedFill);
        Color(nameof(LayoutColors.FocusedText), "colors.fill.focused_text", LayoutColors.FocusedText);
        Color(nameof(LayoutColors.FocusRing), "colors.focus_ring", LayoutColors.FocusRing);
        Color(nameof(LayoutColors.ProgressTint), "colors.progress_tint", LayoutColors.ProgressTint);
        Color(nameof(LayoutColors.Scrim), "colors.scrim.dialog.color", LayoutColors.Scrim);
        Color(nameof(LayoutColors.RestFillOpacity), "colors.fill.rest.alpha", LayoutColors.RestFillOpacity);
        Color(nameof(LayoutColors.PillFillOpacity), "colors.fill.pill.alpha", LayoutColors.PillFillOpacity);
        Color(nameof(LayoutColors.PillSelectedOpacity), "colors.pill.selected_alpha", LayoutColors.PillSelectedOpacity);
        Color(nameof(LayoutColors.PillLabelOpacity), "colors.pill.label_alpha", LayoutColors.PillLabelOpacity);
        Color(nameof(LayoutColors.TopBarPill), "colors.top_bar.pill.color", LayoutColors.TopBarPill);
        Color(nameof(LayoutColors.TopBarPillRestOpacity), "colors.top_bar.pill.alpha_rest", LayoutColors.TopBarPillRestOpacity);
        Color(nameof(LayoutColors.TopBarPillFocusedOpacity), "colors.top_bar.pill.alpha_focused", LayoutColors.TopBarPillFocusedOpacity);
        Color(nameof(LayoutColors.TopBarCurrentPillRestOpacity), "colors.top_bar.current_pill.alpha_rest", LayoutColors.TopBarCurrentPillRestOpacity);
        Color(nameof(LayoutColors.TopBarCurrentPillFocusedOpacity), "colors.top_bar.current_pill.alpha_focused", LayoutColors.TopBarCurrentPillFocusedOpacity);
        Color(nameof(LayoutColors.TopBarLabel), "colors.top_bar.label.color", LayoutColors.TopBarLabel);
        Color(nameof(LayoutColors.TopBarOtherLabelRestOpacity), "colors.top_bar.label.other_alpha_rest", LayoutColors.TopBarOtherLabelRestOpacity);
        Color(nameof(LayoutColors.TopBarOtherLabelFocusedOpacity), "colors.top_bar.label.other_alpha_focused", LayoutColors.TopBarOtherLabelFocusedOpacity);
        Color(nameof(LayoutColors.TopBarCursor), "colors.top_bar.cursor", LayoutColors.TopBarCursor);
        Color(nameof(LayoutColors.TopBarWordmark), "colors.top_bar.wordmark", LayoutColors.TopBarWordmark);
        Color(nameof(LayoutColors.TopBarWordmarkShadow), "colors.top_bar.wordmark_shadow.color", LayoutColors.TopBarWordmarkShadow);
        Color(nameof(LayoutColors.TopBarWordmarkShadowOpacity), "colors.top_bar.wordmark_shadow.alpha", LayoutColors.TopBarWordmarkShadowOpacity);
        Color(nameof(LayoutColors.SelectedTabFillOpacity), "colors.fill.selected_tab.alpha", LayoutColors.SelectedTabFillOpacity);
        Color(nameof(LayoutColors.DialogScrimOpacity), "colors.scrim.dialog.alpha", LayoutColors.DialogScrimOpacity);
        Color(nameof(LayoutColors.MenuScrimOpacity), "colors.scrim.menu.alpha", LayoutColors.MenuScrimOpacity);
        Color(nameof(LayoutColors.FloatingSurfaceShadowOpacity), "colors.shadow.alpha", LayoutColors.FloatingSurfaceShadowOpacity);
        Color(nameof(LayoutColors.EdgeFadeOpaqueOpacity), "colors.edge_fade.opaque_alpha", LayoutColors.EdgeFadeOpaqueOpacity);
        Color(nameof(LayoutColors.EdgeFadeClearOpacity), "colors.edge_fade.clear_alpha", LayoutColors.EdgeFadeClearOpacity);
        Color(nameof(LayoutColors.BackdropMiddleScrimOpacity), "colors.backdrop.middle_alpha", LayoutColors.BackdropMiddleScrimOpacity);
        Color(nameof(LayoutColors.BackdropFirstRowScrimOpacity), "colors.backdrop.row_alpha", LayoutColors.BackdropFirstRowScrimOpacity);
        Color(nameof(LayoutColors.ArtworkTextShadow), "colors.artwork_text_shadow.color", LayoutColors.ArtworkTextShadow);
        Color(nameof(LayoutColors.ArtworkTextShadowOpacity), "colors.artwork_text_shadow.alpha", LayoutColors.ArtworkTextShadowOpacity);
        Color(nameof(LayoutColors.ArtworkTextShadowContactOpacity), "colors.artwork_text_shadow.contact_alpha", LayoutColors.ArtworkTextShadowContactOpacity);
        // colors.rating: every source the spec names, and only those, has its own colours; ink_to and outline_alpha
        // are optional (a plain ink, a fully opaque outline).
        var ratingSources = Read(spec, "colors.rating").EnumerateObject().Select(source => source.Name).ToList();
        Assert.Equal(ratingSources.Where(source => source != LayoutColors.OtherRatingSource).Order(StringComparer.Ordinal),
            LayoutColors.RatingSources.Order(StringComparer.Ordinal));
        Assert.Contains(LayoutColors.OtherRatingSource, ratingSources);
        foreach (var source in ratingSources)
        {
            var rating = LayoutColors.Rating(source);
            string path = "colors.rating." + source;
            var entry = Read(spec, path);
            Color(nameof(LayoutColors.Rating), path + ".fill", rating.Fill);
            Color(nameof(LayoutColors.Rating), path + ".ink", rating.Ink);
            Color(nameof(LayoutColors.Rating), entry.TryGetProperty("ink_to", out _) ? path + ".ink_to" : path + ".ink", rating.InkTo);
            Color(nameof(LayoutColors.Rating), path + ".outline", rating.Outline);
            if (entry.TryGetProperty("outline_alpha", out _)) Color(nameof(LayoutColors.Rating), path + ".outline_alpha", rating.OutlineOpacity);
            else Assert.Equal(1, rating.OutlineOpacity);
        }
        Assert.Equal(LayoutColors.Rating(LayoutColors.OtherRatingSource), LayoutColors.Rating("not_a_source"));
        colors.UnionWith([nameof(LayoutColors.RatingSources), nameof(LayoutColors.OtherRatingSource), nameof(LayoutColors.RatingKey)]);
        Color(nameof(LayoutColors.CardCaption), "colors.text.primary", LayoutColors.CardCaption(true));
        Color(nameof(LayoutColors.CardCaption), "colors.text.tertiary", LayoutColors.CardCaption(false));

        // Loading is rendered directly from these formulas in ui-layout-loading.py.
        var loading = File.ReadAllText(FindUiSpecFile("ui-layout-loading.py"));
        void Loading(string member, string pattern, double actual, double multiplier = 1)
        {
            var match = Regex.Match(loading, pattern);
            Assert.True(match.Success, $"Could not read {member} from the loading render generator.");
            Assert.Equal(double.Parse(match.Groups[1].Value, CultureInfo.InvariantCulture) * multiplier, actual, 10);
            tokens.Add(member);
        }
        Loading(nameof(t.LoadingMarkZone), @"MARK_ZONE = (\d+)\*u", t.LoadingMarkZone, t.Unit);
        Loading(nameof(t.LoadingMarkInline), @"MARK_INLINE = (\d+)\*u", t.LoadingMarkInline, t.Unit);
        Loading(nameof(LayoutTokens.SkeletonSweepMilliseconds), @"SWEEP_MS, MARK_MS, MARK_STEP_MS = (\d+)", LayoutTokens.SkeletonSweepMilliseconds);
        Loading(nameof(LayoutTokens.LoadingMarkMilliseconds), @"SWEEP_MS, MARK_MS, MARK_STEP_MS = \d+, (\d+)", LayoutTokens.LoadingMarkMilliseconds);
        Loading(nameof(LayoutTokens.LoadingMarkStaggerMilliseconds), @"SWEEP_MS, MARK_MS, MARK_STEP_MS = \d+, \d+, (\d+)", LayoutTokens.LoadingMarkStaggerMilliseconds);
        Loading(nameof(LayoutTokens.SkeletonSweepOpacity), @"SWEEP = ""rgba\(255,255,255,([\d.]+)\)", LayoutTokens.SkeletonSweepOpacity);
        Loading(nameof(LayoutTokens.LoadingMarkOutlineOpacity), @"outline=""rgba\(255,255,255,([\d.]+)\)", LayoutTokens.LoadingMarkOutlineOpacity);
        Loading(nameof(LayoutTokens.LoadingMarkInkOutlineOpacity), @"outline='rgba\(0,0,0,([\d.]+)\)", LayoutTokens.LoadingMarkInkOutlineOpacity);
        Loading(nameof(LayoutTokens.LoadingMarkCornerRatio), @"border-radius:\{size\*([\d.]+)", LayoutTokens.LoadingMarkCornerRatio);
        Loading(nameof(LayoutTokens.LoadingMarkPaddingRatio), @"pad = size\*([\d.]+)", LayoutTokens.LoadingMarkPaddingRatio);
        Loading(nameof(LayoutTokens.LoadingMarkBandRatio), @"band = max\(u/2, size/(\d+)\)", 1 / LayoutTokens.LoadingMarkBandRatio);
        Assert.Contains("line = max(u/2, fl(size/20)) if size < 12*u else u", loading);
        Assert.Equal(t.Unit, t.LoadingMarkZoneOutline);
        Assert.Equal(t.Unit / 2, t.LoadingMarkInlineOutline);
        tokens.UnionWith([nameof(t.LoadingMarkZoneOutline), nameof(t.LoadingMarkInlineOutline)]);

        Loading(nameof(LayoutTokens.LoadingBarMilliseconds), @"animation:bar (\d+)ms", LayoutTokens.LoadingBarMilliseconds);
        Loading(nameof(LayoutTokens.PlayerStartSegmentFraction), @"width:(\d+)%;border-radius:\{u\}px;background:#EDEDED", LayoutTokens.PlayerStartSegmentFraction, 0.01);
        Loading(nameof(LayoutTokens.PlayerStartTrackOpacity), @"border-radius:\{u\}px;background:rgba\(255,255,255,([\d.]+)\)", LayoutTokens.PlayerStartTrackOpacity);
        Loading(nameof(t.PlayerStartBarHeight), @"height:\{(\d+)\*u\}px;border-radius:\{u\}", t.PlayerStartBarHeight, t.Unit);
        Loading(nameof(t.PlayerStartBlur), @"filter:blur\(\{(\d+)\*u\}", t.PlayerStartBlur, t.Unit);
        Loading(nameof(t.PlayerStartLogoHeight), @"logo_h = (\d+)\*u", t.PlayerStartLogoHeight, t.Unit);
        Loading(nameof(t.PlayerBufferingShadeRise), @"top:\{bar_y - (\d+)\*u\}px", t.PlayerBufferingShadeRise, t.Unit);
        Loading(nameof(LayoutTokens.PlayerBufferingShadeOpacity), @"linear-gradient\(0deg,rgba\(0,0,0,([\d.]+)\),rgba\(0,0,0,0\)\)", LayoutTokens.PlayerBufferingShadeOpacity);

        Loading(nameof(LayoutTokens.AppStartTrackOpacity), @"background:rgba\(255,255,255,(\.12)\)", LayoutTokens.AppStartTrackOpacity);
        Loading(nameof(LayoutTokens.AppStartSegmentFraction), @"width:(\d+)%;background:\{A\['mark'\]\}", LayoutTokens.AppStartSegmentFraction, 0.01);
        Loading(nameof(t.AppStartBarWidth), @"width:\{(\d+)\*u\}px;height:\{u\}px", t.AppStartBarWidth, t.Unit);
        Assert.Contains("width:{48*u}px;height:{u}px", loading);
        Assert.Equal(t.Unit, t.AppStartBarHeight);
        tokens.Add(nameof(t.AppStartBarHeight));
        Loading(nameof(t.AppStartWordmarkOffset), @"cy - (\d+)\*u", t.AppStartWordmarkOffset, t.Unit);
        Loading(nameof(t.AppStartBarOffset), @"cy \+ (\d+)\*u", t.AppStartBarOffset, t.Unit);

        // B.2.8 formulas are applied in ui-layout-pages.py using these resolved foundation tokens.
        var pages = File.ReadAllText(FindUiSpecFile("ui-layout-pages.py"));
        Assert.Contains("cw = (C.R - C.L)/4", pages);
        Assert.Contains("w = C.fl((C.R - C.L)/3)", pages);
        Assert.Contains("help_top = C.B - 2*cap", pages);
        Assert.Contains("sh = 2*C.BTN_H", pages);
        Assert.Contains("'opacity:.55;' if f else 'opacity:.4;'", pages);
        var bounds = spec.GetProperty("derived");
        double width = bounds.GetProperty("content_right").GetDouble() - bounds.GetProperty("content_left").GetDouble();
        Assert.Equal(width / 4, t.SettingsCategoryWidth, 10);
        Assert.Equal(t.Snap(width / 3), t.SettingsChoicePanelWidth, 10);
        Assert.Equal(2, LayoutTokens.SettingsDescriptionLines);
        Assert.Equal(2 * t.Caption.LineHeight, t.SettingsDescriptionHeight, 10);
        Assert.Equal(2 * t.ButtonHeight, t.SettingsSubtitlePreviewHeight, 10);
        Assert.Equal(0.40, LayoutTokens.SettingsLockedOpacity, 10);
        Assert.Equal(0.55, LayoutTokens.SettingsLockedFocusedOpacity, 10);
        tokens.UnionWith([nameof(t.SettingsCategoryWidth), nameof(t.SettingsChoicePanelWidth), nameof(t.SettingsDescriptionHeight),
            nameof(t.SettingsSubtitlePreviewHeight), nameof(LayoutTokens.SettingsDescriptionLines),
            nameof(LayoutTokens.SettingsLockedOpacity), nameof(LayoutTokens.SettingsLockedFocusedOpacity)]);

        // B.2 item 2 shelves: the renderer floors the width to the platform step and uses the approved dim.
        Assert.Contains("max_w=C.fl((C.R - C.L) * 0.4)", pages);
        var dim = Regex.Match(pages, @"^SECTION_DIM = ([\d.]+)", RegexOptions.Multiline);
        Assert.True(dim.Success);
        Assert.Equal(LayoutTokens.GridSectionDimOpacity, double.Parse(dim.Groups[1].Value, CultureInfo.InvariantCulture));
        Assert.Equal(Math.Floor(width * 0.4 / t.Platform.Step) * t.Platform.Step, t.GridShelfLabelMaxWidth, 10);
        tokens.UnionWith([nameof(t.GridShelfLabelMaxWidth), nameof(LayoutTokens.GridSectionDimOpacity)]);

        // B.2 item 6: the renderer's row gap on the picker's months and years levels.
        Assert.Contains("(6 * day_gap + C.TXT[\"cap\"][1] + 2 * C.TAB_H - C.G_S) / 4",
            File.ReadAllText(FindUiSpecFile("ui-layout-overlays.py")));
        Assert.Equal((6 * t.CalendarPickerCellGap + t.Caption.LineHeight + 2 * t.TabHeight - t.GapSmall) / 4,
            t.CalendarPickerLevelGap, 10);
        tokens.Add(nameof(t.CalendarPickerLevelGap));

        AssertMembers(typeof(LayoutTokens), tokens.Concat(NotInSpec.Keys));
        AssertMembers(typeof(LayoutColors), colors);
        Assert.Empty(tokens.Intersect(NotInSpec.Keys));

        Match(spec, "tokens.badge_reference_width", CardOverlayMetrics.ReferenceWidth);
        Match(spec, "pages.az_column.entry_count", AzColumnLayout.EntryCount);
        Match(spec, "pages.az_column.tops",
            Enumerable.Range(0, AzColumnLayout.EntryCount).Select(i => AzColumnLayout.Rows(t, i)[0].Top));

        var row = EdgeFadeMask.ForRow(t, 0, t.Platform.Width);
        var grid = EdgeFadeMask.ForGrid(t, 0, t.Platform.Height);
        var aligned = EdgeFadeMask.ForGrid(t, 0, t.Platform.Height, alignedGrid: true);
        MatchRamp(spec, "derived.fade.row.start", row.Start);
        MatchRamp(spec, "derived.fade.row.end", row.End);
        MatchRamp(spec, "derived.fade.grid.start", grid.Start);
        MatchRamp(spec, "derived.fade.grid.end", grid.End);
        Match(spec, "pages.grid.top_fade.top", aligned.Start!.Value.Clear);
        Match(spec, "pages.grid.top_fade.bottom", aligned.Start!.Value.Opaque);
        MatchRamp(spec, "derived.fade.grid.end", aligned.End);

        foreach (var fixture in Read(spec, "pages.menu.card_examples").EnumerateObject())
        {
            double[] anchor = Numbers(fixture.Value.GetProperty("anchor"));
            var layout = OverlayMenuLayout.ForCard(t, anchor[0], anchor[1], anchor[2],
                Numbers(fixture.Value.GetProperty("heights")));
            string path = $"pages.menu.card_examples.{fixture.Name}.layout";
            Match(spec, path + ".left", layout.Left);
            Match(spec, path + ".top", layout.Top);
            Match(spec, path + ".bottom", layout.Bottom);
            Match(spec, path + ".width", layout.Width);
            Match(spec, path + ".height", layout.Height);
            Match(spec, path + ".rows_height", layout.RowsHeight);
            Match(spec, path + ".whole_rows", layout.WholeRows);
            Match(spec, path + ".is_capped", layout.IsCapped);
        }
    }

    private static JsonDocument ReadSpec(string platform) =>
        JsonDocument.Parse(File.ReadAllBytes(FindUiSpecFile(Path.Combine("tokens", $"ui-tokens.{platform}.json"))));

    private static string FindUiSpecFile(string relativePath, [CallerFilePath] string source = "")
    {
        // An external dotnet artifacts directory may be outside the worktree.
        foreach (var start in new[] { AppContext.BaseDirectory, Path.GetDirectoryName(source) ?? AppContext.BaseDirectory })
        {
            for (var directory = new DirectoryInfo(start); directory != null; directory = directory.Parent)
            {
                var path = Path.Combine(directory.FullName, "docs", "ui", relativePath);
                if (File.Exists(path)) return path;
            }
        }

        throw new FileNotFoundException($"Could not locate {relativePath} in the repository's UI spec directory.");
    }

    private static void AssertMembers(Type type, IEnumerable<string> accountedFor)
    {
        var declared = type.GetMembers(BindingFlags.Public | BindingFlags.Static | BindingFlags.Instance | BindingFlags.DeclaredOnly)
            .Where(member => member is FieldInfo or PropertyInfo or MethodInfo { IsSpecialName: false })
            .Select(member => member.Name)
            .Distinct()
            .OrderBy(name => name, StringComparer.Ordinal);
        Assert.Equal(declared, accountedFor.OrderBy(name => name, StringComparer.Ordinal));
    }

    private static void MatchRamp(JsonElement spec, string path, EdgeRamp? ramp)
    {
        Assert.True(ramp.HasValue, path);
        Match(spec, path, new[] { ramp.Value.Opaque, ramp.Value.Clear });
    }

    private static double[] Numbers(JsonElement value) =>
        value.EnumerateArray().Select(item => item.GetDouble()).ToArray();

    private static JsonElement Read(JsonElement spec, string path) =>
        path.Split('.').Aggregate(spec, (node, key) => node.GetProperty(key));

    private static void Match(JsonElement spec, string path, object actual)
    {
        var expected = Read(spec, path);
        bool matches = actual switch
        {
            uint argb => argb == (0xFF000000u | uint.Parse(expected.GetString()!.AsSpan(1), NumberStyles.HexNumber)),
            IEnumerable<double> numbers => Numbers(expected).SequenceEqual(numbers),
            bool flag => expected.GetBoolean() == flag,
            _ => Math.Abs(expected.GetDouble() - Convert.ToDouble(actual, CultureInfo.InvariantCulture)) < 1e-10,
        };
        Assert.True(matches, $"{path}: expected {expected}, got {actual}");
    }
}
