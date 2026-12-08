using System.Xml.Linq;
using Bale.Core.Detail;

namespace Bale.Core.Tests;

/// <summary>
/// Stage 6 verification: shared SkylineModalDialog with tvOS TVSettingsConfirmationOverlay values,
/// shared Detail and Person reader (D8), and side-anchored Detail More popover (D8).
/// </summary>
public sealed class Stage6DialogsAndPopoverTests
{
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly string XboxXamlRoot = Path.Combine(AppContext.BaseDirectory, "xbox-xaml");
    private static readonly string XboxSrcRoot = Path.Combine(AppContext.BaseDirectory, "xbox-src");

    [Fact]
    public void ActionPopoverPlacementPrefersTrailingSideAndClampsWithinInsets()
    {
        // Trigger near the left side of 960x540: opens on trailing side, top-aligned.
        var trailing = ActionPopoverPlacement.Compute(
            anchorLeft: 320, anchorTop: 220, anchorRight: 360,
            panelWidth: ActionPopoverPlacement.PanelWidth, panelHeight: 160,
            canvasWidth: 960, canvasHeight: 540);
        Assert.Equal(368, trailing.X);
        Assert.Equal(220, trailing.Y);
        Assert.Equal(492, trailing.MaxHeight);
        Assert.False(trailing.OpensLeft);

        // Trigger near the right edge: falls back to leading side.
        var leading = ActionPopoverPlacement.Compute(
            anchorLeft: 700, anchorTop: 220, anchorRight: 740,
            panelWidth: ActionPopoverPlacement.PanelWidth, panelHeight: 160,
            canvasWidth: 960, canvasHeight: 540);
        Assert.Equal(700 - ActionPopoverPlacement.AnchorGap - ActionPopoverPlacement.PanelWidth, leading.X);
        Assert.Equal(220, leading.Y);
        Assert.True(leading.OpensLeft);

        // Trigger near the bottom: nudges upward to clear the 24 epx screen inset.
        var nudged = ActionPopoverPlacement.Compute(
            anchorLeft: 320, anchorTop: 440, anchorRight: 360,
            panelWidth: ActionPopoverPlacement.PanelWidth, panelHeight: 160,
            canvasWidth: 960, canvasHeight: 540);
        Assert.Equal(540 - ActionPopoverPlacement.ScreenInset - 160, nudged.Y);
        Assert.False(nudged.OpensLeft);
    }

    [Fact]
    public void SkylineModalDialogMatchesTvosConfirmationOverlayValues()
    {
        var theme = LoadXaml("Themes/Skyline.xaml");
        Assert.Equal("#9E000000", Resource(theme, "SkylineDialogScrim").Attribute("Color")?.Value);
        Assert.Equal("15", Resource(theme, "SkylineDialogRadius").Value);
        Assert.Equal("24,21,24,21", Resource(theme, "SkylineDialogInset").Value);
        Assert.Equal("8", Resource(theme, "SkylineDialogActionGap").Value);
        Assert.Equal("130", Resource(theme, "SkylineDialogButtonWidth").Value);
        Assert.Equal("160", Resource(theme, "SkylineDialogThreeButtonWidth").Value);
        Assert.Equal("410", Resource(theme, "SkylineDialogMessageMaxWidth").Value);
        Assert.Equal("11", Resource(theme, "SkylineDialogMessageSize").Value);
        Assert.Equal("11", Resource(theme, "SkylineActionPopoverRowTextSize").Value);

        var card = Resource(theme, "SkylineDialogCardStyle");
        Assert.DoesNotContain(card.Elements(Ui + "Setter"), s => s.Attribute("Property")?.Value == "Width");

        var button = Resource(theme, "SkylineDialogButtonStyle");
        Assert.Equal("{StaticResource SkylineDialogButtonWidth}", Setter(button, "Width"));
        Assert.Equal("7", Setter(button, "CornerRadius"));
        Assert.Equal("12", Setter(button, "FontSize"));

        var destructive = Resource(theme, "SkylineDialogDestructiveButtonStyle");
        Assert.Contains("#FFD22F3F", destructive.ToString());

        var modal = LoadXaml("Controls/SkylineModalDialog.xaml");
        Assert.Equal("{StaticResource SkylineDialogScrim}", Named(modal, "ModalLayer").Attribute("Background")?.Value);
        Assert.Equal("{StaticResource SkylineDialogCardStyle}", Named(modal, "DialogCard").Attribute("Style")?.Value);
        Assert.Equal("Collapsed", Named(modal, "ModalLayer").Attribute("Visibility")?.Value);
    }

    [Fact]
    public void ConfirmationQrAndTextDialogsShareSkylineModalDialog()
    {
        Assert.Equal("SkylineModalDialog", Named(LoadXaml("SettingsPage.xaml"), "ResetPrompt").Name.LocalName);
        Assert.Equal("SkylineModalDialog", Named(LoadXaml("RequestsPage.xaml"), "ActionDialog").Name.LocalName);
        Assert.Equal("SkylineModalDialog", Named(LoadXaml("Controls/SignOutDialog.xaml"), "Dialog").Name.LocalName);
        Assert.Equal("SkylineModalDialog", Named(LoadXaml("Controls/ConnectionDialog.xaml"), "Dialog").Name.LocalName);
        Assert.Equal("SkylineModalDialog", Named(LoadXaml("Controls/LinkQrDialog.xaml"), "Dialog").Name.LocalName);
        Assert.Equal("SkylineModalDialog", Named(LoadXaml("Controls/ProfileTextDialog.xaml"), "Dialog").Name.LocalName);

        Assert.False(File.Exists(Path.Combine(XboxXamlRoot, "Controls", "SettingsConfirmDialog.xaml")));
        Assert.False(File.Exists(Path.Combine(XboxXamlRoot, "Controls", "RequestDialog.xaml")));
    }

    [Fact]
    public void DetailAndPersonUseTheSharedReaderWhileRequestSynopsisStaysStatic()
    {
        var detail = LoadXaml("DetailPage.xaml");
        Assert.DoesNotContain(detail.Descendants(), e => (string?)e.Attribute(Xaml + "Name") is "SynopsisButton" or "SynopsisPanel" or "FullSynopsis");
        Assert.Equal("TitleBlock", Named(LoadXaml("Controls/CompactHeroLayer.xaml"), "Editorial").Name.LocalName);
        Assert.Equal("SkylineModalDialog", Named(detail, "SynopsisReader").Name.LocalName);
        var titleBlock = LoadXaml("Controls/TitleBlock.xaml");
        Assert.Equal("False", Named(titleBlock, "SynopsisButton").Attribute("IsTabStop")?.Value);
        var detailSynopsis = Named(titleBlock, "Synopsis");
        Assert.Equal("TextBlock", detailSynopsis.Name.LocalName);
        Assert.Equal("3", detailSynopsis.Attribute("MaxLines")?.Value);

        var requestDetail = LoadXaml("RequestDetailPage.xaml");
        Assert.DoesNotContain(requestDetail.Descendants(), e => (string?)e.Attribute(Xaml + "Name") is "SynopsisButton" or "DialogLayer" or "FullSynopsis");
        var requestSynopsis = Named(requestDetail, "Synopsis");
        Assert.Equal("TextBlock", requestSynopsis.Name.LocalName);

        var person = LoadXaml("PersonPage.xaml");
        Assert.DoesNotContain(person.Descendants(), e => (string?)e.Attribute(Xaml + "Name") is "BioButton" or "BioDialog" or "FullBio");
        Assert.Equal("SkylineModalDialog", Named(person, "BiographyReader").Name.LocalName);
        var bio = Named(person, "Bio");
        Assert.Equal("TextBlock", bio.Name.LocalName);
        var bioStyle = Resource(LoadXaml("Themes/Skyline.xaml"), "SkylinePersonBioStyle");
        Assert.Equal("7", Setter(bioStyle, "MaxLines"));

        var personV2 = File.ReadAllText(Path.Combine(XboxSrcRoot, "PersonPage.LayoutV2.cs"));
        Assert.Contains("LayoutV2.ConfigureSynopsisButton", personV2);
        Assert.Contains("BiographyReader.ShowReader", personV2);
    }

    [Fact]
    public void DetailMoreActionsUseSideAnchoredPopoverWithoutDarkScrim()
    {
        var detail = LoadXaml("DetailPage.xaml");
        Assert.DoesNotContain(detail.Descendants(), e => (string?)e.Attribute(Xaml + "Name") is "DialogLayer" or "MorePanel");
        Assert.Equal("DetailActionPopover", Named(detail, "MorePopover").Name.LocalName);

        var popover = LoadXaml("Controls/DetailActionPopover.xaml");
        Assert.Equal("Transparent", Named(popover, "ModalLayer").Attribute("Background")?.Value);
        Assert.Equal("{StaticResource SkylineActionPopoverPanelStyle}", Named(popover, "MenuPanel").Attribute("Style")?.Value);
        var actions = Named(popover, "Options").Elements(Ui + "Button").Select(b => (string?)b.Attribute(Xaml + "Name") ?? string.Empty).ToArray();
        Assert.Equal(["ShowSeriesInfoItem", "FavoriteItem", "WatchedItem", "SeasonWatchedItem", "SeasonItem", "SeriesItem"], actions);

        var theme = LoadXaml("Themes/Skyline.xaml");
        var panelStyle = Resource(theme, "SkylineActionPopoverPanelStyle");
        Assert.Equal("280", Setter(panelStyle, "Width"));
        Assert.Equal("11", Setter(panelStyle, "CornerRadius"));
        Assert.Equal("7", Setter(panelStyle, "Padding"));

        var detailSrc = File.ReadAllText(Path.Combine(XboxSrcRoot, "DetailPage.xaml.cs"));
        Assert.Contains("MorePopover.ShowV2(state, MoreButton, V2PlaybackActions(), preferred);", detailSrc);
        Assert.Contains("return MorePopover.Dismiss();", detailSrc);
        Assert.Contains("FocusAction(MoreButton)", detailSrc);
    }

    private static XDocument LoadXaml(string rel) => XDocument.Load(Path.Combine(XboxXamlRoot, rel));
    private static XElement Named(XDocument doc, string name) => doc.Descendants().Single(e => (string?)e.Attribute(Xaml + "Name") == name);
    private static XElement Resource(XDocument theme, string key) => theme.Root!.Elements().Single(e => (string?)e.Attribute(Xaml + "Key") == key);
    private static string? Setter(XElement style, string property) => style.Elements(Ui + "Setter").Single(s => (string?)s.Attribute("Property") == property).Attribute("Value")?.Value;
}
