using System.Xml.Linq;

namespace Bale.Core.Tests;

/// <summary>Declarative connection parity guards, not a Windows XAML build or Xbox focus verification.</summary>
public class ConnectionChromeTests
{
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly XDocument Theme = Document("Skyline.xaml");

    [Fact]
    public void ChangeAccountKeepsRokuRailAndCardGeometry()
    {
        // TvChangeAccountScreen.kt: 260dp rail of 44dp rows, 380dp pane of 64dp cards; focus fills #EDEDED, cards grow 3%.
        Assert.Equal("260", Resource("SkylineChangeAccountRailWidth").Value);
        Assert.Equal("380", Resource("SkylineChangeAccountPaneWidth").Value);
        var rail = Style("SkylineChangeAccountRailRowStyle");
        Assert.Equal("44", Value(rail, "Height"));
        Assert.Equal("8", Attribute(Named(rail, "Surface"), "CornerRadius"));
        Assert.Equal("#FFEDEDED", StateValue(Named(rail, "Focused"), "Surface.Background"));
        Assert.Equal("Black", StateValue(Named(rail, "Focused"), "Label.Foreground"));
        var card = Style("SkylineChangeAccountCardStyle");
        Assert.Equal("64", Value(card, "Height"));
        Assert.Equal("15", Attribute(Named(card, "Surface"), "CornerRadius"));
        Assert.Equal("1.03", StateValue(Named(card, "Focused"), "Scale.ScaleX"));
        Assert.Equal("1.03", StateValue(Named(card, "Focused"), "Scale.ScaleY"));
        Assert.Equal("40", Value(Style("SkylineChangeAccountTileStyle"), "Width"));
        var page = Document("ChangeAccountPage.xaml").Root!;
        Assert.Contains(page.Descendants(Ui + "TextBlock"), element => (string?)element.Attribute("Text") == "Change account");
        Assert.Contains(page.Descendants(Ui + "TextBlock"), element => (string?)element.Attribute("Text") == "Choose a server, then the account to use on it.");
        Assert.Equal("Add server", (string?)Named(page, "AddServerLabel").Attribute("Text"));
    }

    [Theory]
    [InlineData("SkylineAuthFieldStyle", "TextBox")]
    [InlineData("SkylineAuthPasswordStyle", "PasswordBox")]
    public void SignInFieldsUseNativePartsAndTheSpecsColors(string key, string type)
    {
        // ui-pages.md B.2 item 9: rest fill with a quaternary placeholder; focused white, #6B6F77 placeholder, #111 text.
        var style = Style(key);
        Assert.Equal(type, Attribute(style, "TargetType"));
        Assert.Equal("False", Attribute(Named(style, "ContentElement"), "IsTabStop"));
        Assert.Equal("False", Attribute(Named(style, "PlaceholderTextContentPresenter"), "IsTabStop"));
        Assert.Equal("#FF8A8E96", Attribute(Named(style, "PlaceholderTextContentPresenter"), "Foreground"));
        Assert.Equal("#FF111111", StateValue(Named(style, "Focused"), "ContentElement.Foreground"));
        Assert.Equal("#FF6B6F77", StateValue(Named(style, "Focused"), "PlaceholderTextContentPresenter.Foreground"));
        Assert.Equal("1", StateValue(Named(style, "Focused"), "FocusedField.Opacity"));
        // The corners are the page's (its tokens): no part may paint square ones over them.
        Assert.All(style.Descendants(Ui + "Border"), part => Assert.Equal("{TemplateBinding CornerRadius}", (string?)part.Attribute("CornerRadius")));
    }

    [Fact]
    public void PasswordRowDoesNotUseImplicitReveal()
    {
        var page = Document("MainPage.xaml").Root!;
        var password = Named(page, "PasswordInput");
        Assert.Equal("Hidden", Attribute(password, "PasswordRevealMode"));
        Assert.Equal("Show password", Attribute(Named(page, "RevealButton"), "AutomationProperties.Name"));
        Assert.Contains(Named(page, "PasswordRow").Descendants(), element => element == password);
        foreach (var name in new[] { "ServerBox", "PortBox", "UsernameBox", "PasswordInput" })
            Assert.Equal("True", Attribute(Named(page, name), "PreventKeyboardDisplayOnProgrammaticFocus"));
    }

    [Fact]
    public void SignInPagesShareOneCardOutsideTheColumnTheKeyboardShortens()
    {
        var page = Document("MainPage.xaml").Root!;
        var card = Named(page, "Card");
        Assert.Contains(card.Descendants(), element => element == Named(page, "CodeCard"));
        Assert.Contains(card.Descendants(), element => element == Named(page, "PhoneCard"));
        Assert.DoesNotContain(Named(page, "AuthLayout").Descendants(), element => element == card);
        Assert.Contains(card.Descendants(Ui + "TextBlock"), text => (string?)text.Attribute("Text") == "Easier with a phone");
        foreach (var name in new[] { "ServerPanel", "CodePanel" })
        {
            var scroller = Named(page, name);
            Assert.Equal("{StaticResource SkylineAuthScrollerStyle}", Attribute(scroller, "Style"));
            Assert.Equal("OnPanelFocus", Attribute(scroller, "GotFocus"));
            Assert.Equal("OnPanelSizeChanged", Attribute(scroller, "SizeChanged"));
            Assert.Equal("OnPanelBringIntoViewRequested", Attribute(scroller, "BringIntoViewRequested"));
        }
        Assert.Equal("Disabled", Value(Style("SkylineAuthScrollerStyle"), "HorizontalScrollMode"));
        // Translated button labels are never cut off: every row of buttons wraps.
        foreach (var name in new[] { "ServerActions", "SchemeActions", "SignInActions" })
            Assert.Equal("FlowRow", Named(page, name).Name.LocalName);
    }

    [Fact]
    public void PasswordPageKeepsTheCodeLiveAndAnApprovalWaitsForAPasswordInFlight()
    {
        static string Source(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", file));
        static string Method(string source, string signature)
        {
            var start = source.IndexOf(signature, StringComparison.Ordinal);
            Assert.True(start >= 0, signature);
            return source[start..source.IndexOf("\n    }", start, StringComparison.Ordinal)];
        }

        var main = Source("MainPage.xaml.cs");
        var password = Source("MainPage.Password.cs");
        // Opening the form doesn't touch the pairing, and a code arriving or failing never leaves the form.
        Assert.DoesNotContain("_pairing", Method(password, "private void ShowPasswordScreen("), StringComparison.Ordinal);
        var pairing = Method(main, "private async Task StartPairingAsync(");
        Assert.DoesNotContain("ShowCodeScreen(", pairing, StringComparison.Ordinal);
        Assert.DoesNotContain("PasswordPanel", Method(main, "private void ResetCodeCard("), StringComparison.Ordinal);
        // Back leaves the form for the same code.
        var back = Method(main, "public bool OnBack()");
        Assert.DoesNotContain("StartLoginAsync", back, StringComparison.Ordinal);
        Assert.Contains("_passwordLife?.Cancel();", back, StringComparison.Ordinal);
        // The approval waits for the password, then checks that the password didn't sign in.
        var wait = pairing.IndexOf("_passwordFlight is { } flight) await flight.Task;", StringComparison.Ordinal);
        var check = pairing.IndexOf("if (!IsCurrent(pairing)) return;", Math.Max(wait, 0), StringComparison.Ordinal);
        var complete = pairing.IndexOf("CompleteSignIn(", StringComparison.Ordinal);
        Assert.True(wait >= 0 && wait < check && check < complete);
        // Every end of a password request releases the approval.
        var submit = Method(password, "private async void OnSignInClick(");
        Assert.True(submit.IndexOf("finally", StringComparison.Ordinal) < submit.IndexOf("flight.TrySetResult();", StringComparison.Ordinal));
        // Whichever signs in first ends the other.
        Assert.Contains("_loginLife?.Cancel();", Method(main, "private void CompleteSignIn("), StringComparison.Ordinal);
    }

    [Fact]
    public void ConsentAndRemovalUseSharedSkylineModalDialog()
    {
        // HTTP consent, profile deletion and Accounts confirmations use the shared modal.
        var dialog = Document("ConnectionDialog.xaml").Root!;
        Assert.Equal("SkylineModalDialog", Named(dialog, "Dialog").Name.LocalName);
        var accounts = Document("ServerListPage.xaml").Root!;
        Assert.Equal("SkylineModalDialog", Named(accounts, "Prompt").Name.LocalName);
        var shared = Document("SkylineModalDialog.xaml").Root!;
        Assert.Equal("Collapsed", Attribute(Named(shared, "ModalLayer"), "Visibility"));
    }

    [Theory]
    [InlineData("MainPage.xaml")]
    [InlineData("ServerListPage.xaml")]
    [InlineData("ChangeAccountPage.xaml")]
    [InlineData("ConnectionDialog.xaml")]
    [InlineData("SignOutDialog.xaml")]
    [InlineData("SkylineModalDialog.xaml")]
    public void ConnectionPagesReferenceExistingThemeResources(string file)
    {
        var resources = Theme.Root!.Elements().Select(element => (string?)element.Attribute(Xaml + "Key"))
            .Where(key => key is not null).ToHashSet(StringComparer.Ordinal);
        foreach (var attribute in Document(file).Descendants().Attributes())
        {
            const string prefix = "{StaticResource ";
            if (attribute.Value.StartsWith(prefix, StringComparison.Ordinal)) Assert.Contains(attribute.Value[prefix.Length..^1], resources);
        }
    }

    [Theory]
    [InlineData("SkylineChangeAccountRailRowStyle")]
    [InlineData("SkylineChangeAccountCardStyle")]
    [InlineData("SkylineAuthFieldStyle")]
    [InlineData("SkylineAuthPasswordStyle")]
    public void NewTemplatesHaveNoImplicitTransitions(string key) =>
        Assert.DoesNotContain(Style(key).Descendants(), element => element.Name.LocalName is "BrushTransition" or "ScalarTransition");

    private static XDocument Document(string file) => XDocument.Load(Path.Combine(AppContext.BaseDirectory, file));
    private static XElement Resource(string key) => Theme.Root!.Elements().Single(element => (string?)element.Attribute(Xaml + "Key") == key);
    private static XElement Style(string key) => Resource(key);
    private static XElement Named(XElement root, string name) => root.Descendants().Single(element => (string?)element.Attribute(Xaml + "Name") == name);
    private static string Attribute(XElement element, XName name) => (string)element.Attribute(name)!;
    private static string Value(XElement style, string property) => Attribute(style.Elements(Ui + "Setter").Single(setter => (string?)setter.Attribute("Property") == property), "Value");
    private static string StateValue(XElement state, string target) => Attribute(state.Descendants(Ui + "Setter").Single(setter => (string?)setter.Attribute("Target") == target), "Value");
}
