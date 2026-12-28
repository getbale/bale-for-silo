using System.Globalization;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using static Bale.Core.Tests.XboxSource;

namespace Bale.Core.Tests;

/// <summary>
/// The player's page and the player in Rust, held to the same samples (native/bale-app/tests/data/player.json, whose Rust side is
/// src/player_host/tests.rs), and what the page does with its elements.
/// </summary>
[Collection(nameof(DebugStartBudget))]
public sealed class PlayerHostTests
{
    private static readonly JsonObject Samples =
        JsonNode.Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "AppData", "player.json")))!.AsObject();

    private static void SaysAs(string sample, byte[] said) => SaysAs(Samples[sample], said);

    private static void SaysAs(JsonNode? sample, byte[] said)
    {
        var node = JsonNode.Parse(said);
        Assert.True(JsonNode.DeepEquals(sample, node), node!.ToJsonString());
    }

    // ---- What the player asks

    private static string[] Labels(string source) => [.. Regex.Matches(source, "case \"(\\w+)\":").Select(label => label.Groups[1].Value)];

    [Fact]
    public void ThePageCarriesOutEverythingThePlayerAsks()
    {
        var asked = Samples["asks"]!.AsArray().Select(ask => ask!["ask"]!.GetValue<string>()).ToArray();
        var release = Labels(Method(Read("PlayerPage.Host.cs"), "int IPlayerPage.Carry("));
        var debug = Labels(Method(Read("PlayerPage.Debug.cs"), "private int DebugCarry("));
        Assert.Empty(release.Intersect(debug));
        Assert.Equal(asked.Order(), release.Concat(debug).Order());
    }

    /// <summary>The members of an ask that are read are ones it has.</summary>
    [Fact]
    public void ThePageReadsWhatAnAskHas()
    {
        var source = Read("PlayerPage.Host.cs") + Read("PlayerPage.Debug.cs");
        foreach (var ask in Samples["asks"]!.AsArray().Select(ask => ask!.AsObject()))
        {
            var name = ask["ask"]!.GetValue<string>();
            var line = source.Split('\n').Single(line => line.Contains($"case \"{name}\":", StringComparison.Ordinal));
            foreach (Match read in Regex.Matches(line, "ask(?:, |\\.GetProperty\\()\"(\\w+)\"")) Assert.True(ask.ContainsKey(read.Groups[1].Value), line);
            if (line.Contains("Film(ask)", StringComparison.Ordinal)) Assert.True(ask.ContainsKey("film"), line);
        }
        var match = Method(source, "private Task<bool> MatchDisplayAsync(");
        foreach (var (member, _) in Samples["asks"]!.AsArray().Single(ask => ask!["ask"]!.GetValue<string>() == "match_display")!.AsObject())
            if (member != "ask") Assert.Contains($"\"{member}\"", match);
    }

    [Fact]
    public void AQuestionGetsItsAnswerWhateverHappens()
    {
        var host = Read("PlayerPage.Host.cs");
        foreach (var question in new[] { "free_memory", "enable_hdr", "match_display", "restore_display" })
            Assert.Contains($"case \"{question}\": Answer(number, what, ", host);
        InOrder(Method(host, "private async void Answer("), "try { json = PlayerAnswer.Is(await answer); }", "catch (Exception ex)",
            "json = PlayerAnswer.Failed(ex.HResult);", "_player?.Answer(number, json);");
        InOrder(Method(Read("PlayerPage.Debug.cs"), "private async Task ProbeFileAsync("), "_player?.DebugProbed(number, ",
            "catch (DebugPlayUrlException ex) { _player?.DebugRefused(number, ex.Message); }",
            "catch (Exception ex) { _player?.Answer(number, PlayerAnswer.Failed(ex.HResult)); }");
    }

    // ---- What the page says

    [Fact]
    public void TheAnswersAreTheOnesThePlayerReads()
    {
        var answers = Samples["answers"]!.AsArray();
        byte[][] said = [PlayerAnswer.Done, PlayerAnswer.Is(true), PlayerAnswer.Is(false), PlayerAnswer.Failed(unchecked((int)0x80004005))];
        Assert.Equal(answers.Count, said.Length);
        foreach (var (answer, sample) in said.Zip(answers)) SaysAs(sample, answer);
        Assert.Equal([0, 1, 2], new[] { PlayerLayer.Failed, PlayerLayer.NoRoom, PlayerLayer.Open }.Select(layer => (int)layer));
    }

    [Fact]
    public void AVisitOpensWithTheRegionsClock() => SaysAs("opening", PlayerAnswer.Opening(CultureInfo.InvariantCulture));

    [Fact]
    public void AFileOfTheDebugServerIsReadWhole()
    {
        var plan = new PlaybackPlan { Delivery = "original_http" };
        SaysAs("debug_file", PlayerDebugAnswer.File("debug-file", 12.5, plan, 2, 2160));
        SaysAs("debug_probed", PlayerDebugAnswer.Probed(plan, "av1 3840x2160"));
    }

    [Fact]
    public void TheDebugServersSwitchesAreReadWhole()
    {
        var sample = Samples["debug_settings"]!.AsObject();
        try
        {
            DebugStartBudget.TrySetBudget("5");
            DebugDisplayMatch.TrySet("on");
            DebugFfmpegPlayback.TrySet("direct");
            DebugPlaybackDelivery.TrySet("hls");
            DebugNetworkLimits.TrySet("off");
            DebugAv1ClaimSwitch.TrySet("1080");
            DebugAv1DecoderSwitch.TrySet("dav1d");
            DebugRav1gTuning.TrySet("perf", "on");
            DebugHdrPlayback.TrySet("pretend");
            DebugFrameLogSwitch.TrySet("on");
            DebugOutputDepthSwitch.TrySet("source");
            var said = JsonNode.Parse(DebugPlayerSettings.Write(new(Prefetch: 4, OpenAt: DebugOpenAt.Exact), (4096, "version 1 ready"),
                "the device was lost"))!.AsObject();
            // Rust leaves "ffmpeg off" and "direct" as two switches, where C# has one word.
            Assert.False(said["claims"]!["is_ffmpeg_off"]!.GetValue<bool>());
            DebugFfmpegPlayback.TrySet("off");
            var off = JsonNode.Parse(DebugPlayerSettings.Write(new(), null, null))!.AsObject();
            Assert.True(off["claims"]!["is_ffmpeg_off"]!.GetValue<bool>());
            Assert.False(off["forces_ffmpeg"]!.GetValue<bool>());
            Assert.False(off.ContainsKey("packets") || off.ContainsKey("rav1g_trouble"));
            said["claims"]!["is_ffmpeg_off"] = true;

            Assert.Equal(sample.Select(member => member.Key).Order(), said.Select(member => member.Key).Order());
            foreach (var (name, value) in sample)
            {
                // The overrides that the sample leaves out are DebugFfmpegInputTuningTests'.
                if (name != "overrides") Assert.True(JsonNode.DeepEquals(value, said[name]), $"{name}: {said[name]!.ToJsonString()}");
                else foreach (var (member, set) in value!.AsObject())
                    Assert.True(JsonNode.DeepEquals(set, said[name]![member]), $"{member}: {said[name]![member]?.ToJsonString()}");
            }
        }
        finally
        {
            DebugStartBudget.TrySetBudget("default");
            DebugDisplayMatch.TrySet("off");
            DebugFfmpegPlayback.TrySet("policy");
            DebugPlaybackDelivery.TrySet("auto");
            DebugNetworkLimits.TrySet("default");
            DebugAv1ClaimSwitch.TrySet("2160");
            DebugAv1DecoderSwitch.TrySet("rav1g");
            DebugRav1gTuning.TrySet("perf", "default");
            DebugHdrPlayback.TrySet("off");
            DebugFrameLogSwitch.TrySet("off");
            DebugOutputDepthSwitch.TrySet("display");
        }
    }

    // ---- The elements

    /// <summary>Playback goes on without controls, and the error doesn't need them.</summary>
    [Fact]
    public void ALayerThatDoesntOpenLeavesTheFilmAlone()
    {
        var layers = Read("PlayerPage.Layers.cs");
        var open = Method(layers, "private PlayerLayer OpenLayer()");
        InOrder(open, "TakeLayerDown();", "return PlayerLayer.NoRoom;", "RustUi.OpenPlayer(", "if (_layer is null)", "TakeLayerDown();",
            "return PlayerLayer.Failed;", "ElementCompositionPreview.SetElementChildVisual(host, _controlsVisual);", "return PlayerLayer.Open;");
        // The one thing it is asked for is its number.
        Assert.Equal(["Id"], Regex.Matches(open, "player\\.(\\w+)").Select(use => use.Groups[1].Value));
        Assert.DoesNotContain("_layer", Method(layers, "private void OpenError()"));
    }

    /// <summary>The page has nothing but the film and the subtitles; the controls' element comes over both.</summary>
    [Fact]
    public void TheControlsAreDrawnOverTheFilmAndItsSubtitles()
    {
        var layers = Read("PlayerPage.Layers.cs");
        var make = Method(layers, "private RustGridHost MakeControls(Panel parent)");
        Assert.Contains("parent.Children.Add(host);", make);
        Assert.Contains("Visibility = Visibility.Collapsed,", make);
        Assert.Contains("IsTabStop = false,", make);
        Assert.Contains("VideoHost.Parent is not Panel parent", layers);
        // The error is over the subtitles, and under the controls that came later.
        Assert.Contains("parent.Children.Insert(parent.Children.IndexOf(SubtitleLayer) + 1, host);", Method(layers, "private void OpenError()"));
    }

    /// <summary>The shelf and the pills go by the key, the controls by what the device sent.</summary>
    [Fact]
    public void AKeyOfTheElementGoesToTheControlsWithBothItsNames() =>
        InOrder(Method(Read("PlayerPage.Layers.cs"), "private void ControlsKey("),
            "_player?.KeyInLayer((int)e.Key, (int)e.OriginalKey, isDown, isFirst) == true;", "if (isTaken) e.Handled = true;");

    // ---- The visit

    [Fact]
    public void ThePlayerHearsThatThePageCameAndWent()
    {
        var page = Read("PlayerPage.xaml.cs");
        Assert.Contains("Unloaded += (_, _) => _player?.Left();", page);
        InOrder(Method(page, "private void OnLoaded("), "if (_isLeft || _player is not { } player) return;", "FocusRetry.Until(this,", "player.Loaded();");
        Assert.Contains("private void OnResuming(object? sender, object e) => _player?.Resume(PagesWindow.IsAway);", page);
    }

    /// <summary>Windows waits until the film has closed, and never when there is nothing to wait for.</summary>
    [Fact]
    public void ASuspendIsFinishedOnce()
    {
        var page = Read("PlayerPage.xaml.cs");
        InOrder(Method(page, "private void OnSuspending("), "e.SuspendingOperation.GetDeferral();", "Log.Info(\"player: suspending\");",
            "_suspends.Enqueue(deferral);", "if (_player?.Suspend() != true) FinishSuspends();");
        Assert.Contains("while (_suspends.TryDequeue(out var deferral)) deferral.Complete();", page);
        // A player that broke says that it is over, and nobody waits for it either.
        InOrder(Method(Read("PlayerPage.Host.cs"), "private void Over()"), "FinishSuspends();", "End(ref _gcLatency);", "End(ref _resources);");
    }

    /// <summary>No line of the page's holds what an exception says.</summary>
    [Fact]
    public void AFailureIsATypeAndACode()
    {
        var page = Read("PlayerPage.xaml.cs") + Read("PlayerPage.Host.cs") + Read("PlayerPage.Layers.cs");
        Assert.DoesNotContain(".Message", page);
        Assert.Contains("Log.Info($\"player: {operation} type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}\");", page);
    }
}
