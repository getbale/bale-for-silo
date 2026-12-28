using System.Globalization;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Browse;
using Bale.Core.Connection;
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

    /// <summary>host.json's <c>saved</c>.</summary>
    private static SavedServerState Saved
    {
        get
        {
            var server = new SavedServer("aHR0cHM6Ly9jaW5lbWEuZXhhbXBsZQ", "https://cinema.example/", "Cinema", 7, "server");
            var account = new SavedAccount("one", server.Id, "key", Username: "viewer", ProfileCount: 2, AddedAtEpochMs: 5, LastUsedAtEpochMs: 6,
                NeedsSignIn: true);
            return new([server], [account], server.Id, account.Id, []);
        }
    }

    /// <summary>host.json's <c>measured_at_ticks</c>.</summary>
    private const long MeasuredTicks = 639182664000000000;

    [Fact]
    public void WhatHappensIsToldAsThePageReadsIt()
    {
        var numbers = new NumberFormatInfo { NumberGroupSeparator = ",", NumberGroupSizes = [3, 2] };
        var samples = Samples("host.json");
        Same(samples["attach"]!, Encoding.UTF8.GetString(
            AppPage.Attach(0xFF80C0FF, 0xFF4CAF50, numbers, new DateOnly(2026, 12, 26), viewer: 3,
                new LocalTime("Europe/Berlin", new[] { (-2209161600L, 53), (1711846800L, 120) }, "h:mm tt", ":", "AM", "PM"),
                new KnownArtwork(3, false, EpisodeImagePreference.HideUnwatched),
                new AppPlayback(new ClientAudioCapabilities(["aac", "eac3"]), "de", new DisplayVersionMatch(1080, [])),
                tomorrow: 1798326000,
                lastViewer: new LastViewer("profile", null, ReadsAccount: true, IsOfferOpen: false),
                new OnThisXbox("Cinema", "http://cinema.example/", "0.2.1", "Bale Test", null, "viewer", OpensLastProfile: true,
                    HardwareDecoding.Above1080p, 150, UsesXboxCaptions: true,
                    new SystemCaptionStyle("#ffff00", 75, 1.5, SystemCaptionFont.ProportionalWithSerifs, SystemCaptionEdge.Uniform),
                    BufferingQualityMode.Ask, "#e5a00d", "#80c0ff", new ServerConnection(null, Offered: true, Metered: false, IsTesting: true)),
                saved: Saved, signIn: new(PlaybackTestSupport.Identity, "Cinema"))));
        // Late on the 17th in UTC is the 18th where the viewer is.
        var east = TimeZoneInfo.CreateCustomTimeZone("east", TimeSpan.FromHours(9), null, null);
        var now = new DateTimeOffset(2026, 12, 26, 20, 0, 0, TimeSpan.Zero);
        var connection = new ConnectionStateV2
        {
            Probe = new(48000, LowerBound: true, new DateTimeOffset(MeasuredTicks, TimeSpan.Zero), "wifi"),
            PlaybackSample = new(52000, default),
            LearnedLimit = new(44000, new DateTimeOffset(2026, 10, 17, 20, 0, 0, TimeSpan.Zero), null),
            AutoBudgetKbps = 35000,
        };
        var cinema = new Uri("https://cinema.example/");
        Same(samples["told"]!,
            AppPage.Told("field_text", json => json.WriteString("text", "a film ")),
            AppPage.Told("day", json => AppPage.WriteDay(json, "2026-11-02T03:00:00Z", TimeZoneInfo.Utc, CultureInfo.GetCultureInfo("en-US"))),
            AppPage.Told("day", json => AppPage.WriteDay(json, "soon", TimeZoneInfo.Utc, CultureInfo.GetCultureInfo("en-US"))),
            AppPage.Told("display", json => AppPage.WriteDisplay(json, new DisplayVersionMatch(1080, []))),
            AppPage.Told("display", json => AppPage.WriteDisplay(json, null)),
            AppPage.Told("link", json => json.WriteBoolean("opened", true)),
            AppPage.Told("pick_file", json => json.WriteString("file", "file")),
            AppPage.Told("play", json => json.WriteNumber("start", 12.5)),
            AppPage.Told("play", json => json.WriteNull("start")),
            AppPage.Told("account", json => json.WriteString("username", "account")),
            AppPage.Told("account", json => json.WriteString("username", (string?)null)),
            AppPage.Told("setting_kept", json => AppPage.WriteSettingKept(json, "uses_xbox_captions", isKept: false, "true")),
            AppPage.Told("setting_kept", json => AppPage.WriteSettingKept(json, "accent", isKept: true, null)),
            AppPage.Told("caption_style", json => AppPage.WriteCaptionStyle(json, "style",
                new(Font: SystemCaptionFont.Casual, Edge: SystemCaptionEdge.Raised, BackgroundColor: "#000000", BackgroundOpacity: 0))),
            AppPage.Told("caption_style", json => AppPage.WriteCaptionStyle(json, "style", null)),
            AppPage.Told("connection", json => AppPage.WriteConnection(json, new(connection, Offered: true, Metered: false, IsTesting: false), east)),
            AppPage.Told("speed_tested", json => AppPage.WriteSpeedTested(json, new(ConnectionSpeedNoticeKind.TryAgain, now.AddSeconds(30)), now)),
            AppPage.Told("speed_tested", json => AppPage.WriteSpeedTested(json, null, now)),
            AppPage.Told("learned_limit_reset", json => json.WriteBoolean("is_done", true)),
            AppPage.Told("saved", json => BaleCoreConnection.WriteStateMembers(json, new([], [], null, null, []))),
            AppPage.Told("accounts_changed", json => json.WriteBoolean("is_done", true)),
            AppPage.Told("server_ready", json => AppPage.WriteServerReady(json, cinema, name: null, canGoBack: true)),
            AppPage.Told("qr_code", json => AppPage.WriteQrCode(json, 7, "<svg/>")),
            AppPage.Told("qr_code", json => AppPage.WriteQrCode(json, 8, svg: null)),
            AppPage.Told("look", json => AppPage.WriteLook(json, 0xFF80C0FF, 0xFF4CAF50)),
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

    [Theory]
    [InlineData("2026-11-02T03:00:00Z", "Nov 1")]
    [InlineData("2026-11-02T12:00:00+09:00", "Nov 1")]
    [InlineData("2026-11-02T05:00:00Z", "Nov 2")]
    public void ADayIsThatOfTheViewersTimeZone(string time, string day)
    {
        var zone = TimeZoneInfo.CreateCustomTimeZone("west", TimeSpan.FromHours(-5), null, null);
        var told = AppPage.Told("day", json => AppPage.WriteDay(json, time, zone, CultureInfo.GetCultureInfo("en-US")));
        Assert.Equal(day, JsonNode.Parse(told)!["day"]!.GetValue<string>());
    }
}
