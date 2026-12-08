using System.Text.RegularExpressions;
using System.Xml.Linq;
using Bale.Core.Settings;

namespace Bale.Core.Tests;

/// <summary>
/// Settings' rail selection and focus scrolling (TvSettingsScreen.kt SettingsRail / SettingsDetailPane,
/// TvSettingsPickerSheet). The Xbox app compiles only on Windows, so the XAML and its wiring are pinned by source here;
/// the pivot itself is SettingsFocusScrollTests, the theme's rail rows SettingsChromeTests.
/// </summary>
public class SettingsNavigationWiringTests
{
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";

    private static string Read(string name) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, name)).ReplaceLineEndings("\n");

    private static XElement Named(XContainer document, string name) =>
        document.Descendants().Single(element => element.Attribute(Xaml + "Name")?.Value == name);

    private static string Section(string text, string from, string to)
    {
        var start = text.IndexOf(from, StringComparison.Ordinal);
        Assert.True(start >= 0, from);
        var end = text.IndexOf(to, start, StringComparison.Ordinal);
        Assert.True(end > start, to);
        return text[start..end];
    }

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

    [Fact]
    public void ThePickerSheetOpensOnTheCheckedRowAndFollowsFocus()
    {
        var sheet = XDocument.Parse(Read("SettingsPickerSheet.xaml"));
        Assert.Equal("Scroller", Named(sheet, "Options").Parent!.Attribute(Xaml + "Name")?.Value);
        var row = sheet.Descendants(Ui + "DataTemplate").Single().Element(Ui + "Button")!;
        Assert.Equal("OnOptionFocus", row.Attribute("GotFocus")?.Value);

        var code = Read("SettingsPickerSheet.cs.txt");
        Assert.Contains("SettingsScroll.OwnBringIntoView(Options);", Section(code, "public SettingsPickerSheet()", "public bool IsOpen"));
        // TvSettingsPickerSheet: scrollToItem(selected) before the first focus, so the first reveal after Show jumps.
        InOrder(Section(code, "public void Show(", "public void Hide()"), "Options.ItemsSource = _options;",
            "Scroller.ChangeView(null, 0, null, disableAnimation: true);", "_opening = true;", "FocusRow(_focusIndex, FocusState.Programmatic)");
        // Every later focus (Move's Up/Down) glides; a row reveals only while it keeps focus.
        InOrder(Section(code, "private void OnOptionFocus(", "private void OnOptionClick("), "_focusIndex = view.Index;", "var animate = !_opening;",
            "_opening = false;", "!ReferenceEquals(_options.ElementAtOrDefault(_focusIndex), view)", "SettingsScroll.Reveal(Scroller, Options, row, animate)");
        Assert.Contains("FocusRow(Math.Clamp(_focusIndex + step, 0, _options.Count - 1), FocusState.Keyboard);", code);
    }
}
