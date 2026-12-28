using System.Globalization;
using System.Xml.Linq;
using Bale.Core.Playback;
using Bale.Core.Settings;
using Bale.Xbox.Services;
using static Bale.Core.Tests.FilmOpeningTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// Settings › Playback › SDR Brightness (owner's deviation, 2026-11-24): the SDR white of the console tone map, sent as the
/// fork's bale_tonemap_white_nits (wrapper bale.77). Shares the log with the other player tests.
/// </summary>
[Collection("Player seek")]
public sealed class SdrBrightnessTests
{
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly XNamespace Controls = "using:Bale.Xbox.Controls";

    /// <summary>The fork rejects more than 400 and treats 1-79 as 80. The choices are native/bale-core/src/app_storage/device.rs's.</summary>
    [Fact]
    public void TheDebugOverrideStaysInTheForksRange() =>
        Assert.Equal((80, 400), (DebugFfmpegInputTuning.MinimumSdrWhiteNits, DebugFfmpegInputTuning.MaximumSdrWhiteNits));

    [Fact]
    public void PlayerCapturesTheSettingOncePerAttemptAndBothBuildsSendIt()
    {
        var player = Read("PlayerPage.cs.txt");
        var attempt = player[player.IndexOf("private sealed class Attempt", StringComparison.Ordinal)..];
        const string capture = "public int SdrWhiteNits { get; } = StoredSettings.SdrWhiteNits;";
        Assert.Contains(capture, attempt[..attempt.IndexOf("#if DEBUG_SERVER", StringComparison.Ordinal)]);
        Assert.DoesNotContain("StoredSettings.SdrWhiteNits", player.Replace(capture, "", StringComparison.Ordinal));
        var media = Read("PlayerPage.Media.cs.txt");
        Assert.Contains("attempt.Av1Decoder, attempt.Rav1gRemounted, attempt.SdrWhiteNits);", media);
        FilmOpeningQuestion White(FilmOpeningQuestion film) => film with { Attempt = film.Attempt with { SdrWhiteNits = 203 } };
        foreach (var film in new[] { "hevc hdr10 4k", "av1 hdr10 4k" })
        {
            Assert.Equal("203", Option(Open(film: film, change: White), "bale_tonemap_white_nits"));
            Assert.Equal("203", Option(Open(new(), film, White), "bale_tonemap_white_nits"));
            Assert.Equal("150", Option(Open(new(SdrWhiteNits: 150), film, White), "bale_tonemap_white_nits"));
        }
        Assert.DoesNotContain("StoredSettings.SdrWhiteNits", media);
        Assert.DoesNotContain("bale_tonemap_white_nits", media);
        // Release builds set the key too; only the override is debug-only.
    }

    private static XElement Named(XDocument page, string name) =>
        page.Descendants().Single(element => (string?)element.Attribute(Xaml + "Name") == name);

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
