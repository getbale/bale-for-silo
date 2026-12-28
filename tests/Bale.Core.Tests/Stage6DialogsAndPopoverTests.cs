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

    /// <summary>What had the focus in the player gets it back, and what is drawn doesn't need it: its element has it already.</summary>
    [Fact]
    public void TheLayerGivesFocusBack()
    {
        var layer = Source("Services", "OverlayLayer.Focus.cs");
        InOrder(Method(layer, "private static void TakeFocus("), "if (HoldsFocus) return;", "_hadFocus = ", "HoldsFocus = true;");
        InOrder(Method(layer, "private static void GiveFocusBack()"), "if (!HoldsFocus) return;", "HoldsFocus = false;", "_hadFocus?.Focus(FocusState.Programmatic);");
        InOrder(Method(layer, "private static void LeaveFocus()"), "GiveFocusBack();", "_hadFocus = null;", "Layer.Reset();");
        InOrder(Method(Source("Services", "PagesWindow.Focus.cs"), "private static void GuardFocus("), "MayHaveFocus(args.NewFocusedElement)",
            "args.TrySetNewFocusedElement(_element)", "args.Cancel = true;");
    }

    /// <summary>Before the player, which would otherwise pause or seek behind a dialog.</summary>
    [Fact]
    public void KeysGoToTheLayerFirst()
    {
        InOrder(Method(Source("App.xaml.cs"), "private static void OnPreviewKeyDown("), "UiCollection.NoteInput();", "PagesWindow.DropsKey(", "OverlayLayer.OnKey(e, isDown: true);",
            "transport.HandlePlayerKey(");
        InOrder(Method(Source("Services", "OverlayLayer.Focus.cs"), "internal static void OnKey("), "PagesWindow.Key(e, isDown) || NeverPages(e.Key)", "e.Handled = true;");
    }

    /// <summary>Who has a use for Back, and in which order, is native/bale-app/src/navigation/tests's.</summary>
    [Fact]
    public void EveryBackGoesTheSameWay()
    {
        var app = Source("App.xaml.cs");
        Assert.Equal(2, app.Split("args.Handled = PagesWindow.GoBack();").Length - 1);
        Assert.Contains("_isOpen && bale_app_window_back() != 0;", Source("Services", "PagesWindow.cs"));
    }

    [Fact]
    public void SigningOutIsOneTwoButtonDialogThatDecidesTheServersFateWhenConfirmed()
    {
        var questions = Source("Services", "OverlayLayer.Questions.cs");
        InOrder(Method(questions, "internal static void AskToSignOut("), "AccountsSettings.SignOutTitle(account)",
            "OverlayAsk.SignOut(title, AccountsSettings.SignOutMessage(RemovesServer), AccountsSettings.SignOut)",
            "WindowEvent.SignOutAnswered(isConfirmed ? RemovesServer : null)");
    }

    private static XDocument LoadXaml(string rel) => XDocument.Load(Path.Combine(XboxXamlRoot, rel));
    private static XElement Named(XDocument doc, string name) => doc.Descendants().Single(e => (string?)e.Attribute(Xaml + "Name") == name);
}
