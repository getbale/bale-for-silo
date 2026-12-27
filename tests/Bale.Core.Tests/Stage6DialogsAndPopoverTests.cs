using System.Xml.Linq;
using Bale.Core.Detail;

namespace Bale.Core.Tests;

/// <summary>
/// The app's side of what opens over a page (native/bale-app/src/overlays, whose tests have what each one says and does): one place
/// in the window that draws nothing itself, holds the focus and passes the keys.
/// </summary>
public sealed class Stage6DialogsAndPopoverTests
{
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly string XboxXamlRoot = Path.Combine(AppContext.BaseDirectory, "xbox-xaml");
    private static readonly string XboxSrcRoot = Path.Combine(AppContext.BaseDirectory, "xbox-src");

    private static string Source(params string[] path) =>
        File.ReadAllText(Path.Combine([XboxSrcRoot, .. path])).ReplaceLineEndings("\n");

    private static void InOrder(string text, params string[] parts)
    {
        var at = -1;
        foreach (var part in parts)
        {
            var next = text.IndexOf(part, at + 1, StringComparison.Ordinal);
            Assert.True(next > at, "out of order or missing: " + part);
            at = next;
        }
    }

    private static string Method(string source, string signature)
    {
        var start = source.IndexOf(signature, StringComparison.Ordinal);
        Assert.True(start >= 0, signature);
        return source[start..source.IndexOf("\n    }", start, StringComparison.Ordinal)];
    }

    [Fact]
    public void ADialogIsDrawnByRustWithNoXamlCopy()
    {
        // ST-6a: no second copy of the dialogs is kept; the scrim, card and buttons are native/bale-ui's.
        foreach (var name in new[] { "SkylineModalDialog", "ProfilePinDialog", "LeaveDialog", "SignOutDialog", "LinkQrDialog", "SettingsConfirmDialog", "RequestDialog" })
            Assert.False(File.Exists(Path.Combine(XboxXamlRoot, "Controls", name + ".xaml")), name);
        Assert.DoesNotContain("SkylineDialog", File.ReadAllText(Path.Combine(XboxXamlRoot, "Themes", "Skyline.xaml")), StringComparison.Ordinal);
    }

    /// <summary>Hidden first, XAML would hand the focus to the shell's bar.</summary>
    [Fact]
    public void TheLayerGivesFocusBackWhileItStillHasIt()
    {
        var layer = Source("Services", "OverlayLayer.Focus.cs");
        InOrder(Method(layer, "private static void GiveFocusBack()"), "LetFocusGo();", "ReturnFocus();");
        Assert.DoesNotContain("Collapsed", Method(layer, "private static void GiveFocusBack()"), StringComparison.Ordinal);
        InOrder(Method(layer, "private static void LeaveFocusPlace()"), "ReturnFocus();", "host.Visibility = Visibility.Collapsed;");
        InOrder(Method(layer, "private static void TakeFocus("), "_heldRoot.GettingFocus += KeepFocus;", "host.Focus(FocusState.Programmatic)");
        InOrder(Method(layer, "private static void KeepFocus("), "args.TrySetNewFocusedElement(_host)", "args.Cancel = true;");
    }

    /// <summary>What App.xaml.cs does with every key of a page: its handlers never see one in the layer's popup.</summary>
    [Fact]
    public void KeysInTheLayerFollowTheWindowsRules()
    {
        var keys = Method(Source("Services", "OverlayLayer.Focus.cs"), "private static void OnKey(");
        InOrder(keys, "UiCollection.NoteInput();", "PageFrame.IsTransitioning", "bale_app_overlays_key((int)e.OriginalKey", "NeverPages(e.Key)", "e.Handled = true;");
    }

    [Fact]
    public void BackAsksTheLayerBeforeThePage()
    {
        var app = Source("App.xaml.cs");
        InOrder(Method(app, "internal static bool GoBack(Frame frame)"), "PageFrame.IsTransitioning", "OverlayLayer.TakesBack()", "page.OnBack()", "frame.GoBack();");
        Assert.Contains("frame.Content is ShellPage shell && OverlayLayer.AskToLeave(shell, shell.CaptureRustBarFocus());", app, StringComparison.Ordinal);
        Assert.Equal(2, app.Split("args.Handled = GoBack(frame) || AskToLeave(frame);").Length - 1);
    }

    [Fact]
    public void SigningOutIsOneTwoButtonDialogThatDecidesTheServersFateWhenConfirmed()
    {
        var questions = Source("Services", "OverlayLayer.Questions.cs");
        InOrder(Method(questions, "internal static void AskToSignOut("), "AccountsSettings.SignOutTitle(account)",
            "OverlayAsk.SignOut(title, AccountsSettings.SignOutMessage(RemovesServer), AccountsSettings.SignOut)",
            "if (isConfirmed) signOut(RemovesServer);", "else stays();");
    }

    [Fact]
    public void AQuestionOfThePageGoesWithIt()
    {
        foreach (var page in new[] { "ShellPage.xaml.cs", "RustAppPage.xaml.cs" })
            Assert.Contains("OverlayLayer.LeaveQuestion(this);", Method(Source(page), "protected override void OnNavigatedFrom("), StringComparison.Ordinal);
    }

    /// <summary>The menus of every page that Rust draws, a title's "…" and its selectors among them.</summary>
    [Fact]
    public void ThePagesMenusUseTheSharedPanel()
    {
        var page = File.ReadAllText(Path.Combine(XboxSrcRoot, "RustAppPage.xaml.cs"));
        Assert.Contains("new OverlayMenuPanel { UseRust = true, Visibility = Visibility.Collapsed }", page, StringComparison.Ordinal);
        var titles = File.ReadAllText(Path.Combine(XboxSrcRoot, "RustAppPage.Titles.cs"));
        Assert.Contains("var menu = _menu ??= CreateMenu(Root);", titles, StringComparison.Ordinal);
        Assert.Contains("dividerBefore: request.GetProperty(\"divider_before\").GetInt32()", titles, StringComparison.Ordinal);
    }

    private static XDocument LoadXaml(string rel) => XDocument.Load(Path.Combine(XboxXamlRoot, rel));
    private static XElement Named(XDocument doc, string name) => doc.Descendants().Single(e => (string?)e.Attribute(Xaml + "Name") == name);
}
