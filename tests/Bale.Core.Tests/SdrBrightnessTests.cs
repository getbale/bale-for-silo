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
    private const string WhiteLog = "player: tone map SDR white";
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly XNamespace Controls = "using:Bale.Xbox.Controls";

    /// <summary>HDR10 HEVC on a known SDR display: the stage route (bale_tonemap=1).</summary>
    private static PlaybackRouteDecision ToneMap() => new(true, false, "hevc", "eac3", 0, 3840, 2160, ConsoleToneMap: true);

    private static PlaybackRouteDecision Plain(string codec = "hevc", bool software = false) =>
        new(true, software, codec, "eac3", 0, 3840, 2160);

    private static Rav1gRouteDecision Rav1g(bool toneMap) => toneMap
        ? new(true, 200, 1920, 1080, true, new Av1SourceFacts(10, 9, 16, 9, null))
        : new(true, 200, null, null, false, new Av1SourceFacts(10, 1, 1, 1, null));

    private static string? White(FFmpegInteropX.MediaSourceConfig config) =>
        config.FFmpegOptions.GetValueOrDefault("bale_tonemap_white_nits") as string;

    private static string[] WhiteLines(int start) =>
        Log.Messages.Skip(start).Where(line => line.StartsWith(WhiteLog, StringComparison.Ordinal)).ToArray();

    [Fact]
    public void ChoicesAreDefaultThenDimmerToBrighterInsideTheForkRange()
    {
        Assert.Equal(100, SdrBrightness.DefaultNits);
        Assert.Equal(new[] { 100, 80, 120, 150, 200, 250, 300 }, SdrBrightness.Choices);
        Assert.Equal((80, 400), (SdrBrightness.MinimumNits, SdrBrightness.MaximumNits));
        Assert.All(SdrBrightness.Choices, nits => Assert.InRange(nits, SdrBrightness.MinimumNits, SdrBrightness.MaximumNits));
        Assert.Equal(SdrBrightness.Choices.Count, SdrBrightness.Choices.Distinct().Count());
        // The memory-only debug override keeps its own copy of the fork's range (that file never names Settings).
        Assert.Equal(SdrBrightness.MinimumNits, DebugFfmpegInputTuning.MinimumSdrWhiteNits);
        Assert.Equal(SdrBrightness.MaximumNits, DebugFfmpegInputTuning.MaximumSdrWhiteNits);
    }

    [Theory]
    [InlineData(null, 100)]
    [InlineData(100, 100)]
    [InlineData(80, 80)]
    [InlineData(150, 150)]
    [InlineData(300, 300)]
    [InlineData(175, 100)]
    [InlineData(79, 100)]
    [InlineData(400, 100)]
    [InlineData(0, 100)]
    [InlineData(-150, 100)]
    public void StoredValuesOutsideTheChoicesReadAsDefault(int? stored, int expected) =>
        Assert.Equal(expected, SdrBrightness.FromStored(stored));

    /// <summary>How it is stored: native/bale-core/src/app_storage/tests/device.rs.</summary>
    [Fact]
    public void TheStoredWhiteIsOneOfTheChoicesAndDefaultAgainForAnyOther()
    {
        foreach (var nits in SdrBrightness.Choices.Reverse())
        {
            StoredSettings.SdrWhiteNits = nits;
            Assert.Equal(nits, StoredSettings.SdrWhiteNits);
        }
        StoredSettings.SdrWhiteNits = 175;
        Assert.Equal(SdrBrightness.DefaultNits, StoredSettings.SdrWhiteNits);
    }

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

    [Fact]
    public void AChosenIdIsStoredAsItsChoice()
    {
        // A chosen id is stored as its choice; anything else reads as Default.
        Assert.Equal(250, SdrBrightness.FromId("250"));
        Assert.Equal(80, SdrBrightness.FromId(SdrBrightness.Id(80)));
        foreach (var id in new[] { null, "", "999", "-80", "1e2", "profile" }) Assert.Equal(SdrBrightness.DefaultNits, SdrBrightness.FromId(id));
    }

    private static XElement Named(XDocument page, string name) =>
        page.Descendants().Single(element => (string?)element.Attribute(Xaml + "Name") == name);

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
