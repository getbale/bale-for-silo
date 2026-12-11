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
    public void SkylineModalDialogMatchesTvosConfirmationOverlayValues()
    {
        var theme = LoadXaml("Themes/Skyline.xaml");
        Assert.Equal("#9E000000", Resource(theme, "SkylineDialogScrim").Attribute("Color")?.Value);
        Assert.Equal("15", Resource(theme, "SkylineDialogRadius").Value);
        Assert.Equal("24,21,24,21", Resource(theme, "SkylineDialogInset").Value);
        Assert.Equal("130", Resource(theme, "SkylineDialogButtonWidth").Value);
        Assert.Equal("410", Resource(theme, "SkylineDialogMessageMaxWidth").Value);
        Assert.Equal("11", Resource(theme, "SkylineDialogMessageSize").Value);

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
    public void SigningOutIsOneTwoButtonDialogThatDecidesTheServersFateWhenConfirmed()
    {
        var dialog = File.ReadAllText(Path.Combine(XboxSrcRoot, "Controls", "SignOutDialog.xaml.cs"));
        Assert.Contains("AccountsSettings.SignOutTitle(account)", dialog, StringComparison.Ordinal);
        Assert.Contains("Dialog.Show(title, AccountsSettings.SignOutMessage(RemovesServer), AccountsSettings.SignOut);", dialog, StringComparison.Ordinal);
        Assert.Contains("SignOutRequested?.Invoke(RemovesServer);", dialog, StringComparison.Ordinal);
        Assert.DoesNotContain("AdditionalDestructive", File.ReadAllText(Path.Combine(XboxSrcRoot, "Controls", "SkylineModalDialog.xaml.cs")), StringComparison.Ordinal);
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
        Assert.Equal("OverlayMenuPanel", Named(popover, "V2Menu").Name.LocalName);
        var code = File.ReadAllText(Path.Combine(XboxSrcRoot, "Controls", "DetailActionPopover.xaml.cs"));
        Assert.Contains("V2Menu.Show(\"More\", actions.Select(entry => entry.Row).ToArray(),", code);
        Assert.Contains("dividerBefore: playbackActions.Count", code);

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
