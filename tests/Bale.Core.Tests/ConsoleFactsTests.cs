using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization.Metadata;
using Bale.Core.Connection;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Core.Settings;
using static Bale.Core.Tests.XboxSource;

namespace Bale.Core.Tests;

/// <summary>
/// What the player's page reads of the console, against the answers Rust gives (native/bale-native/tests/data/console.json, whose Rust
/// side is console/tests/mod.rs), and when the app asks for it.
/// </summary>
public sealed class ConsoleFactsTests
{
    private static readonly JsonObject Samples =
        JsonNode.Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "AppData", "console.json")))!.AsObject();

    private static T? Answer<T>(string ask, JsonTypeInfo<T> type) => Samples[ask] is { } sample ? sample.Deserialize(type) : default;

    // ---- The answers

    [Fact]
    public void AStartsClaimsArriveWhole()
    {
        var claims = Answer("claims", ConsoleAnswer.Claims)!;
        Assert.True(claims is { Rav1g: true, SoftwareVideo: true });
        Assert.Equal(Samples["claims"]!["capabilities"]!["video_decode"]!.AsArray().Count, claims.Capabilities.VideoDecode.Count);
        Assert.Contains(claims.Capabilities.VideoDecode, decode =>
            decode is { Codec: "av1", DecoderName: "rav1g", MaxHeight: 2160, MaxBitrateKbps: 40_000 });
        // Nothing of them gets lost on the way: written again, they are what they were.
        var again = JsonSerializer.SerializeToNode(claims, ConsoleAnswer.Claims);
        Assert.True(JsonNode.DeepEquals(Samples["claims"], again), again!.ToJsonString());
    }

    /// <summary>The same claims, made of the C# side's own entries (docs/software-decode.md).</summary>
    [Fact]
    public void AStartsClaimsAreTheOnesTheOtherQuestionsGive()
    {
        var claims = Answer("claims", ConsoleAnswer.Claims)!.Capabilities;
        var made = ConsoleEvidence.ForHardware(Answer("decoders", ConsoleAnswer.Decoders), rav1g: true);
        Assert.Equal(made.VideoCodecs, claims.VideoCodecs);
        Assert.Equal(made.VideoDecode.Select(decode => (decode.Codec, decode.DecoderName, decode.MaxWidth, decode.MaxHeight, decode.MaxBitrateKbps)),
            claims.VideoDecode.Select(decode => (decode.Codec, decode.DecoderName, decode.MaxWidth, decode.MaxHeight, decode.MaxBitrateKbps)));
    }

    [Fact]
    public void WhatTheConsoleIsAndDoesIsRead()
    {
        Assert.Equal(new HardwareDecodeLimits(H264: new(3840, 2160), HevcMain10: new(3840, 2160)), Answer("decoders", ConsoleAnswer.Decoders));
        Assert.True(Answer("software_video", ConsoleAnswer.YesOrNo));
        Assert.False(Answer("is_rav1g_warm", ConsoleAnswer.YesOrNo));
        Assert.Null(Answer("warm_rav1g", ConsoleAnswer.Text));
        Assert.StartsWith("GPU (D3D11", Answer("decoders_text", ConsoleAnswer.Text));
        Assert.Equal(new ConsoleRav1g(true, true, "rav1g.dll usable (interface 4)"), Answer("rav1g", ConsoleAnswer.Rav1g));
        Assert.Equal(new ConsoleStage(true, true, true, true, true), Answer("stage", ConsoleAnswer.Stage));
        Assert.Equal(0, Answer("sound_output", ConsoleAnswer.Number));
        Assert.Equal(new ClientIdentity("0123456789abcdef0123456789abcdef", "Den", "xbox", "Bale", "0.2.9058", "9058", "sideload", "tv", "Xbox Series X"),
            Answer("identity", ConsoleAnswer.Identity));
    }

    /// <summary>The player's subtitles take these (SubtitleAppearanceTests).</summary>
    [Fact]
    public void TheConsolesCaptionsAreRead()
    {
        Assert.Equal(new SystemCaptionStyle("#ffff00", 75, 1.5, SystemCaptionFont.ProportionalWithoutSerifs, SystemCaptionEdge.Uniform, BackgroundOpacity: 0),
            Answer("caption_style", ConsoleAnswer.CaptionStyle));
        Assert.Null(JsonSerializer.Deserialize("null", ConsoleAnswer.CaptionStyle));
    }

    /// <summary>system_captions.rs's names.</summary>
    [Fact]
    public void EveryFontAndEdgeHasRustsName()
    {
        string[] fonts = ["default", "monospaced_with_serifs", "proportional_with_serifs", "monospaced_without_serifs",
            "proportional_without_serifs", "casual", "cursive", "small_capitals"];
        string[] edges = ["default", "none", "raised", "depressed", "uniform", "drop_shadow"];
        SystemCaptionStyle Read(string font, string edge)
        {
            var style = Samples["caption_style"]!.DeepClone();
            (style["font"], style["edge"]) = (font, edge);
            return style.Deserialize(ConsoleAnswer.CaptionStyle)!;
        }
        Assert.Equal(Enum.GetValues<SystemCaptionFont>(), fonts.Select(font => Read(font, "none").Font));
        Assert.Equal(Enum.GetValues<SystemCaptionEdge>(), edges.Select(edge => Read("default", edge).Edge));
    }

    [Fact]
    public void WhatTheDisplayIsNowIsRead()
    {
        var hdr = Answer("display_hdr", ConsoleAnswer.DisplayHdr)!;
        Assert.Equal(("exact", false), (hdr.Evidence, ConsoleToneMapPolicy.HasHdrOutput(hdr.Hdr)));
        Assert.Equal(new ConsoleDisplaySize(1920, 1080), Answer("display_size", ConsoleAnswer.DisplaySize));
        Assert.Equal(24, Answer("display_bits_per_pixel", ConsoleAnswer.Number));
        Assert.Equal("1920x1080@59.94Hz · SDR", Answer("display_mode_text", ConsoleAnswer.Text));
        var match = Answer("display_match", ConsoleAnswer.DisplayMatch)!;
        Assert.Equal(1080, match.DisplayMaxHeight);
        Assert.Empty(match.VideoDecode);
    }

    /// <summary>What can't be read is null in Rust's answer.</summary>
    [Fact]
    public void NothingKnownIsNull()
    {
        Assert.Null(JsonSerializer.Deserialize("null", ConsoleAnswer.Decoders));
        Assert.Null(JsonSerializer.Deserialize("null", ConsoleAnswer.Number));
        Assert.Null(JsonSerializer.Deserialize("null", ConsoleAnswer.DisplaySize));
    }

    [Fact]
    public void EverySampleIsReadHere()
    {
        var source = Read("Services/DebugServer.Memory.cs") + Read("Services/DebugServer.cs") + Read("Services/DebugServer.Capabilities.cs")
            + string.Concat(new[] { "DeviceIdentity", "Rav1gLibrary", "ConsoleToneMapRuntime", "DolbyOutputProbe", "HardwareDecodeProbe", "DisplayHdrOutput.Reading", "SystemCaptions" }
                .Select(name => Read($"Services/{name}.cs")));
        foreach (var (name, _) in Samples)
            if (name is not ("claims" or "display_match")) Assert.Contains($"ConsoleFacts.Read(\"{name}\", ConsoleAnswer.", source);
        Assert.Contains("ConsoleFacts.Read(ConsoleAnswer.ClaimsQuestion(rav1g, hardwareOnlyAbove1080p), ConsoleAnswer.Claims)", Read("Services/PlaybackClaims.cs"));
        Assert.Contains("ConsoleAnswer.DisplayMatch", Method(Read("Services/ConsoleFacts.cs"), "private static void OnDisplayMatch("));
    }

    [Fact]
    public void AQuestionSaysWhatItIsAbout()
    {
        Assert.Equal("""{"ask":"stage"}""", Encoding.UTF8.GetString(ConsoleAnswer.Question("stage")));
        Assert.Equal("""{"ask":"claims","rav1g":true,"hardware_only_above_1080p":false}""", Encoding.UTF8.GetString(ConsoleAnswer.ClaimsQuestion(true, false)));
    }

    // ---- When the app asks

    /// <summary>Nothing at the start waits: the first call is before the window, and what is looked at begins once it is shown.</summary>
    [Fact]
    public void TheConsoleIsLookedAtOnceTheWindowIsShown()
    {
        var app = Read("App.xaml.cs");
        InOrder(app, "ConsoleFacts.Begin();", "PagesWindow.Start();", "Window.Current.Activate();", "ConsoleFacts.Launched();");
        // Home is at rest when no key was pressed for a while, wherever the press went.
        InOrder(app, "UiCollection.NoteInput();", "PagesWindow.NotePress();");
        InOrder(Method(Read("Services/PagesWindow.Focus.cs"), "internal static void NotePress()"), "if (_isOpen)", "bale_app_window_pressed();");
    }

    /// <summary>A DLL of another build is asked nothing.</summary>
    [Fact]
    public void AnotherInterfaceIsLeftAlone()
    {
        var facts = Read("Services/ConsoleFacts.cs");
        InOrder(Method(facts, "internal static void Begin()"), "bale_ui_abi_version() != RustUi.ExpectedAbi) return;", "bale_console_begin(", "_hasBegun = true;");
        foreach (var call in new[] { "bale_console_launched()", "bale_console_wait(", "bale_console_read_sound_output()" })
            Assert.Contains($"if (_hasBegun) {call}", facts);
        Assert.Contains("!_hasBegun || bale_console_is_known(", facts);
    }

    /// <summary>The order that console/system/windows.rs's <c>HostCalls</c> has.</summary>
    [Fact]
    public void TheCallsAreInRustsOrder() => InOrder(Read("Services/ConsoleFacts.cs"), "[StructLayout(LayoutKind.Sequential)]", " Log;", " FilmRuns;", " Av1;", " DisplayMatch;");

    /// <summary>The claims wait off the UI thread, and only while something is still looked at.</summary>
    [Fact]
    public void AStartWaitsForTheDecodersOffTheUiThread()
    {
        var claims = Read("Services/PlaybackClaims.cs");
        InOrder(claims, "if (!ConsoleFacts.IsKnown(rav1g)) await Task.Run(() => ConsoleFacts.Wait(rav1g));", "ConsoleFacts.Read(");
        Assert.Contains("Limits => Task.Run(() =>\n    {\n        ConsoleFacts.Wait(rav1g: false);", Read("Services/HardwareDecodeProbe.cs"));
    }

    [Fact]
    public void OnlyTheDebugServersSwitchesAreItsOwn()
    {
        var release = Rav1gReleaseTests.Release("xbox-src/Services/ConsoleFacts.cs");
        Assert.DoesNotContain("OnAv1", release);
        Assert.DoesNotContain("Debug", release);
        Assert.Contains("calls.Av1 = &OnAv1;", Read("Services/ConsoleFacts.cs"));
        // av1-decoder rav1g warms it at once.
        Assert.Contains("if (DebugAv1DecoderSwitch.Mode == \"rav1g\") _ = ConsoleFacts.Read(\"warm_rav1g\", ConsoleAnswer.Text);", Read("Services/DebugServer.cs"));
    }

    [Fact]
    public void AFailureIsACodeAndNoText()
    {
        var facts = Read("Services/ConsoleFacts.cs");
        Assert.DoesNotContain(".Message", facts);
        Assert.Contains("Marshal.ThrowExceptionForHR(bale_console_read(", facts);
    }
}
