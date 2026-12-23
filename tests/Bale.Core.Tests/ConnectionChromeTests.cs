using System.Xml.Linq;

namespace Bale.Core.Tests;

/// <summary>Declarative connection parity guards, not a Windows XAML build or Xbox focus verification.</summary>
public class ConnectionChromeTests
{
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly XDocument Theme = Document("Skyline.xaml");

    [Fact]
    public void ChangeAccountDrawsTheSpecsRowsAndListsWithSharedParts()
    {
        // ui-pages.md B.2 item 10: Rust draws the servers and the shown server's accounts (Settings' accounts mode); the
        // page has no XAML rows of its own.
        string Source(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", file));
        var rust = Source("ChangeAccountPage.RustV2.cs");
        var page = Source("ChangeAccountPage.xaml.cs");
        Assert.Empty(Document("ChangeAccountPage.xaml").Descendants(Ui + "Button"));
        Assert.Contains("RustSettingsRows.Line.AccountRow(account.DisplayName, DetailLine(account) ?? string.Empty,", rust);
        Assert.Contains("RustSettingsRows.Line.AccountRow(\"Add an account\", string.Empty, null, current: false)", rust);
        Assert.Contains("categories.Add(new(\"Add a server\", new List<RustSettingsRows.Line>(), Plus: true));", rust);
        Assert.Contains("account.NeedsSignIn ? \"Sign in again\"", page);
        // No Back button as the root page; Up from the first row goes to it otherwise.
        Assert.Contains("TopBar.ShowBack = !IsRoot;", page);
        Assert.Contains("BackBar.FocusFrom(Host);", rust);
    }

    [Fact]
    public void ChangeAccountComesBackFromSignInWhereItWasLeft()
    {
        // behavior-spec RT-5: the page is kept with its place, which a new opening forgets.
        Assert.Equal("Required", Attribute(Document("ChangeAccountPage.xaml").Root!, "NavigationCacheMode"));
        var page = Source("ChangeAccountPage.xaml.cs");
        Assert.Contains("if (!returning) _lastKey = null;", page);
        Assert.Contains("if (AccountsSettings.PlaceOf(_groups, _lastKey) is { } kept) _place = kept;", page);
        Assert.Contains("_lastKey = AccountsSettings.PlaceKey(_groups, category, row);", Source("ChangeAccountPage.RustV2.cs"));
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
        Assert.Equal("Hidden", Attribute(Named(page, "PasswordInput"), "PasswordRevealMode"));
        foreach (var name in new[] { "ServerBox", "PortBox", "UsernameBox", "PasswordInput" })
            Assert.Equal("True", Attribute(Named(page, name), "PreventKeyboardDisplayOnProgrammaticFocus"));
        // Rust draws the show-password button beside the password; its name says what it does next.
        var rust = Source("MainPage.RustV2.cs");
        Assert.Contains("\"Hide password\" : \"Show password\"", rust, StringComparison.Ordinal);
        Assert.Contains("[SignInTarget.Password, SignInTarget.Reveal]", rust, StringComparison.Ordinal);
    }

    [Fact]
    public void SignInPagesShareOneCardOutsideTheColumnTheKeyboardShortens()
    {
        // Rust draws both pages and their one card box: the phone tip beside the address, the code beside both ways
        // to sign in. Only the fields' invisible text boxes stay in XAML.
        var page = Document("MainPage.xaml").Root!;
        Assert.Empty(page.Descendants(Ui + "ScrollViewer"));
        Assert.Empty(page.Descendants(Ui + "Button"));
        var rust = Source("MainPage.RustV2.cs");
        Assert.Contains("json.WriteStartObject(\"card\");", rust, StringComparison.Ordinal);
        Assert.Contains("json.WriteStartObject(\"code\");", rust, StringComparison.Ordinal);
        Assert.Contains("\"Easier with a phone\"", rust, StringComparison.Ordinal);
        // The on-screen keyboard's covered height goes to Rust, which moves only the column above it.
        Assert.Contains("_keyboard = new(occluded => _rust?.SignInKeyboard(occluded));", Source("MainPage.xaml.cs"), StringComparison.Ordinal);
        Assert.DoesNotContain("\"top\"", rust, StringComparison.Ordinal);
    }

    [Fact]
    public void PasswordPageKeepsTheCodeLiveAndAnApprovalWaitsForAPasswordInFlight()
    {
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
        // HTTP consent, profile deletion and Accounts confirmations use the shared modal, drawn by Rust.
        Assert.Contains("private readonly SkylineModalDialog Dialog = new();", Source(Path.Combine("Controls", "ConnectionDialog.cs")));
        var accounts = Document("ServerListPage.xaml").Root!;
        Assert.Equal("SkylineModalDialog", Named(accounts, "Prompt").Name.LocalName);
        var shared = Source(Path.Combine("Controls", "SkylineModalDialog.cs"));
        Assert.Contains("_layer = new Grid { Visibility = Visibility.Collapsed };", shared);
        Assert.Contains("RustDialog.Open(", shared);
    }

    [Theory]
    [InlineData("MainPage.xaml")]
    [InlineData("ServerListPage.xaml")]
    [InlineData("ChangeAccountPage.xaml")]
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
    [InlineData("SkylineAuthFieldStyle")]
    [InlineData("SkylineAuthPasswordStyle")]
    public void NewTemplatesHaveNoImplicitTransitions(string key) =>
        Assert.DoesNotContain(Style(key).Descendants(), element => element.Name.LocalName is "BrushTransition" or "ScalarTransition");

    private static string Source(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", file));
    private static XDocument Document(string file) => XDocument.Load(Path.Combine(AppContext.BaseDirectory, file));
    private static XElement Resource(string key) => Theme.Root!.Elements().Single(element => (string?)element.Attribute(Xaml + "Key") == key);
    private static XElement Style(string key) => Resource(key);
    private static XElement Named(XElement root, string name) => root.Descendants().Single(element => (string?)element.Attribute(Xaml + "Name") == name);
    private static string Attribute(XElement element, XName name) => (string)element.Attribute(name)!;
    private static string Value(XElement style, string property) => Attribute(style.Elements(Ui + "Setter").Single(setter => (string?)setter.Attribute("Property") == property), "Value");
    private static string StateValue(XElement state, string target) => Attribute(state.Descendants(Ui + "Setter").Single(setter => (string?)setter.Attribute("Target") == target), "Value");
}
