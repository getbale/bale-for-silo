using System.Globalization;
using System.Text;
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
        WindowEvent.SignOutAnswered(null),
        WindowEvent.SignOutAnswered(true),
        WindowEvent.LeaveDeclined(),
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
        Same(samples["facts"]!,
            WindowAnswer.CalendarFacts("all", CultureInfo.GetCultureInfo("de-DE")),
            WindowAnswer.LibraryFacts("{}", preserve: true));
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
    public void AServerGetsToKnowThisXboxAsTheWindowReadsIt() => Same(new JsonArray(Samples("window.json")["device"]!.DeepClone()),
        WindowAnswer.Device(new("device", "Living Room", "xbox", "Bale", "0.1.0", "1", "dev", "tv", "Test Xbox")));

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
        foreach (var part in new[] { "local_time", "on_this_xbox" }) Assert.Contains($"_parts.Contains(\"{part}\")", page);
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
