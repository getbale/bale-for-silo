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
/// What the debug server reads of this console, against the answers Rust gives (native/bale-native/tests/data/console.json, whose Rust
/// side is console/tests/mod.rs), and when the app asks for it.
/// </summary>
public sealed class ConsoleFactsTests
{
    private static readonly JsonObject Samples =
        JsonNode.Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "AppData", "console.json")))!.AsObject();

    private static T? Answer<T>(string ask, JsonTypeInfo<T> type) => Samples[ask] is { } sample ? sample.Deserialize(type) : default;

    [Fact]
    public void WhatTheConsoleIsAndDoesIsRead()
    {
        Assert.True(Answer("software_video", ConsoleAnswer.YesOrNo));
        Assert.False(Answer("is_rav1g_warm", ConsoleAnswer.YesOrNo));
        Assert.Null(Answer("warm_rav1g", ConsoleAnswer.Text));
        Assert.StartsWith("GPU (D3D11", Answer("decoders_text", ConsoleAnswer.Text));
        Assert.Equal(new ConsoleRav1g(true, true, "rav1g.dll usable (interface 4)"), Answer("rav1g", ConsoleAnswer.Rav1g));
        Assert.Equal(new ClientIdentity("0123456789abcdef0123456789abcdef", "Den", "xbox", "Bale", "0.2.9058", "9058", "sideload", "tv", "Xbox Series X"),
            Answer("identity", ConsoleAnswer.Identity));
    }

    [Fact]
    public void WhatTheDisplayIsNowIsRead()
    {
        var hdr = Answer("display_hdr", ConsoleAnswer.DisplayHdr)!;
        Assert.Equal("exact", hdr.Evidence);
        Assert.False(hdr.Hdr.Hdr10 || hdr.Hdr.Hdr10Plus || hdr.Hdr.Hlg || hdr.Hdr.DolbyVisionProfiles.Count > 0);
        Assert.Equal("1920x1080@59.94Hz · SDR", Answer("display_mode_text", ConsoleAnswer.Text));
        var match = Answer("display_match", ConsoleAnswer.DisplayMatch)!;
        Assert.Equal(1080, match.DisplayMaxHeight);
        Assert.Empty(match.VideoDecode);
    }

    [Fact]
    public void EverySampleIsReadHere()
    {
        var source = Read("Services/DebugServer.Memory.cs") + Read("Services/DebugServer.cs") + Read("Services/DebugServer.Capabilities.cs")
            + string.Concat(new[] { "DeviceIdentity", "Rav1gLibrary", "DisplayHdrOutput.Reading" }
                .Select(name => Read($"Services/{name}.cs")));
        foreach (var (name, _) in Samples)
            if (name is not "display_match") Assert.Contains($"ConsoleFacts.Read(\"{name}\", ConsoleAnswer.", source);
        Assert.Contains("ConsoleAnswer.DisplayMatch", Method(Read("Services/ConsoleFacts.cs"), "private static void OnDisplayMatch("));
    }

    [Fact]
    public void AQuestionSaysWhatItIsAbout()
    {
        Assert.Equal("""{"ask":"identity"}""", Encoding.UTF8.GetString(ConsoleAnswer.Question("identity")));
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
        Assert.Contains("if (_hasBegun) bale_console_launched();", facts);
    }

    /// <summary>The order that console/system/windows.rs's <c>HostCalls</c> has.</summary>
    [Fact]
    public void TheCallsAreInRustsOrder() => InOrder(Read("Services/ConsoleFacts.cs"), "[StructLayout(LayoutKind.Sequential)]", " Log;", " Av1;", " DisplayMatch;");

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
