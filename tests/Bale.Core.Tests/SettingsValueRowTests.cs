using System.Text.RegularExpressions;
using System.Xml.Linq;

namespace Bale.Core.Tests;

/// <summary>
/// Settings' shared value row, Controls/SettingsValueRow (TVSettingsComponents.swift:306-330 TVSettingsPickerRow;
/// TvSettingsScreen.kt SettingsValueRow): the control, its implicit Skyline style, and its use by Settings and Settings ›
/// Accounts. The Xbox app compiles only on Windows, so the source and XAML are pinned here; this does not render UWP.
/// </summary>
public class SettingsValueRowTests
{
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly XNamespace Controls = "using:Bale.Xbox.Controls";

    private static string Source(params string[] path) =>
        File.ReadAllText(Path.Combine([AppContext.BaseDirectory, "xbox-src", .. path])).ReplaceLineEndings("\n");

    private static XDocument Page(string file) => XDocument.Load(Path.Combine(AppContext.BaseDirectory, "xbox-xaml", file));

    private static XElement Theme => XDocument.Load(Path.Combine(AppContext.BaseDirectory, "xbox-xaml", "Themes", "Skyline.xaml")).Root!;

    /// <summary>The implicit style: no key, targeting the control.</summary>
    private static XElement RowStyle => Theme.Elements(Ui + "Style")
        .Single(style => style.Attribute(Xaml + "Key") is null && (string?)style.Attribute("TargetType") == "controls:SettingsValueRow");

    private static XElement Named(XElement parent, string name) =>
        parent.Descendants().Single(element => (string?)element.Attribute(Xaml + "Name") == name);

    private static string StateValue(XElement state, string target) =>
        (string)state.Descendants(Ui + "Setter").Single(setter => (string?)setter.Attribute("Target") == target).Attribute("Value")!;

    [Fact]
    public void TheControlIsAButtonWithLabelAndValueProperties()
    {
        var code = Source("Controls", "SettingsValueRow.cs");
        // A Button, so the pages' focus moves, visibility and Click work on it unchanged; partial for CsWinRT under AOT.
        Assert.Contains("public sealed partial class SettingsValueRow : Button", code);
        foreach (var property in new[] { "Label", "Value" })
        {
            Assert.Contains($"public static readonly DependencyProperty {property}Property = DependencyProperty.Register(\n        nameof({property}), typeof(string), typeof(SettingsValueRow), new PropertyMetadata(string.Empty, OnTextChanged));", code);
            Assert.Matches(new Regex($@"public string {property}\s*\{{\s*get => \(string\)GetValue\({property}Property\);\s*set => SetValue\({property}Property, value\);"), code);
        }
        // The value state follows the value once the template is there and on every change; Narrator reads "Label, Value"
        // unless markup named the row (the Use Profile Setting rows).
        Assert.Contains("base.OnApplyTemplate();\n        UpdateValueState();", code);
        Assert.Contains("VisualStateManager.GoToState(this, string.IsNullOrEmpty(Value) ? \"WithoutValue\" : \"WithValue\", false);", code);
        Assert.Contains("if (!string.IsNullOrEmpty(current) && current != _automationName) return;", code);
        Assert.Contains("_automationName = string.IsNullOrEmpty(Value) ? Label : Label + \", \" + Value;", code);
        // A DependencyProperty callback that throws would end the app at XAML load: it logs instead.
        Assert.Contains("Log.Error(\"Settings value row\", error);", code);
        // It reads no XAML resource from code (AGENTS.md, Native AOT).
        Assert.DoesNotContain("Resources[", code);
    }

    [Fact]
    public void TheImplicitStyleDrawsLabelValueAndChevronOnTheValueRowPlatter()
    {
        var style = RowStyle;
        // The geometry, platter and colours are the Button value row's (38 high, 540 max, 12 padding, 7 corners).
        Assert.Equal("{StaticResource SkylineSettingsValueRowStyle}", (string?)style.Attribute("BasedOn"));
        var template = style.Descendants(Ui + "ControlTemplate").Single();
        Assert.Equal("controls:SettingsValueRow", (string?)template.Attribute("TargetType"));
        var label = Named(template, "LabelText");
        Assert.Equal("{TemplateBinding Label}", (string?)label.Attribute("Text"));
        Assert.Equal("{StaticResource SkylineSettingsRowTextStyle}", (string?)label.Attribute("Style"));
        Assert.Null(label.Attribute("Grid.Column"));
        var value = Named(template, "ValueText");
        Assert.Equal("{TemplateBinding Value}", (string?)value.Attribute("Text"));
        Assert.Equal("{StaticResource SkylineSettingsValueTextStyle}", (string?)value.Attribute("Style"));
        Assert.Equal("1", (string?)value.Attribute("Grid.Column"));
        var chevron = Named(template, "Chevron").Parent!;
        Assert.Equal("2", (string?)chevron.Attribute("Grid.Column"));
        Assert.Equal("0.55", (string?)chevron.Attribute("Opacity"));
        Assert.Equal(["*", "Auto", "Auto"], template.Descendants(Ui + "ColumnDefinition").Select(column => (string?)column.Attribute("Width")));
        // Focus: the white platter with dark label, value and chevron, no zoom.
        var focused = Named(template, "Focused");
        Assert.Equal("{StaticResource SkylinePrimary}", StateValue(focused, "Row.Background"));
        foreach (var target in new[] { "LabelText.Foreground", "ValueText.Foreground", "Chevron.Fill" }) Assert.Equal("Black", StateValue(focused, target));
        Assert.DoesNotContain(template.Descendants(Ui + "Setter"), setter => ((string?)setter.Attribute("Target"))?.Contains("Scale", StringComparison.Ordinal) == true);
        // An empty value collapses (Android's value.isNotBlank()); the state names are the ones the code goes to.
        Assert.Equal(["WithValue", "WithoutValue"], Named(template, "ValueStates").Elements(Ui + "VisualState").Select(state => (string?)state.Attribute(Xaml + "Name")));
        Assert.Equal("Collapsed", StateValue(Named(template, "WithoutValue"), "ValueText.Visibility"));
        // AGENTS.md Native AOT rules: no implicit transitions in a template; text, not presented element content.
        Assert.DoesNotContain(template.Descendants(), element => element.Name.LocalName is "BrushTransition" or "ScalarTransition");
        Assert.Empty(template.Descendants(Ui + "ContentPresenter"));
    }

    [Fact]
    public void AccountsBuildsItsRowsFromTheSharedRow()
    {
        var code = Source("ServerListPage.xaml.cs");
        Assert.Contains("private static Button Row(string label, string? value = null) => new SettingsValueRow { Label = label, Value = value ?? string.Empty };", code);
        // Accounts, Add an account, Rename Server and Add a server; Remove Server is the destructive action row without a
        // chevron (TvAccountsScreen.kt SettingsActionRow(destructive = true); TVAccountsSettingsView.swift:139,165-172).
        foreach (var call in new[] { "Add(Row(account.DisplayName, value), ", "Add(Row($\"Add an account on {server.DisplayName}\"), ",
            "Add(Row(\"Rename Server\", server.HostLabel), ", "var addServer = Row(\"Add a server\");" })
            Assert.Contains(call, code);
        Assert.Contains("Add(RemoveRow(\"Remove Server\"), $\"remove/{server.Id}\", () => ConfirmRemove(server));", code);
        Assert.Contains("Style = (Style)Application.Current.Resources[\"SkylineSettingsDestructiveRowStyle\"],", code);
        // The hand-built grid, its value text and the red brush lookup are gone.
        foreach (var key in new[] { "SkylineSettingsValueRowStyle", "SkylineSettingsValueTextStyle", "SkylineSettingsDestructive\"" })
            Assert.DoesNotContain(key, code);
        Assert.DoesNotContain("ColumnDefinitions", code);
        // TVAccountsSettingsView.swift:45-55: Add a server 18 pt down, the footer 14 pt below at the rows' text.
        Assert.Contains("addServer.Margin = new Thickness(0, 9, 0, 0);", code);
        Assert.Contains("Margin = new Thickness(12, 7, 12, 0),", code);
        Assert.Equal("{StaticResource SkylineAccountsPaneHeaderStyle}",
            (string?)Page("ServerListPage.xaml").Root!.Descendants(Ui + "Grid").Single(grid => ((string?)grid.Attribute("Style"))?.Contains("PaneHeader", StringComparison.Ordinal) == true).Attribute("Style"));
    }
}
