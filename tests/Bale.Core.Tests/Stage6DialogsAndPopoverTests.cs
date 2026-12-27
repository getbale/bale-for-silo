using System.Xml.Linq;
using Bale.Core.Detail;

namespace Bale.Core.Tests;

/// <summary>
/// Stage 6 verification: shared SkylineModalDialog with tvOS TVSettingsConfirmationOverlay values,
/// shared Detail and Person reader (D8), and side-anchored Detail More popover (D8).
/// </summary>
public sealed class Stage6DialogsAndPopoverTests
{
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly string XboxXamlRoot = Path.Combine(AppContext.BaseDirectory, "xbox-xaml");
    private static readonly string XboxSrcRoot = Path.Combine(AppContext.BaseDirectory, "xbox-src");

    [Fact]
    public void TheSharedDialogIsDrawnByRustWithNoXamlCopy()
    {
        // ST-6a: no second copy of the dialogs is kept; the scrim, card and buttons are native/bale-ui's.
        foreach (var name in new[] { "SkylineModalDialog", "ProfilePinDialog", "LeaveDialog", "SignOutDialog", "ConnectionDialog", "LinkQrDialog" })
        {
            Assert.False(File.Exists(Path.Combine(XboxXamlRoot, "Controls", name + ".xaml")), name);
            Assert.True(File.Exists(Path.Combine(XboxSrcRoot, "Controls", name + ".cs")), name);
        }
        var modal = File.ReadAllText(Path.Combine(XboxSrcRoot, "Controls", "SkylineModalDialog.cs"));
        Assert.Contains("RustDialog.Open(", modal, StringComparison.Ordinal);
        Assert.Contains("tokens.DialogButtonWidth(_slots.Length)", modal, StringComparison.Ordinal);
        Assert.DoesNotContain("SkylineDialog", File.ReadAllText(Path.Combine(XboxXamlRoot, "Themes", "Skyline.xaml")), StringComparison.Ordinal);
    }

    [Fact]
    public void ADialogThatCannotDrawTakesItsSafeAnswer()
    {
        foreach (var name in new[] { "SkylineModalDialog", "ProfilePinDialog" })
        {
            var source = File.ReadAllText(Path.Combine(XboxSrcRoot, "Controls", name + ".cs"));
            var answer = source[source.IndexOf("private void AnswerSafely()", StringComparison.Ordinal)..];
            answer = answer[..answer.IndexOf("\n    }", StringComparison.Ordinal)];
            // The toast, then Back's answer once the opener's Show has returned, unless the dialog moved on meanwhile.
            Assert.Contains("Toasts.Show(DialogSafeAnswer.CouldNotOpen);", answer, StringComparison.Ordinal);
            Assert.Contains("if (opening == _opening && IsOpen && !RustShown) Dismiss();", answer, StringComparison.Ordinal);
            Assert.Contains("AnswerSafely();", source[..source.IndexOf("private void AnswerSafely()", StringComparison.Ordinal)], StringComparison.Ordinal);
        }
    }

    [Fact]
    public void ConfirmationQrAndTextDialogsShareSkylineModalDialog()
    {
        Assert.Equal("SkylineModalDialog", Named(LoadXaml("SettingsPage.xaml"), "ResetPrompt").Name.LocalName);
        Assert.Contains("_question = new SkylineModalDialog();", File.ReadAllText(Path.Combine(XboxSrcRoot, "RustAppPage.xaml.cs")), StringComparison.Ordinal);
        foreach (var name in new[] { "SignOutDialog", "ConnectionDialog", "LinkQrDialog", "LeaveDialog" })
            Assert.Contains("private readonly SkylineModalDialog Dialog = new();",
                File.ReadAllText(Path.Combine(XboxSrcRoot, "Controls", name + ".cs")), StringComparison.Ordinal);

        Assert.False(File.Exists(Path.Combine(XboxXamlRoot, "Controls", "SettingsConfirmDialog.xaml")));
        Assert.False(File.Exists(Path.Combine(XboxXamlRoot, "Controls", "RequestDialog.xaml")));
    }

    [Fact]
    public void SigningOutIsOneTwoButtonDialogThatDecidesTheServersFateWhenConfirmed()
    {
        var dialog = File.ReadAllText(Path.Combine(XboxSrcRoot, "Controls", "SignOutDialog.cs"));
        Assert.Contains("AccountsSettings.SignOutTitle(account)", dialog, StringComparison.Ordinal);
        Assert.Contains("Dialog.Show(title, AccountsSettings.SignOutMessage(RemovesServer), AccountsSettings.SignOut);", dialog, StringComparison.Ordinal);
        Assert.Contains("SignOutRequested?.Invoke(RemovesServer);", dialog, StringComparison.Ordinal);
        // Settings' hint promises what the dialog does: there is no choice to keep the server.
        Assert.Contains("SignOut => AccountsSettings.AccountDescription,", File.ReadAllText(Path.Combine(XboxSrcRoot, "SettingsTextV2.cs")),
            StringComparison.Ordinal);
        Assert.DoesNotContain("AdditionalDestructive", File.ReadAllText(Path.Combine(XboxSrcRoot, "Controls", "SkylineModalDialog.cs")), StringComparison.Ordinal);
    }

    [Fact]
    public void DetailAndPersonUseTheSharedReader()
    {
        var detail = LoadXaml("RustDetailPage.xaml");
        Assert.Equal("SkylineModalDialog", Named(detail, "SynopsisReader").Name.LocalName);
    }

    [Fact]
    public void DetailMenusUseTheSharedRustPanel()
    {
        var detail = LoadXaml("RustDetailPage.xaml");
        Assert.DoesNotContain(detail.Descendants(), e => (string?)e.Attribute(Xaml + "Name") is "DialogLayer" or "MorePanel");
        Assert.Equal("OverlayMenuPanel", Named(detail, "MoreMenu").Name.LocalName);
        Assert.Equal("OverlayMenuPanel", Named(detail, "SelectorMenu").Name.LocalName);

        var detailSrc = File.ReadAllText(Path.Combine(XboxSrcRoot, "RustDetailPage.More.cs"));
        Assert.Contains("MoreMenu.UseRust = true;", detailSrc);
        Assert.Contains("SelectorMenu.UseRust = true;", detailSrc);
        Assert.Contains("dividerBefore: more.DividerBefore", detailSrc);
        Assert.Contains("return DismissMore();", detailSrc);
    }

    private static XDocument LoadXaml(string rel) => XDocument.Load(Path.Combine(XboxXamlRoot, rel));
    private static XElement Named(XDocument doc, string name) => doc.Descendants().Single(e => (string?)e.Attribute(Xaml + "Name") == name);
}
