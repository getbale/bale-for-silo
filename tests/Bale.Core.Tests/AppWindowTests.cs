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
        WindowEvent.PlayerLeft(),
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
        SystemEvent.Collected(1));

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
