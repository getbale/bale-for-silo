using System.Runtime.InteropServices;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

/// <summary>
/// The debug audio tap's app side (GET/POST /audio-tap, scripts/bale-debug.sh audio-tap). The capture itself (arm, write,
/// gaps, format change, full, take, disarm) is tested in Rust (native/bale-gpu/src/audio_tap.rs) and its header against
/// Rust's layout (native/bale-gpu/tests/audio_tap_header.rs); what Media Foundation does with the POST effect needs the console.
/// </summary>
public class DebugAudioTapTests
{
    [Fact]
    public void StructsMatchTheHeaderLayout()
    {
        Assert.Equal(88, Marshal.SizeOf<BaleAudioTapState>());
        Assert.Equal(16, (int)Marshal.OffsetOf<BaleAudioTapState>(nameof(BaleAudioTapState.ChannelMask)));
        Assert.Equal(40, (int)Marshal.OffsetOf<BaleAudioTapState>(nameof(BaleAudioTapState.RequestedSeconds)));
        Assert.Equal(72, (int)Marshal.OffsetOf<BaleAudioTapState>(nameof(BaleAudioTapState.FirstPts100ns)));
        Assert.Equal(48, Marshal.SizeOf<BaleAudioTapEffectInfo>());
        Assert.Equal(24, (int)Marshal.OffsetOf<BaleAudioTapEffectInfo>(nameof(BaleAudioTapEffectInfo.Samples)));
        Assert.Equal(40, (int)Marshal.OffsetOf<BaleAudioTapEffectInfo>(nameof(BaleAudioTapEffectInfo.LastErrorHr)));
        // Field order as the header declares it.
        var header = Read("bale_audio_tap.h");
        AssertInOrder(header, "uint32_t armed;", "uint32_t status;", "uint32_t channels;", "uint32_t sample_rate;", "uint64_t channel_mask;",
            "uint64_t frames;", "uint64_t capacity_frames;", "uint32_t requested_seconds;", "uint32_t blocks;", "uint32_t gaps;",
            "uint32_t discontinuities;", "uint32_t switches;", "uint32_t errors;", "uint32_t events;", "uint32_t events_lost;",
            "int64_t first_pts_100ns;", "int64_t last_pts_100ns;", "} BaleAudioTapState;");
        AssertInOrder(header, "int32_t requested;", "int32_t insert_hr;", "uint32_t attempts;", "uint32_t input_format;", "uint32_t channels;",
            "uint32_t sample_rate;", "uint64_t samples;", "uint64_t frames;", "int32_t last_error_hr;", "uint32_t type_refusals;",
            "} BaleAudioTapEffectInfo;");
    }

    [Theory]
    [InlineData("", "Status", 0u, 0u)]
    [InlineData("point=pre&action=arm&seconds=10", "Arm", 1u, 10u)]
    [InlineData("point=post&action=arm&seconds=30", "Arm", 2u, 30u)]
    [InlineData("point=post&action=state", "State", 2u, 0u)]
    [InlineData("point=pre&action=stop", "Stop", 1u, 0u)]
    [InlineData("point=pre&action=take&part=wav", "TakeWav", 1u, 0u)]
    [InlineData("point=post&action=take&part=log", "TakeLog", 2u, 0u)]
    [InlineData("point=pre&action=disarm", "Disarm", 1u, 0u)]
    public void RequestsParse(string query, string action, uint point, uint seconds)
    {
        Assert.True(DebugAudioTapRequest.TryParse(Query(query), out var request));
        Assert.Equal(new DebugAudioTapRequest(Enum.Parse<DebugAudioTapAction>(action), point, seconds), request);
    }

    [Theory]
    [InlineData("point=both&action=state")]
    [InlineData("action=state")]
    [InlineData("point=pre")]
    [InlineData("point=pre&action=arm")]
    [InlineData("point=pre&action=arm&seconds=0")]
    [InlineData("point=pre&action=arm&seconds=31")]
    [InlineData("point=pre&action=arm&seconds=+5")]
    [InlineData("point=pre&action=arm&seconds=5&part=wav")]
    [InlineData("point=pre&action=take")]
    [InlineData("point=pre&action=take&part=mp3")]
    [InlineData("point=pre&action=state&seconds=5")]
    [InlineData("point=pre&action=play")]
    [InlineData("effect=on")]
    public void BadRequestsAreRefused(string query)
    {
        Assert.False(DebugAudioTapRequest.TryParse(Query(query), out _));
    }

    [Fact]
    public void EffectSwitchTakesOnOrOffAlone()
    {
        Assert.True(DebugAudioTapRequest.TryParseEffect(Query("effect=on"), out var on));
        Assert.True(on);
        Assert.True(DebugAudioTapRequest.TryParseEffect(Query("effect=off"), out var off));
        Assert.False(off);
        Assert.False(DebugAudioTapRequest.TryParseEffect(Query("effect=default"), out _));
        Assert.False(DebugAudioTapRequest.TryParseEffect(Query("effect=on&point=pre"), out _));
        Assert.False(DebugAudioTapRequest.TryParseEffect(Query(""), out _));
    }

    [Fact]
    public void StateAndEffectTextUseNumbersAndFixedNames()
    {
        var state = new BaleAudioTapState
        {
            Armed = 1, Status = 1, Channels = 8, SampleRate = 48_000, ChannelMask = 0x63F, Frames = 4096, CapacityFrames = 480_000,
            RequestedSeconds = 10, Blocks = 4, Gaps = 1, Discontinuities = 2, Switches = 0, Errors = 0, Events = 7, EventsLost = 0,
            FirstPts100ns = 0, LastPts100ns = long.MinValue,
        };
        Assert.Equal("{\"point\":\"post\",\"armed\":1,\"status\":\"armed\",\"channels\":8,\"sample_rate\":48000,\"channel_mask\":1599,"
            + "\"frames\":4096,\"capacity_frames\":480000,\"requested_seconds\":10,\"blocks\":4,\"gaps\":1,\"discontinuities\":2,\"switches\":0,"
            + "\"errors\":0,\"events\":7,\"events_lost\":0,\"first_pts_100ns\":0,\"last_pts_100ns\":null}",
            DebugAudioTapText.StateJson(DebugAudioTapRequest.Post, state));
        Assert.StartsWith("{\"point\":\"pre\",\"armed\":0,\"status\":\"idle\",\"channels\":0,", DebugAudioTapText.StateJson(DebugAudioTapRequest.Pre, default));
        Assert.Equal("POST effect: off; last insert not tried; attempts 0; input none 0 ch 0 Hz; samples 0; frames 0; last error none; types refused 0\n",
            DebugAudioTapText.EffectLine(new BaleAudioTapEffectInfo { InsertHr = 1 }));
        Assert.Equal("POST effect: on; last insert inserted; attempts 2; input float32 8 ch 48000 Hz; samples 10; frames 4800; last error full; types refused 1\n",
            DebugAudioTapText.EffectLine(new BaleAudioTapEffectInfo
            {
                Requested = 1, InsertHr = 0, Attempts = 2, InputFormat = 1, Channels = 8, SampleRate = 48_000, Samples = 10, Frames = 4800,
                LastErrorHr = -4, TypeRefusals = 1,
            }));
        Assert.Contains("last insert 0x80004005 (playing without it);",
            DebugAudioTapText.EffectLine(new BaleAudioTapEffectInfo { InsertHr = unchecked((int)0x80004005) }), StringComparison.Ordinal);
        Assert.Contains("last error 0x8007000E;",
            DebugAudioTapText.EffectLine(new BaleAudioTapEffectInfo { LastErrorHr = unchecked((int)0x8007000E) }), StringComparison.Ordinal);
    }

    [Fact]
    public void RouteIsDebugOnlyAndTheWavIsAnsweredBeforeRouting()
    {
        var server = Read("DebugServer.cs.txt");
        Assert.StartsWith("#if DEBUG_SERVER", server);
        var intercept = server.IndexOf("if (await TryAudioTapWavAsync(request, socket.OutputStream)) return;", StringComparison.Ordinal);
        var route = server.IndexOf("var (status, body) = await RouteAsync(request);", StringComparison.Ordinal);
        Assert.True(intercept >= 0 && route > intercept);
        Assert.Contains("case (\"GET\" or \"POST\", \"/audio-tap\"):\n                return AudioTap(method, query);", server);
        Assert.Contains("or \"/audio-tap\" or \"/audio-out-test\" or", server);
        Assert.Contains("///   GET  /audio-tap ", server);
        Assert.Contains("///   POST /audio-tap?effect=on|off", server);
        var notFound = server.Split('\n').Single(line => line.Contains("\"routes: ", StringComparison.Ordinal));
        Assert.Contains("GET /audio-tap?point={pre|post}&action={arm|state|stop|take|disarm}&seconds=1..30&part={wav|log}, POST /audio-tap?effect={on|off},", notFound);

        var tap = Read("DebugServer.AudioTap.cs.txt");
        Assert.StartsWith("#if DEBUG_SERVER", tap);
        var header = Read("bale_audio_tap.h");
        foreach (var export in new[] { "abi_version", "arm", "state", "stop", "take_wav", "take_log", "disarm", "effect" })
        {
            Assert.Contains($" bale_audio_tap_{export}(", tap);
            Assert.Contains($" bale_audio_tap_{export}(", header);
        }
        Assert.Contains("private static extern unsafe int bale_audio_tap_take_wav(uint point, byte* output, ulong capacity, ulong* size);", tap);
        Assert.Contains("private static extern unsafe int bale_audio_tap_effect(int mode, BaleAudioTapEffectInfo* info);", tap);
        // The WAV goes out as it is: no base64, no second managed copy.
        Assert.Contains("await output.WriteAsync(wav.AsBuffer(0, length));", tap);
        Assert.DoesNotContain("Base64", tap);
        Assert.Contains("Content-Type: audio/wav", tap);
        // An older or production bale_gpu.dll lacks the app side: answered, never thrown.
        Assert.Contains("catch (Exception ex) when (ex is EntryPointNotFoundException or DllNotFoundException)", tap);
        Assert.DoesNotContain("ex.Message", tap);
    }

    [Fact]
    public void ScriptSavesWavAndJsonAndDisarms()
    {
        var script = Read("bale-debug.sh");
        Assert.Contains("#   scripts/bale-debug.sh audio-tap {pre|post} <seconds> <out-prefix> ", script);
        Assert.Contains("#   scripts/bale-debug.sh audio-tap effect {on|off} ", script);
        var start = script.IndexOf("  audio-tap)\n", StringComparison.Ordinal);
        Assert.True(start >= 0);
        var command = script[start..script.IndexOf("\n    ;;\n", start, StringComparison.Ordinal)];
        AssertInOrder(command, "'action=arm'", "'action=state'", "'part=log' > \"$audio_tap_prefix.json\"",
            "'part=wav' > \"$audio_tap_prefix.wav\"", "'action=disarm'");
        Assert.Contains("[[ \"$#\" -eq 4 && \"$2\" =~ ^(pre|post)$ && \"$3\" =~ ^([1-9]|[12][0-9]|30)$ && -n \"$4\" ]]", command);
    }

    [Fact]
    public void PackagedDllChecksSplitWriterAndAppExports()
    {
        var workflow = Read("ci.yml.txt");
        Assert.Contains("'bale_audio_tap_abi_version', 'bale_audio_tap_armed', 'bale_audio_tap_write', 'bale_audio_tap_event',", workflow);
        Assert.Contains("'bale_audio_tap_arm', 'bale_audio_tap_state', 'bale_audio_tap_stop', 'bale_audio_tap_take_wav', 'bale_audio_tap_take_log',", workflow);
        Assert.Contains("'bale_audio_tap_disarm', 'bale_audio_tap_effect')", workflow);
    }

    private static Dictionary<string, string> Query(string query) => query.Split('&', StringSplitOptions.RemoveEmptyEntries)
        .Select(pair => pair.Split('=', 2)).ToDictionary(pair => pair[0], pair => pair.Length > 1 ? pair[1] : string.Empty);

    private static void AssertInOrder(string text, params string[] parts)
    {
        var at = -1;
        foreach (var part in parts)
        {
            var next = text.IndexOf(part, at + 1, StringComparison.Ordinal);
            Assert.True(next > at, $"'{part}' after position {at}");
            at = next;
        }
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
