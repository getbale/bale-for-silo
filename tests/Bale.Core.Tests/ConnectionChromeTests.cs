using System.Xml.Linq;

namespace Bale.Core.Tests;

/// <summary>Declarative connection parity guards, not a Windows XAML build or Xbox focus verification.</summary>
public class ConnectionChromeTests
{
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly XDocument Theme = Document("Skyline.xaml");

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
    public void ConsentAndRemovalUseSharedSkylineModalDialog()
    {
        // HTTP consent and every question of a Rust page (Accounts' confirmations) use the shared modal, drawn by Rust.
        Assert.Contains("private SkylineModalDialog? _consent;", Source("RustAppPage.SignIn.cs"));
        Assert.Contains("private SkylineModalDialog? _question;", Source("RustAppPage.xaml.cs"));
        var shared = Source(Path.Combine("Controls", "SkylineModalDialog.cs"));
        Assert.Contains("_layer = new Grid { Visibility = Visibility.Collapsed };", shared);
        Assert.Contains("RustDialog.Open(", shared);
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
