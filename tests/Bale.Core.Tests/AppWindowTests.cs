using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Native;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>
/// What the app and the window that Rust draws in say to each other. The samples are native/bale-app/tests/data's, which its own
/// tests read as well. PagesWindow compiles only on Windows: these read its source.
/// </summary>
public sealed class AppWindowTests
{
    [Fact]
    public void WhatHappensIsToldAsTheWindowReadsIt() => Same(Samples("navigation.json")["events"]!,
        WindowEvent.Start(),
        WindowEvent.PlayReady(4),
        WindowEvent.Played(null),
        WindowEvent.Played(new("series", "episode", 2) { UnresolvedFinishedEpisodeNumber = 7 }),
        WindowEvent.TracksSaved(new("series", Audio: true, Subtitle: false)),
        WindowEvent.PlayerLeft(),
        WindowEvent.NextEpisode(),
        WindowEvent.DebugTitle("film"),
        WindowEvent.DebugPlayer(),
        WindowEvent.DebugHome(),
        WindowEvent.DebugPreview("profiles", json => json.WriteBoolean("opens_pad", true)),
        WindowEvent.DebugPreview("new_profile"),
        WindowEvent.DebugPreview("edit_profile"),
        WindowEvent.DebugPreview("profile_picture"),
        WindowEvent.DebugPreview("accounts"),
        WindowEvent.DebugPreview("change_account"),
        WindowEvent.DebugSignInPreview(SignInSample.Nearby),
        WindowEvent.DebugPreview("requests"),
        WindowEvent.DebugFailAccountChange(),
        WindowEvent.DebugClosePreviews());

    [Fact]
    public void WhatIsAnsweredIsWhatTheWindowReads()
    {
        var samples = Samples("navigation.json");
        Same(samples["answers"]!,
            WindowAnswer.Done(),
            WindowAnswer.Done(false));
        // Without anything, all of it is as it is by default.
        Assert.All(new[] { WindowAnswer.NotDone, WindowAnswer.Done(false) },
            answer => Assert.Equal("{}", Encoding.UTF8.GetString(answer)));
    }

    [Fact]
    public void WhatTheSystemSaysIsAsRustReadsIt() => Same(Samples("window.json")["system"]!,
        SystemEvent.EnteredBackground(1),
        SystemEvent.Suspending(2, TimeSpan.FromSeconds(5)),
        SystemEvent.Resuming(isVisible: false),
        SystemEvent.LeftBackground(),
        SystemEvent.Visible(true),
        SystemEvent.PlayerClosed(1),
        SystemEvent.Collected(1));

    [Fact]
    public void WhetherTheConsolesCaptionsAreFollowedIsAsRustReadsIt() => Same(new JsonArray(Samples("window.json")["matched_captions"]!.DeepClone()),
        WindowAnswer.MatchedCaptions(isKept: false, isOn: true));

    /// <summary>A store that refuses leaves what counted, which the page then shows.</summary>
    [Fact]
    public void WhatCountsIsSaidOfTheConsolesCaptions() => XboxSource.InOrder(
        XboxSource.Method(Read("PagesWindow.Asks.cs"), "private static byte[]? MatchXboxCaptions("), "return null;",
        "var isKept = client.SubtitleSettings.SetMatchDevice(isOn);", "MatchedCaptions(isKept, client.SubtitleSettings.MatchDevice)");

    /// <summary>What Rust knows of the connection replaces all that the player knew, and a start's estimate goes by it.</summary>
    [Fact]
    public void ThePlayerGoesByWhatRustKnowsOfTheConnection()
    {
        var known = Samples("window.json")["asks"]!.AsArray().Where(ask => (string?)ask!["ask"] == "connection").ToArray();
        var speed = new ConnectionSpeedState();
        speed.Follow(JsonSerializer.Deserialize<JsonElement>(known[1]!.ToJsonString()));
        var schedule = new ConnectionSpeedSchedule(new("https://silo.test/probe"), 115_000, Automatic: true, TimeSpan.FromDays(7));
        Assert.Equal(schedule, speed.Schedule);
        Assert.Equal(new ConnectionStateV2
        {
            Connection = "c",
            Probe = new(48_000, LowerBound: true, new(2026, 12, 23, 11, 0, 0, TimeSpan.Zero), "wifi"),
            PlaybackSample = new(52_000, default),
            LearnedLimit = new(44_000, new(2026, 10, 17, 20, 0, 0, TimeSpan.Zero), null),
            AutoBudgetKbps = 35_000,
        }, speed.Connection);
        Assert.Equal((new DateTimeOffset(2026, 11, 14, 12, 0, 0, TimeSpan.Zero), "48 Mbps Accepted"), speed.Tests);
        var later = new DateTimeOffset(2026, 12, 24, 0, 0, 0, TimeSpan.Zero);
        Assert.True(speed.Metered);
        Assert.Null(speed.StartEstimate(later));
        speed.Metered = false;
        Assert.Equal(48_000, speed.StartEstimate(later));

        speed.Metered = true;
        speed.Follow(JsonSerializer.Deserialize<JsonElement>(known[0]!.ToJsonString()));
        Assert.Equal((null, null, false, (null, "none")), (speed.Schedule, speed.Connection, speed.Metered, speed.Tests));
    }

    /// <summary>Rust hears of films from here, and has the network for the player, whatever thread asks.</summary>
    [Fact]
    public void RustHearsOfFilmsAndSaysWhatTheNetworkIs()
    {
        var service = Read("ConnectionSpeedService.cs");
        Assert.Contains("void MediaStarting() => bale_app_window_film(1);", service);
        Assert.Contains("void MediaEnded() => bale_app_window_film(0);", service);
        Assert.Contains("bool DeviceOffline => bale_console_is_offline() != 0;", service);
        Assert.Contains("int NetworkChanges => bale_console_network_changes();", service);
        Assert.DoesNotContain("NetworkInformation", service);
    }

    [Fact]
    public void EverythingTheWindowAsksHasAnAnswer()
    {
        var asks = Read("PagesWindow.Asks.cs");
        foreach (var ask in Samples("window.json")["asks"]!.AsArray())
        {
            Assert.Contains($"case \"{ask!["ask"]}\":", asks);
            if (ask["of"] is { } of) Assert.Contains($"case \"{of}\":", asks);
        }
        var calls = Read("PagesWindow.Calls.cs");
        foreach (var call in Samples("navigation.json")["calls"]!.AsArray()) Assert.Contains($"case \"{call!["call"]}\":", calls);
    }

    /// <summary>What a page gets of this Xbox follows the parts that it is asked for, by their names.</summary>
    [Fact]
    public void EveryPartOfAPageIsGiven()
    {
        var page = Read("HostedPage.cs");
        foreach (var ask in Samples("window.json")["asks"]!.AsArray().Where(ask => ask!["parts"] is not null))
            foreach (var part in ask!["parts"]!.AsArray()) Assert.Contains($"_parts.Contains(\"{part}\")", page);
    }

    private static JsonNode Samples(string name) => JsonNode.Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "AppData", name)))!;

    private static string Read(string name) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", "Services", name));

    private static void Same(JsonNode samples, params byte[][] made)
    {
        Assert.Equal(samples.AsArray().Count, made.Length);
        foreach (var (sample, json) in samples.AsArray().Zip(made))
        {
            var text = Encoding.UTF8.GetString(json);
            Assert.True(JsonNode.DeepEquals(sample, JsonNode.Parse(text)), $"expected {sample!.ToJsonString()}, got {text}");
        }
    }
}
