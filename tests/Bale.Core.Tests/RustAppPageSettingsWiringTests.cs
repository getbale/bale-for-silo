namespace Bale.Core.Tests;

/// <summary>
/// What the app does for Settings (native/bale-app's settings_page, which has the tests of the page itself). RustAppPage
/// compiles only on Windows, so it is pinned by source here.
/// </summary>
public class RustAppPageSettingsWiringTests
{
    private static readonly string Page = Read("RustAppPage.Settings.cs");

    /// <summary>host.rs's requests that only Settings makes.</summary>
    [Theory]
    [InlineData("accounts")]
    [InlineData("switch_profile")]
    [InlineData("home_sections")]
    [InlineData("sign_out")]
    [InlineData("link_code")]
    [InlineData("read_account")]
    [InlineData("read_connection")]
    [InlineData("test_speed")]
    [InlineData("reset_learned_limit")]
    public void EveryRequestIsAnswered(string request) => Assert.Contains($"case \"{request}\"", Page);

    /// <summary>host.rs's <c>Setting</c>, and where each is kept.</summary>
    [Theory]
    [InlineData("buffering_quality_mode", "client.Settings.RememberBufferingQuality(mode)")]
    [InlineData("opens_last_profile", "AppSettings.OpenProfileAutomatically = isOn;")]
    [InlineData("audiobooks", "TopMenuSettings.SetShowAudiobooks(client, profile, isOn)")]
    [InlineData("uses_xbox_captions", "client.SubtitleSettings.SetMatchDevice(isOn)")]
    [InlineData("hardware_decoding", "AppSettings.HardwareDecodingMode = HardwareDecoding.FromStored(value);")]
    [InlineData("sdr_white_nits", "AppSettings.SdrWhiteNits = SdrBrightness.FromId(value)")]
    [InlineData("accent", "ProfileAccent.Save(value)")]
    public void EverySettingOfThisXboxIsKept(string setting, string kept)
    {
        var save = Section(Page, "private static void SaveSetting(", "private static string OnOff(");
        var from = save[save.IndexOf($"case \"{setting}\":", StringComparison.Ordinal)..];
        Assert.Contains(kept, from[..from.IndexOf("break;", StringComparison.Ordinal)]);
    }

    /// <summary>A choice of decoder counts for the next version that is picked, and one of the launch ends the offer.</summary>
    [Fact]
    public void AKeptSettingCountsAtOnce()
    {
        InOrder(Page, "AppSettings.HardwareDecodingMode = ", "PlaybackClaims.RefreshVersionMatch();");
        InOrder(Page, "AppSettings.OpenProfileAutomatically = isOn;", "AppSettings.ProfileRememberOfferAnswered = true;");
    }

    /// <summary>A crossfade would show the page it covers through it.</summary>
    [Fact]
    public void SettingsComesOnScreenAtOnce()
    {
        InOrder(Read("Services/PageFrame.xaml.cs"), "incoming.Child = e.Content as UIElement;",
            "if (e.Parameter is RustAppEntry { CoversPage: true })", "FinishTransition();", "_ = PrepareFadeAsync(");
        Assert.Contains("{ Kind = SettingsKind, CoversPage = true };", Read("Views/RustAppEntry.cs"));
    }

    [Fact]
    public void AViewerWhoLeftIsAskedAndToldNothing()
    {
        InOrder(Section(Page, "private void OnSettingsRequest(", "// ---- What this Xbox keeps"),
            "if (!entry.IsCurrent(Session.Client)) return;", "switch (");
        InOrder(Section(Read("RustAppPage.Account.cs"), "private async void OnSignOutRequested(", "private async Task ReadAccountAsync("),
            "if (_signingOut || _entry is not { } entry || !entry.IsCurrent(Session.Client)) return;", "_signingOut = true;",
            "await Session.SignOutAsync(removeServer);", "Session.Client is not null) return;", "MainPage.TryOpenSaved(Frame)",
            "Frame.Navigate(typeof(MainPage));", "Frame.BackStack.Clear();");
    }

    private static string Read(string name) =>
        File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", name)).ReplaceLineEndings("\n");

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
}
