namespace Bale.Core.Tests;

public class SettingsV2WiringTests
{
    // PM-Settings-5 / RT-1: Back closes the open choice panel (Rust's) before it leaves anything else.
    [Fact]
    public void BackFromAChoiceClosesThePanelFirst()
    {
        var page = Read("SettingsPage.cs");
        InOrder(page, "public bool OnBack()", "if (CloseRustChoice()) return true;", "return BackV2();");
    }

    // PM-Settings-5 / RT-1: the swatch chooser is Rust's; a choice saves the accent, then the rows are sent again.
    [Fact]
    public void AccentOpensInRustAndSavesThenRefreshes()
    {
        var accent = Read("SettingsAccentV2");
        Assert.Contains("private void ShowAccentV2() => OpenRustAccent();", accent);
        InOrder(accent, "ProfileAccent.Save(value);", "RefreshRowsV2();");
    }

    [Fact]
    public void SettingsV2UsesAnOpaqueFullPageBackground()
    {
        Assert.DoesNotContain("Background =", Read("SettingsLayoutV2"));
        Assert.Contains("Root.Background = new SolidColorBrush(LayoutV2.FromArgb(Bale.Core.Layout.LayoutColors.PageBackground));",
            Read("SettingsPage.cs"));
        InOrder(Read("SettingsPageFrame"), "incoming.Child = e.Content as UIElement;",
            "if (e.Content is SettingsPage)", "FinishTransition();", "_ = PrepareFadeAsync(");
    }

    [Fact]
    public void SpeedTestStatusIsBelowTheActionRow()
    {
        InOrder(Read("SettingsRowsV2"), "ConnectionSpeedButton, OnTestSpeedClick, RowKindV2.Action,",
            "value: () => string.Empty", "AddResult(playback, () => (ConnectionSettings.Testing, Shown(_testing)));",
            "AddResult(playback, () => (result.Text, result.Visibility));");
    }

    private static string Read(string fixture) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, fixture + ".txt"));

    private static void InOrder(string source, params string[] expected)
    {
        foreach (var text in expected)
        {
            int index = source.IndexOf(text, StringComparison.Ordinal);
            Assert.True(index >= 0, $"Expected to find {text}");
            source = source[(index + text.Length)..];
        }
    }
}
