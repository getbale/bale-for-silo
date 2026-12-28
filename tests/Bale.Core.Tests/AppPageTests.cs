using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Core.Settings;

namespace Bale.Core.Tests;

/// <summary>
/// What the app hands the pages that run in Rust. The samples are native/bale-app/tests/data's, which the pages' own tests
/// read as well.
/// </summary>
public sealed class AppPageTests
{
    private static JsonNode Samples(string name) => JsonNode.Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "AppData", name)))!;

    private static void Same(JsonNode samples, params byte[][] made)
    {
        Assert.Equal(samples.AsArray().Count, made.Length);
        foreach (var (sample, json) in samples.AsArray().Zip(made)) Same(sample!, Encoding.UTF8.GetString(json));
    }

    private static void Same(JsonNode expected, string json) =>
        Assert.True(JsonNode.DeepEquals(expected, JsonNode.Parse(json)), $"expected {expected.ToJsonString()}, got {json}");

    [Fact]
    public void WhatHappensIsToldAsThePageReadsIt()
    {
        var samples = Samples("host.json");
        Same(samples["attach"]!,
            AppPage.Attach(playback: new AppPlayback(new ClientAudioCapabilities(["aac", "eac3"]), "de")),
            AppPage.Attach(settings: new PlayerSettings(UsesXboxCaptions: true, BufferingQualityMode.Ask)),
            AppPage.Attach(settings: new PlayerSettings(UsesXboxCaptions: false, BufferingQuality: null)));
        Same(samples["told"]!,
            AppPage.Told("field_text", json => json.WriteString("text", "a film ")),
            AppPage.Told("pick_file", json => json.WriteString("file", "file")),
            AppPage.Told("play", json => json.WriteNumber("start", 12.5)),
            AppPage.Told("play", json => json.WriteNull("start")),
            AppPage.Told("reachability", json => json.WriteBoolean("is_offline", true)),
            AppPage.Told("page_shown"));
    }

    [Theory]
    [InlineData("""{"file_id":"7","edition_id":null,"audio_index":1,"subtitle_index":-1,"starts_over":false}""", "7", 1, -1)]
    [InlineData("""{"file_id":null,"edition_id":null,"audio_index":null,"subtitle_index":null,"starts_over":true}""", null, null, null)]
    public void ThePlayerStartsWithThePagesFileAndTracks(string tracks, string? file, int? audio, int? subtitle)
    {
        using var json = JsonDocument.Parse(tracks);
        Assert.Equal(new PlaybackSelection(file, audio, subtitle), AppPage.ReadTracks(json.RootElement));
    }
}
