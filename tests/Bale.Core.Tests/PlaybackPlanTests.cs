using System.Collections;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization.Metadata;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Core.Tests.Reference;
using Microsoft.Kiota.Abstractions.Serialization;
using ConsoleEvidence = Bale.Core.Playback.ConsoleEvidence;
using FileVersion = Bale.Core.Api.Models.FileVersion;
using GeneratedDecision = Bale.Core.Api.Models.PlaybackDecision;
using PlaybackSeekReanchor = Bale.Core.Playback.PlaybackSeekReanchor;

namespace Bale.Core.Tests;

/// <summary>
/// Bale's own <see cref="PlaybackPlan"/> against the generated client's of the same answer: C# hands the native functions the
/// same plan, and each of them answers the same.
/// </summary>
public sealed class PlaybackPlanTests
{
    private const string Session = "session";
    private const string Failed = "failed";
    private static readonly PlaybackTestSupport.Installation Installation = new();
    private static readonly PlaybackStartRequestV3 Start = PlaybackStartBuilder.Build("a", "viewer", "attempt-id", 0,
        PlaybackSelection.Auto, ConsoleEvidence.Default, SessionComparison.Identity);
    private static readonly PlaybackReplanRequestV3 Replan = PlaybackReplan.ForSeek(Start, new() { PlanId = "plan", PlanAttemptKey = "key" }, "plan-attempt", [], 1, 0);

    private static readonly List<FileVersion> Versions =
    [
        new()
        {
            FileId = "a", Resolution = "2160p", CodecVideo = "hevc", CodecAudio = "truehd", Hdr = true, Container = "mkv",
            VideoTracks =
            [
                new()
                {
                    Codec = "hevc", Profile = "Main 10", BitDepth = 10, Width = 3840, Height = 2160, PixelFormat = "yuv420p10le",
                    ColorTransfer = "smpte2084", ColorPrimaries = "bt2020", ColorSpace = "bt2020nc",
                },
            ],
            AudioTracks = [new() { Language = "en", Codec = "truehd" }, new() { Language = "de", Codec = "ac3" }],
            SubtitleTracks = [new() { Index = 0, Language = "en", Codec = "subrip" }, new() { Index = 1, Language = "de", Codec = "ass" }],
        },
        new() { FileId = "b", Resolution = "1080p", CodecVideo = "h264", CodecAudio = "aac", Container = "mp4" },
    ];

    private static void Pick(Utf8JsonWriter writer, string name, string kind, int index)
    {
        writer.WriteStartObject(name);
        writer.WriteString("kind", kind);
        writer.WriteNumber("index", index);
        writer.WriteString("file_id", "a");
        writer.WriteEndObject();
    }

    private static void Detail(Utf8JsonWriter writer)
    {
        writer.WriteStartObject("detail");
        writer.WriteString("content_id", "c");
        writer.WriteString("item_type", "movie");
        writer.WriteNull("series_id");
        writer.Server("versions", Versions);
        writer.WriteEndObject();
    }

    /// <summary>Each native function that takes a plan as "plan", with the rest of its arguments.</summary>
    private static readonly Dictionary<string, Action<Utf8JsonWriter>> Functions = new()
    {
        ["display.requires_hdr10"] = _ => { },
        ["dolby_vision7.requires_base_layer"] = _ => { },
        ["dolby_vision7.validate_plan"] = _ => { },
        ["subtitles.resolve_embedded"] = _ => { },
        ["tone_map.requires_tone_map"] = writer =>
        {
            writer.WriteBoolean("sdr_output", true);
            writer.Server("versions", Versions);
            writer.WriteBoolean("hls_through_ffmpeg", false);
        },
        ["route.decide"] = writer =>
        {
            foreach (var name in new[] { "ffmpeg_enabled", "sdr_output", "sdr_downscale", "software_stage" }) writer.WriteBoolean(name, true);
            foreach (var name in new[] { "is_hls", "force_ffmpeg", "hls_through_ffmpeg", "hardware_only_above_1080p" }) writer.WriteBoolean(name, false);
            writer.Server("versions", Versions);
            var decode = ConsoleEvidence.Default.VideoDecode;
            writer.Records("hardware_decode", decode.Where(entry => entry.Hardware).ToArray(), BaleCoreJson.Default.VideoDecodeCapability);
            writer.Records("software_decode", decode.Where(entry => !entry.Hardware).ToArray(), BaleCoreJson.Default.VideoDecodeCapability);
            writer.WriteNumber("display_width", 1920);
            writer.WriteNumber("display_height", 1080);
        },
        ["engine_output.decide"] = writer =>
        {
            writer.Server("versions", Versions);
            writer.Record("route", new(true, false, "hevc", "truehd", 0, 3840, 2160), BaleCoreJson.Default.PlaybackRouteDecision);
            foreach (var name in new[] { "stage_p010", "stage_nv12_dithered", "rav1g_downscale" }) writer.WriteBoolean(name, false);
            writer.WriteNumber("display_bits_per_pixel", 30);
            writer.WriteString("ceiling", "display");
        },
        ["av1_decoder.route"] = writer =>
        {
            writer.WriteString("selected", "rav1g");
            foreach (var name in new[] { "library_usable", "software_video", "sdr_display" }) writer.WriteBoolean(name, true);
            writer.WriteString("video_codec", "av1");
            writer.WriteNumber("video_width", 3840);
            writer.WriteNumber("video_height", 2160);
            writer.WriteNumber("display_width", 1920);
            writer.WriteNumber("display_height", 1080);
            writer.WriteBoolean("withdrawn", false);
            writer.Server("versions", Versions);
        },
        ["version_notice.describe"] = writer =>
        {
            writer.WriteString("picked_file_id", "a");
            writer.Server("versions", Versions);
            writer.Records("video_decode", ConsoleEvidence.Default.VideoDecode, BaleCoreJson.Default.VideoDecodeCapability);
        },
        ["tracks.player_plays"] = writer =>
        {
            Pick(writer, "pick", "audio", 1);
            writer.WriteString("requested_file_id", "a");
        },
        ["tracks.player_write_for"] = writer =>
        {
            Detail(writer);
            Pick(writer, "pick", "subtitle", 1);
            writer.WriteString("requested_file_id", "a");
        },
        ["tracks.player_settle"] = writer =>
        {
            Pick(writer, "audio", "audio", 1);
            Pick(writer, "subtitle", "subtitle", 1);
            Detail(writer);
            writer.WriteString("requested_file_id", "a");
        },
    };

    /// <summary>The same answers of a server, as the class before and as today's gives them to the player.</summary>
    private static async IAsyncEnumerable<(string Answer, GeneratedDecision Before, PlaybackDecision Now)> DecisionsAsync(int count, bool whole)
    {
        var answer = "";
        using var server = LoopbackApiServer.Of(_ => Task.FromResult<LoopbackApiAnswer?>(answer));
        using var before = new SiloClientReference(server.Uri, SessionComparison.Identity, time: SessionComparison.Time);
        using var now = new SiloClient(server.Uri, SessionComparison.Identity, time: SessionComparison.Time);
        before.RestoreSession("rt", "at", SessionComparison.Now.AddHours(1), "viewer", "proof");
        now.RestoreSession("rt", "at", SessionComparison.Now.AddHours(1), "viewer", "proof");
        for (var seed = 0; seed < count; seed++)
        {
            answer = new CatalogAnswerGenerator(new Random(seed)).Decision(whole);
            yield return (answer, await before.Playback.ReplanAsync(Session, Replan, Installation), await now.Playback.ReplanAsync(Session, Replan, Installation));
        }
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task TheNativeFunctionsGetTheSamePlan(bool whole)
    {
        await foreach (var (answer, before, now) in DecisionsAsync(400, whole))
        {
            Assert.True(PlayerJson.Of(before)!.ToJsonString() == PlayerJson.Of(now)!.ToJsonString(), answer);
            Assert.Equal(before.PlaybackPlan is null, now.PlaybackPlan is null);
            Assert.Equal(PlayerJson.Plan(writer => writer.Server("plan", before.PlaybackPlan))?.ToJsonString(),
                PlayerJson.Plan(writer => writer.Server("plan", now.PlaybackPlan))?.ToJsonString());
        }
    }

    /// <summary>The comparisons see all there is: a whole answer has every field of the contract, and leaves out only what it says.</summary>
    [Fact]
    public async Task AWholeAnswerHasEveryFieldOfTheContract()
    {
        await foreach (var (_, before, _) in DecisionsAsync(3, whole: true))
        {
            AssertHasEveryField(before);
            var document = JsonNode.Parse(System.Text.Encoding.UTF8.GetString(Json(writer => writer.Server("answer", before))))!["answer"]!;
            foreach (var path in PlayerJson.LeftOut.Where(path => path is "protocol_version" || path.StartsWith("playback_plan.", StringComparison.Ordinal)))
                Assert.True(path.Split('.').Aggregate((JsonNode?)document, (at, name) => (at as JsonArray)?[0]?[name] ?? (at as JsonObject)?[name]) is not null, path);
        }
    }

    private static void AssertHasEveryField(IParsable value)
    {
        foreach (var member in value.GetType().GetProperties().Where(member => member.Name != nameof(IAdditionalDataHolder.AdditionalData)))
        {
            var field = member.GetValue(value);
            Assert.True(field is not null, $"{value.GetType().Name}.{member.Name}");
            if (field is IParsable child) AssertHasEveryField(child);
            else if (field is IEnumerable entries and not string) Assert.All(entries.OfType<IParsable>(), AssertHasEveryField);
        }
    }

    [Fact]
    public async Task EachNativeFunctionAnswersTheSame()
    {
        var answers = Functions.Keys.ToDictionary(name => name, _ => new HashSet<string>());
        foreach (var name in new[] { "reanchor.matches", "playback_stats.plan_facts", "playback_stats.options_facts" }) answers[name] = [];
        void Same(string name, bool whole, string before, string now)
        {
            Assert.True(before == now, $"{name}: {before} is not {now}");
            Assert.False(whole && now == Failed, name);
            if (now != Failed) answers[name].Add(now);
        }
        (GeneratedDecision Before, PlaybackDecision Now)? earlier = null;
        foreach (var whole in new[] { true, false })
        {
            await foreach (var (_, before, now) in DecisionsAsync(200, whole))
            {
                if (now.PlaybackPlan is not { } plan) continue;
                foreach (var (name, others) in Functions)
                {
                    Same(name, whole, Ask(name, others + (writer => writer.Server("plan", before.PlaybackPlan))),
                        Ask(name, others + (writer => writer.Server("plan", plan))));
                }

                // A seek's answer: for the plan itself, and for another one.
                foreach (var (oldNext, next) in new[] { (before, now), earlier ?? (before, now) })
                {
                    Action<Utf8JsonWriter> others = writer =>
                    {
                        writer.WriteBoolean("playable", true);
                        writer.Strings("server_features", [PlaybackSeekReanchor.Feature]);
                        foreach (var name in new[] { "decision_session_id", "session_id" }) writer.WriteString(name, Session);
                        writer.WriteString("file_id", "a");
                    };
                    Same("reanchor.matches", whole,
                        Ask("reanchor.matches", others + (writer => { writer.Server("current", before.PlaybackPlan); writer.Server("next", oldNext.PlaybackPlan); })),
                        Ask("reanchor.matches", others + (writer => { writer.Server("current", plan); writer.Server("next", next.PlaybackPlan); })));
                }
                earlier = (before, now);

                // These two get only the members they read.
                Same("playback_stats.plan_facts", whole, JsonSerializer.Serialize(BaleCoreNative.Call("playback_stats.plan_facts", writer =>
                {
                    writer.Server("plan", before.PlaybackPlan);
                    writer.WriteNull("is_hls");
                    writer.WriteStartArray("versions");
                    writer.WriteEndArray();
                }, BaleCoreJson.Default.PlaybackPlanFactsDto)), JsonSerializer.Serialize(BaleCorePlaybackStats.PlanFacts(plan, null, null)));
                Same("playback_stats.options_facts", whole, BaleCoreNative.Call("playback_stats.options_facts", writer =>
                {
                    writer.Server("plan", before.PlaybackPlan);
                    writer.WriteString("clock", "10:00");
                    writer.WriteString("subtitles", "Off");
                    writer.WriteNull("playing_audio");
                }, BaleCoreJson.Default.String), BaleCorePlaybackStats.OptionsFacts(plan, "10:00", "Off", null));
            }
        }
        // None of them answered the same whatever the plan said.
        Assert.All(answers, function => Assert.True(function.Value.Count > 1, function.Key));
    }

    private static readonly JsonTypeInfo<JsonElement> Any = (JsonTypeInfo<JsonElement>)JsonSerializerOptions.Default.GetTypeInfo(typeof(JsonElement));

    /// <summary>
    /// A function's answer. Both plans may make it fail: one with an odd null among its corrections did so before, and does now.
    /// </summary>
    private static string Ask(string function, Action<Utf8JsonWriter> arguments)
    {
        try
        {
            return BaleCoreNative.Call(function, arguments, Any).GetRawText();
        }
        catch (BaleCoreException)
        {
            return Failed;
        }
    }

    private static byte[] Json(Action<Utf8JsonWriter> write)
    {
        using var json = new MemoryStream();
        using (var writer = new Utf8JsonWriter(json))
        {
            writer.WriteStartObject();
            write(writer);
            writer.WriteEndObject();
        }
        return json.ToArray();
    }
}
