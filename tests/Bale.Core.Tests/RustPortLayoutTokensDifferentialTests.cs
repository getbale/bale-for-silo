using Bale.Core.Layout;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

public sealed class RustPortLayoutTokensDifferentialTests
{
    private static void AssertBitExact(double expected, double actual, string label) =>
        Assert.True(
            BitConverter.DoubleToInt64Bits(expected) == BitConverter.DoubleToInt64Bits(actual),
            $"{label}: expected {expected:R} (0x{BitConverter.DoubleToInt64Bits(expected):X16}), got {actual:R} (0x{BitConverter.DoubleToInt64Bits(actual):X16})");

    private static void AssertTextBitExact(LayoutText expected, LayoutText actual, string label)
    {
        AssertBitExact(expected.Size, actual.Size, label + ".Size");
        AssertBitExact(expected.LineHeight, actual.LineHeight, label + ".LineHeight");
    }

    private static void AssertBandBitExact(LayoutBand expected, LayoutBand actual, string label)
    {
        AssertBitExact(expected.Top, actual.Top, label + ".Top");
        AssertBitExact(expected.Bottom, actual.Bottom, label + ".Bottom");
    }

    private static void AssertSlotsBitExact(CardSlots expected, CardSlots actual, string label)
    {
        AssertBitExact(expected.MinimumWidth, actual.MinimumWidth, label + ".MinimumWidth");
        AssertBitExact(expected.Width, actual.Width, label + ".Width");
        AssertBitExact(expected.Height, actual.Height, label + ".Height");
        AssertBitExact(expected.Pitch, actual.Pitch, label + ".Pitch");
        AssertBitExact(expected.ArtworkWidth, actual.ArtworkWidth, label + ".ArtworkWidth");
        AssertBitExact(expected.ArtworkLeftOffset, actual.ArtworkLeftOffset, label + ".ArtworkLeftOffset");
        Assert.Equal(expected.Count, actual.Count);
        for (int i = 0; i < expected.Count; i++)
            AssertBitExact(expected.LeftPositions[i], actual.LeftPositions[i], $"{label}.LeftPositions[{i}]");
    }

    private static void AssertTokensBitExact(LayoutPlatform platform)
    {
        var r = new LayoutTokensReference(platform);
        var t = new LayoutTokens(platform);

        Assert.Equal(r.Platform, t.Platform);
        AssertBitExact(r.Unit, t.Unit, nameof(t.Unit));

        AssertBitExact(r.LoadingMarkZone, t.LoadingMarkZone, nameof(t.LoadingMarkZone));
        AssertBitExact(r.LoadingMarkInline, t.LoadingMarkInline, nameof(t.LoadingMarkInline));
        AssertBitExact(r.LoadingMarkZoneOutline, t.LoadingMarkZoneOutline, nameof(t.LoadingMarkZoneOutline));
        AssertBitExact(r.LoadingMarkInlineOutline, t.LoadingMarkInlineOutline, nameof(t.LoadingMarkInlineOutline));
        AssertBitExact(r.PlayerStartBarHeight, t.PlayerStartBarHeight, nameof(t.PlayerStartBarHeight));
        AssertBitExact(r.PlayerStartBlur, t.PlayerStartBlur, nameof(t.PlayerStartBlur));
        AssertBitExact(r.PlayerStartLogoHeight, t.PlayerStartLogoHeight, nameof(t.PlayerStartLogoHeight));
        AssertBitExact(r.AppStartBarWidth, t.AppStartBarWidth, nameof(t.AppStartBarWidth));
        AssertBitExact(r.AppStartBarHeight, t.AppStartBarHeight, nameof(t.AppStartBarHeight));
        AssertBitExact(r.AppStartWordmarkOffset, t.AppStartWordmarkOffset, nameof(t.AppStartWordmarkOffset));
        AssertBitExact(r.AppStartBarOffset, t.AppStartBarOffset, nameof(t.AppStartBarOffset));

        AssertBitExact(r.LogoMaxWidth, t.LogoMaxWidth, nameof(t.LogoMaxWidth));
        AssertBitExact(r.BackdropLeft, t.BackdropLeft, nameof(t.BackdropLeft));
        AssertBitExact(r.BackdropWidth, t.BackdropWidth, nameof(t.BackdropWidth));
        AssertBitExact(r.ProgressHeight, t.ProgressHeight, nameof(t.ProgressHeight));
        AssertBitExact(r.ProgressInset, t.ProgressInset, nameof(t.ProgressInset));
        AssertBitExact(r.LabelOpticalCentreAboveBaseline, t.LabelOpticalCentreAboveBaseline, nameof(t.LabelOpticalCentreAboveBaseline));
        AssertBitExact(r.LabelBoxLift, t.LabelBoxLift, nameof(t.LabelBoxLift));
        AssertBitExact(r.ButtonLabelMarginBottom, t.ButtonLabelMarginBottom, nameof(t.ButtonLabelMarginBottom));
        AssertBitExact(r.ButtonIconSize, t.ButtonIconSize, nameof(t.ButtonIconSize));
        AssertBitExact(r.WatchBadgeSize, t.WatchBadgeSize, nameof(t.WatchBadgeSize));
        AssertBitExact(r.WatchCheckSize, t.WatchCheckSize, nameof(t.WatchCheckSize));
        AssertBitExact(r.ButtonGap, t.ButtonGap, nameof(t.ButtonGap));
        AssertBitExact(r.SeasonRailGap, t.SeasonRailGap, nameof(t.SeasonRailGap));
        AssertBitExact(r.HeadingRailTop, t.HeadingRailTop, nameof(t.HeadingRailTop));
        AssertBitExact(r.DetailLeadGap, t.DetailLeadGap, nameof(t.DetailLeadGap));
        AssertBitExact(r.EpisodeRailHeight, t.EpisodeRailHeight, nameof(t.EpisodeRailHeight));
        AssertBitExact(r.RowHeaderToViewport, t.RowHeaderToViewport, nameof(t.RowHeaderToViewport));

        AssertBitExact(r.GapSmall, t.GapSmall, nameof(t.GapSmall));
        AssertBitExact(r.GapMedium, t.GapMedium, nameof(t.GapMedium));
        AssertBitExact(r.GapLarge, t.GapLarge, nameof(t.GapLarge));
        AssertTextBitExact(r.Caption, t.Caption, nameof(t.Caption));
        AssertTextBitExact(r.Body, t.Body, nameof(t.Body));
        AssertTextBitExact(r.Heading, t.Heading, nameof(t.Heading));
        AssertTextBitExact(r.PageTitle, t.PageTitle, nameof(t.PageTitle));
        AssertTextBitExact(r.DialogTitle, t.DialogTitle, nameof(t.DialogTitle));

        AssertBitExact(r.ButtonHeight, t.ButtonHeight, nameof(t.ButtonHeight));
        AssertBitExact(r.MenuRowHeight, t.MenuRowHeight, nameof(t.MenuRowHeight));
        AssertBitExact(r.MenuDetailRowHeight, t.MenuDetailRowHeight, nameof(t.MenuDetailRowHeight));
        AssertBitExact(r.MenuRowHeightFor(false), t.MenuRowHeightFor(false), "MenuRowHeightFor(false)");
        AssertBitExact(r.MenuRowHeightFor(true), t.MenuRowHeightFor(true), "MenuRowHeightFor(true)");
        AssertBitExact(r.MenuRowRadius(r.MenuRowHeight), t.MenuRowRadius(t.MenuRowHeight), "MenuRowRadius(oneLine)");
        AssertBitExact(r.MenuRowRadius(r.MenuDetailRowHeight), t.MenuRowRadius(t.MenuDetailRowHeight), "MenuRowRadius(twoLine)");
        AssertBitExact(r.MenuHint(r.MenuRowHeight), t.MenuHint(t.MenuRowHeight), "MenuHint(oneLine)");
        AssertBitExact(r.MenuHint(r.MenuDetailRowHeight), t.MenuHint(t.MenuDetailRowHeight), "MenuHint(twoLine)");

        AssertBitExact(r.TabHeight, t.TabHeight, nameof(t.TabHeight));
        AssertBitExact(r.PillHeight, t.PillHeight, nameof(t.PillHeight));
        AssertBitExact(r.TopBarHeight, t.TopBarHeight, nameof(t.TopBarHeight));
        AssertBitExact(r.TopBarIconSize, t.TopBarIconSize, nameof(t.TopBarIconSize));
        AssertBitExact(r.TopBarLabelGap, t.TopBarLabelGap, nameof(t.TopBarLabelGap));
        AssertBitExact(r.TopBarLabelEndPadding, t.TopBarLabelEndPadding, nameof(t.TopBarLabelEndPadding));
        AssertBitExact(r.TopBarMarkHeight, t.TopBarMarkHeight, nameof(t.TopBarMarkHeight));
        AssertBitExact(r.TopBarCursor, t.TopBarCursor, nameof(t.TopBarCursor));
        AssertBitExact(r.TopBarWordmarkShadowBlur, t.TopBarWordmarkShadowBlur, nameof(t.TopBarWordmarkShadowBlur));
        AssertBitExact(r.TopBarBottom, t.TopBarBottom, nameof(t.TopBarBottom));
        AssertBandBitExact(r.InfoBoxTopFade, t.InfoBoxTopFade, nameof(t.InfoBoxTopFade));

        AssertBitExact(r.CalendarHeaderTop, t.CalendarHeaderTop, nameof(t.CalendarHeaderTop));
        AssertBitExact(r.CalendarStripTop, t.CalendarStripTop, nameof(t.CalendarStripTop));
        AssertBitExact(r.CalendarGridTop, t.CalendarGridTop, nameof(t.CalendarGridTop));
        AssertBitExact(r.CalendarGridPitch, t.CalendarGridPitch, nameof(t.CalendarGridPitch));
        AssertBitExact(r.CalendarDayWidth, t.CalendarDayWidth, nameof(t.CalendarDayWidth));
        AssertBitExact(r.CalendarDayHeight, t.CalendarDayHeight, nameof(t.CalendarDayHeight));
        AssertBitExact(r.CalendarTodayWidth, t.CalendarTodayWidth, nameof(t.CalendarTodayWidth));
        AssertBitExact(r.CalendarTodayHeight, t.CalendarTodayHeight, nameof(t.CalendarTodayHeight));
        AssertBitExact(r.CalendarTodayBottom, t.CalendarTodayBottom, nameof(t.CalendarTodayBottom));
        AssertBitExact(r.CalendarEmptyIconSize, t.CalendarEmptyIconSize, nameof(t.CalendarEmptyIconSize));
        AssertBitExact(r.CalendarPickerCellWidth, t.CalendarPickerCellWidth, nameof(t.CalendarPickerCellWidth));
        AssertBitExact(r.CalendarPickerCellGap, t.CalendarPickerCellGap, nameof(t.CalendarPickerCellGap));
        AssertBitExact(r.CalendarPickerWidth, t.CalendarPickerWidth, nameof(t.CalendarPickerWidth));
        AssertBitExact(r.CalendarTriangleWidth, t.CalendarTriangleWidth, nameof(t.CalendarTriangleWidth));
        AssertBitExact(r.CalendarTriangleHeight, t.CalendarTriangleHeight, nameof(t.CalendarTriangleHeight));
        AssertBitExact(r.CalendarTriangleOffset, t.CalendarTriangleOffset, nameof(t.CalendarTriangleOffset));
        AssertBitExact(r.CalendarLogoShadowBlur, t.CalendarLogoShadowBlur, nameof(t.CalendarLogoShadowBlur));

        AssertBitExact(r.LogoSlotMaxHeight, t.LogoSlotMaxHeight, nameof(t.LogoSlotMaxHeight));
        AssertBitExact(r.FocusLine, t.FocusLine, nameof(t.FocusLine));
        AssertBitExact(r.FocusOffset, t.FocusOffset, nameof(t.FocusOffset));
        AssertBitExact(r.FocusReach, t.FocusReach, nameof(t.FocusReach));
        AssertBitExact(r.CardRadius, t.CardRadius, nameof(t.CardRadius));
        AssertBitExact(r.PosterRadius, t.PosterRadius, nameof(t.PosterRadius));
        AssertBitExact(r.DialogWidth, t.DialogWidth, nameof(t.DialogWidth));
        AssertBitExact(r.DialogPadding, t.DialogPadding, nameof(t.DialogPadding));
        AssertBitExact(r.DialogInnerWidth, t.DialogInnerWidth, nameof(t.DialogInnerWidth));
        AssertBitExact(r.DialogInnerMaxHeight, t.DialogInnerMaxHeight, nameof(t.DialogInnerMaxHeight));
        for (int count = 1; count <= 5; count++)
            AssertBitExact(r.DialogButtonWidth(count), t.DialogButtonWidth(count), $"DialogButtonWidth({count})");

        AssertBitExact(r.DialogRadius, t.DialogRadius, nameof(t.DialogRadius));
        AssertBitExact(r.PanelRadius, t.PanelRadius, nameof(t.PanelRadius));
        AssertBitExact(r.FloatingSurfaceShadowOffsetY, t.FloatingSurfaceShadowOffsetY, nameof(t.FloatingSurfaceShadowOffsetY));
        AssertBitExact(r.FloatingSurfaceShadowBlur, t.FloatingSurfaceShadowBlur, nameof(t.FloatingSurfaceShadowBlur));
        AssertBitExact(r.PillRadius, t.PillRadius, nameof(t.PillRadius));
        AssertBitExact(r.TabRadius, t.TabRadius, nameof(t.TabRadius));
        AssertBitExact(r.ButtonRadius, t.ButtonRadius, nameof(t.ButtonRadius));
        AssertBitExact(r.RingRadius, t.RingRadius, nameof(t.RingRadius));
        AssertBitExact(r.PosterRingRadius, t.PosterRingRadius, nameof(t.PosterRingRadius));

        AssertBitExact(r.MenuPanelWidth, t.MenuPanelWidth, nameof(t.MenuPanelWidth));
        AssertBitExact(r.MenuPanelPadding, t.MenuPanelPadding, nameof(t.MenuPanelPadding));
        AssertBitExact(r.MenuPanelInnerWidth, t.MenuPanelInnerWidth, nameof(t.MenuPanelInnerWidth));
        AssertBitExact(r.MenuHeaderHeight, t.MenuHeaderHeight, nameof(t.MenuHeaderHeight));
        AssertBitExact(r.MenuHeaderTopInset, t.MenuHeaderTopInset, nameof(t.MenuHeaderTopInset));
        AssertBitExact(r.MenuPanelLeft, t.MenuPanelLeft, nameof(t.MenuPanelLeft));
        AssertBitExact(r.MenuPanelBottom, t.MenuPanelBottom, nameof(t.MenuPanelBottom));

        AssertBitExact(r.SafeLeft, t.SafeLeft, nameof(t.SafeLeft));
        AssertBitExact(r.SafeRight, t.SafeRight, nameof(t.SafeRight));
        AssertBitExact(r.SafeTop, t.SafeTop, nameof(t.SafeTop));
        AssertBitExact(r.SafeBottom, t.SafeBottom, nameof(t.SafeBottom));
        AssertBitExact(r.ContentLeft, t.ContentLeft, nameof(t.ContentLeft));
        AssertBitExact(r.ContentRight, t.ContentRight, nameof(t.ContentRight));
        AssertBitExact(r.ContentWidth, t.ContentWidth, nameof(t.ContentWidth));

        AssertSlotsBitExact(r.Poster, t.Poster, nameof(t.Poster));
        AssertSlotsBitExact(r.Wide, t.Wide, nameof(t.Wide));
        AssertSlotsBitExact(r.Cast, t.Cast, nameof(t.Cast));
        AssertSlotsBitExact(r.CalendarWide, t.CalendarWide, nameof(t.CalendarWide));

        AssertBitExact(r.CalendarRowHeight, t.CalendarRowHeight, nameof(t.CalendarRowHeight));
        AssertBitExact(r.Rows.Poster, t.Rows.Poster, "Rows.Poster");
        AssertBitExact(r.Rows.Wide, t.Rows.Wide, "Rows.Wide");
        AssertBitExact(r.Rows.Episodes, t.Rows.Episodes, "Rows.Episodes");
        AssertBitExact(r.Rows.Cast, t.Rows.Cast, "Rows.Cast");
        AssertBitExact(r.Rows.Tallest, t.Rows.Tallest, "Rows.Tallest");
        AssertBitExact(r.FirstRowLine, t.FirstRowLine, nameof(t.FirstRowLine));

        AssertBandBitExact(r.GridTitleLine, t.GridTitleLine, nameof(t.GridTitleLine));
        AssertBitExact(r.GridFirstArtTop, t.GridFirstArtTop, nameof(t.GridFirstArtTop));
        AssertBandBitExact(r.GridTopFade, t.GridTopFade, nameof(t.GridTopFade));
        AssertBitExact(r.GridSecondArtTop, t.GridSecondArtTop, nameof(t.GridSecondArtTop));
        AssertBitExact(r.GridRowPitch, t.GridRowPitch, nameof(t.GridRowPitch));
        AssertBitExact(r.GridRowGap, t.GridRowGap, nameof(t.GridRowGap));

        AssertBitExact(r.PersonFilterTop, t.PersonFilterTop, nameof(t.PersonFilterTop));
        AssertBitExact(r.PersonFirstArtTop, t.PersonFirstArtTop, nameof(t.PersonFirstArtTop));

        AssertBitExact(r.EmptyMessageHeight, t.EmptyMessageHeight, nameof(t.EmptyMessageHeight));
        AssertBitExact(r.EmptyCentreX, t.EmptyCentreX, nameof(t.EmptyCentreX));
        AssertBitExact(r.EmptyCentreY, t.EmptyCentreY, nameof(t.EmptyCentreY));
        AssertBitExact(r.SearchHeaderTop, t.SearchHeaderTop, nameof(t.SearchHeaderTop));
        AssertBitExact(r.SettingsChoicePanelWidth, t.SettingsChoicePanelWidth, nameof(t.SettingsChoicePanelWidth));
        AssertBitExact(r.SettingsCategoryWidth, t.SettingsCategoryWidth, nameof(t.SettingsCategoryWidth));
        AssertBitExact(r.SettingsDescriptionHeight, t.SettingsDescriptionHeight, nameof(t.SettingsDescriptionHeight));
        AssertBitExact(r.SettingsSubtitlePreviewHeight, t.SettingsSubtitlePreviewHeight, nameof(t.SettingsSubtitlePreviewHeight));
        AssertBitExact(r.SearchFieldWidth, t.SearchFieldWidth, nameof(t.SearchFieldWidth));
        AssertBitExact(r.LandingViewportHeight, t.LandingViewportHeight, nameof(t.LandingViewportHeight));
        AssertBitExact(r.PinnedRowMinimumHeight, t.PinnedRowMinimumHeight, nameof(t.PinnedRowMinimumHeight));
        AssertBitExact(r.LandingRowInnerHeight(0), t.LandingRowInnerHeight(0), "LandingRowInnerHeight(0)");
        AssertBitExact(r.LandingRowInnerHeight(500), t.LandingRowInnerHeight(500), "LandingRowInnerHeight(500)");

        AssertBandBitExact(r.InfoBox.Logo, t.InfoBox.Logo, "InfoBox.Logo");
        AssertBandBitExact(r.InfoBox.Metadata, t.InfoBox.Metadata, "InfoBox.Metadata");
        AssertBandBitExact(r.InfoBox.Synopsis, t.InfoBox.Synopsis, "InfoBox.Synopsis");
        AssertBandBitExact(r.InfoBox.Details, t.InfoBox.Details, "InfoBox.Details");
        AssertBandBitExact(r.InfoBox.Buttons, t.InfoBox.Buttons, "InfoBox.Buttons");
        AssertBitExact(r.InfoBox.SynopsisWidth, t.InfoBox.SynopsisWidth, "InfoBox.SynopsisWidth");

        AssertBitExact(r.Backdrop.Height, t.Backdrop.Height, "Backdrop.Height");
        AssertBitExact(r.Backdrop.OpaqueThroughX, t.Backdrop.OpaqueThroughX, "Backdrop.OpaqueThroughX");
        AssertBitExact(r.Backdrop.MiddleScrimX, t.Backdrop.MiddleScrimX, "Backdrop.MiddleScrimX");
        AssertBitExact(r.Backdrop.ClearFromX, t.Backdrop.ClearFromX, "Backdrop.ClearFromX");
        AssertBitExact(r.Backdrop.ClearThroughY, t.Backdrop.ClearThroughY, "Backdrop.ClearThroughY");
        AssertBitExact(r.Backdrop.RowScrimY, t.Backdrop.RowScrimY, "Backdrop.RowScrimY");

        AssertBitExact(r.AzColumnWidth, t.AzColumnWidth, nameof(t.AzColumnWidth));
        AssertBitExact(r.AzColumnLeft, t.AzColumnLeft, nameof(t.AzColumnLeft));
        AssertBandBitExact(r.AzColumnBand, t.AzColumnBand, nameof(t.AzColumnBand));
        AssertBitExact(r.AzScrimStart, t.AzScrimStart, nameof(t.AzScrimStart));
        AssertBitExact(r.AzChipRadius, t.AzChipRadius, nameof(t.AzChipRadius));
        AssertTextBitExact(r.AzHighlightText, t.AzHighlightText, nameof(t.AzHighlightText));
        AssertTextBitExact(r.AzAdjacentText, t.AzAdjacentText, nameof(t.AzAdjacentText));
        AssertTextBitExact(r.AzNearText, t.AzNearText, nameof(t.AzNearText));
        AssertTextBitExact(r.AzRestText, t.AzRestText, nameof(t.AzRestText));
    }

    [Fact]
    public void AllThreePlatformsMatchBitForBit()
    {
        AssertTokensBitExact(LayoutPlatform.Xbox);
        AssertTokensBitExact(LayoutPlatform.TvOs);
        AssertTokensBitExact(LayoutPlatform.Roku);
    }

    [Fact]
    public void ScreenSizeSweepMatchesBitForBit()
    {
        LayoutPlatform[] sweep =
        [
            new(1280, 720, 64, 36, 1),
            new(1280, 720, 48, 27, 0.5),
            new(1366, 768, 68, 38, 1),
            new(2560, 1440, 128, 72, 1),
            new(3840, 2160, 192, 108, 2),
            new(3840, 2160, 160, 120, 1),
            new(1920, 1200, 80, 60, 1),
            new(2560, 1080, 120, 54, 0.5),
            new(3440, 1440, 160, 72, 1),
            new(640, 360, 24, 18, 0.25),
            new(1000, 600, 0, 0, 0.5),
            new(1600, 900, 80, 45, 1.5),
        ];

        foreach (var platform in sweep)
            AssertTokensBitExact(platform);

        var rng = new Random(20261207);
        double[] steps = [0.25, 0.5, 1.0, 1.5, 2.0, 3.0];
        for (int i = 0; i < 200; i++)
        {
            double width = 640 + rng.NextDouble() * 3200;
            double height = 360 + rng.NextDouble() * 1800;
            double safeSide = rng.NextDouble() * (width * 0.12);
            double safeTop = rng.NextDouble() * (height * 0.12);
            double step = steps[rng.Next(steps.Length)];
            var platform = new LayoutPlatform(width, height, safeSide, safeTop, step);

            Exception? refEx = Record.Exception(() => new LayoutTokensReference(platform));
            Exception? rustEx = Record.Exception(() => new LayoutTokens(platform));
            if (refEx is not null || rustEx is not null)
            {
                Assert.Equal(refEx?.GetType(), rustEx?.GetType());
                continue;
            }
            AssertTokensBitExact(platform);
        }
    }

    [Fact]
    public void ValidationAndSnapMatchReference()
    {
        LayoutPlatform[] invalid =
        [
            new(0, 540, 48, 27, 0.5),
            new(-10, 540, 48, 27, 0.5),
            new(960, 0, 48, 27, 0.5),
            new(960, 540, 48, 27, 0),
            new(960, 540, -1, 27, 0.5),
            new(960, 540, 48, -1, 0.5),
            new(double.NaN, 540, 48, 27, 0.5),
            new(double.PositiveInfinity, 540, 48, 27, 0.5),
            new(double.NegativeInfinity, 540, 48, 27, 0.5),
            new(100, 540, 48, 27, 0.5),
        ];

        foreach (var platform in invalid)
        {
            var refEx = Record.Exception(() => new LayoutTokensReference(platform));
            var rustEx = Record.Exception(() => new LayoutTokens(platform));
            Assert.NotNull(refEx);
            Assert.NotNull(rustEx);
            Assert.Equal(refEx.GetType(), rustEx.GetType());
        }

        var r = new LayoutTokensReference(LayoutPlatform.Xbox);
        var t = LayoutTokens.Xbox;
        Assert.Throws<ArgumentOutOfRangeException>(() => t.DialogButtonWidth(0));
        Assert.Throws<ArgumentOutOfRangeException>(() => t.DialogButtonWidth(-3));

        double[] values = [-100.75, -0.5, -0.0, 0.0, 0.25, 0.4999999, 0.5, 1.25, 123.456, 960.0];
        foreach (var v in values)
            AssertBitExact(r.Snap(v), t.Snap(v), $"Snap({v})");
    }
}
