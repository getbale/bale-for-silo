namespace Bale.Core.Tests;

public class SettingsV2WiringTests
{
    // PM-Settings-5 / RT-1: hand off focus before removing the focused dialog.
    [Fact]
    public void BackFromAChoiceReturnsToItsOpeningRowBeforeRemovingTheLayer()
    {
        var choice = Read("SettingsChoiceV2");
        InOrder(choice, "var origin = _modalReturnV2;", "FocusTarget(origin);", "Root.Children.Remove(layer);");

        var page = Read("SettingsPage.cs");
        InOrder(page, "if (CloseModalV2())", "_sheetRow = null;", "if (UsingSettingsV2) return BackV2();");
    }

    // PM-Settings-5 / RT-1: the swatch picker leaves the opening row attached.
    [Fact]
    public void AccentKeepsThePaneAttachedAndRestoresItsOpeningRow()
    {
        var accent = Read("SettingsAccentV2");
        Assert.DoesNotContain("scroll.Content =", accent);
        InOrder(accent, "host.Children.Add(panel);", "FocusTarget(_swatchesV2[selected]);", "scroll.Opacity = 0;");
        InOrder(accent, "scroll.Opacity = 1;", "FocusTarget(origin);", "_contentV2?.Children.Remove(panel);");
        InOrder(accent, "CloseCustomAccentV2();", "SaveAccentV2(color);");
        InOrder(accent, "ProfileAccent.Save(value);", "CloseAccentV2();", "RefreshRowsV2();");
    }

    [Fact]
    public void SettingsV2UsesAnOpaqueFullPageBackground()
    {
        Assert.DoesNotContain("Background = BrushV2(LayoutColors.PageBackground)", Read("SettingsLayoutV2"));
        Assert.Contains("Root.Background = LayoutV2.Enabled ? BrushV2(LayoutColors.PageBackground) : null;", Read("SettingsRowsV2"));
        InOrder(Read("SettingsPageFrame"), "incoming.Child = e.Content as UIElement;",
            "if (LayoutV2.Enabled && e.Content is SettingsPage)", "FinishTransition();", "_ = PrepareFadeAsync(");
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
