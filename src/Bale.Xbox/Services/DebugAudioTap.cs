#if DEBUG_SERVER
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;

namespace Bale.Xbox.Services;

// bale_gpu's debug audio tap ABI (native/bale-gpu/include/bale_audio_tap.h) as blittable structs, and the pure parts of
// GET/POST /audio-tap: request rules and the state text. Shared with the Linux tests; DebugServer.AudioTap.cs makes the
// native calls.

/// <summary><c>BaleAudioTapState</c> (88 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
internal struct BaleAudioTapState
{
    public uint Armed;
    public uint Status;
    public uint Channels;
    public uint SampleRate;
    public ulong ChannelMask;
    public ulong Frames;
    public ulong CapacityFrames;
    public uint RequestedSeconds;
    public uint Blocks;
    public uint Gaps;
    public uint Discontinuities;
    public uint Switches;
    public uint Errors;
    public uint Events;
    public uint EventsLost;
    public long FirstPts100ns;
    public long LastPts100ns;
}

/// <summary><c>BaleAudioTapEffectInfo</c> (48 bytes): the POST effect's switch and what Media Foundation did with it.</summary>
[StructLayout(LayoutKind.Sequential)]
internal struct BaleAudioTapEffectInfo
{
    public int Requested;
    public int InsertHr;
    public uint Attempts;
    public uint InputFormat;
    public uint Channels;
    public uint SampleRate;
    public ulong Samples;
    public ulong Frames;
    public int LastErrorHr;
    public uint TypeRefusals;
}

internal enum DebugAudioTapAction { Status, Arm, State, Stop, TakeWav, TakeLog, Disarm }

/// <summary>
/// One /audio-tap request. GET without keys reports both points and the POST effect; with point= it arms
/// (seconds=1..30), reads the state, stops, takes (part=wav|log; take stops the capture first) or disarms one point.
/// POST effect=on|off asks every following engine open to insert the POST effect (or no longer).
/// </summary>
internal readonly record struct DebugAudioTapRequest(DebugAudioTapAction Action, uint Point, uint Seconds)
{
    internal const uint Pre = 1;
    internal const uint Post = 2;
    internal const uint MaximumSeconds = 30;
    internal const string Usage = "usage: GET /audio-tap (both points and the POST effect) | GET /audio-tap?point=pre|post&action=arm&seconds=1..30 "
        + "| GET /audio-tap?point=pre|post&action=state|stop|disarm | GET /audio-tap?point=pre|post&action=take&part=wav|log "
        + "(take stops the capture; wav = WAVE_FORMAT_EXTENSIBLE float32 with the stream's channel mask, log = the JSON event log) "
        + "| POST /audio-tap?effect=on|off (the POST effect, inserted by every following engine open until off)\n";

    internal static string PointName(uint point) => point == Pre ? "pre" : "post";

    internal static bool TryParse(IReadOnlyDictionary<string, string> query, out DebugAudioTapRequest request)
    {
        request = default;
        if (query.Count == 0)
        {
            request = new DebugAudioTapRequest(DebugAudioTapAction.Status, 0, 0);
            return true;
        }
        uint point = query.GetValueOrDefault("point") switch { "pre" => Pre, "post" => Post, _ => 0 };
        if (point == 0) return false;
        switch (query.GetValueOrDefault("action"))
        {
            case "arm" when query.Count == 3:
                if (!uint.TryParse(query.GetValueOrDefault("seconds"), NumberStyles.None, CultureInfo.InvariantCulture, out var seconds)
                    || seconds is < 1 or > MaximumSeconds)
                    return false;
                request = new DebugAudioTapRequest(DebugAudioTapAction.Arm, point, seconds);
                return true;
            case "take" when query.Count == 3:
                var action = query.GetValueOrDefault("part") switch
                {
                    "wav" => DebugAudioTapAction.TakeWav,
                    "log" => DebugAudioTapAction.TakeLog,
                    _ => (DebugAudioTapAction?)null,
                };
                if (action is not { } take) return false;
                request = new DebugAudioTapRequest(take, point, 0);
                return true;
            case "state" when query.Count == 2:
                request = new DebugAudioTapRequest(DebugAudioTapAction.State, point, 0);
                return true;
            case "stop" when query.Count == 2:
                request = new DebugAudioTapRequest(DebugAudioTapAction.Stop, point, 0);
                return true;
            case "disarm" when query.Count == 2:
                request = new DebugAudioTapRequest(DebugAudioTapAction.Disarm, point, 0);
                return true;
            default:
                return false;
        }
    }

    /// <summary>POST /audio-tap: effect=on|off, nothing else.</summary>
    internal static bool TryParseEffect(IReadOnlyDictionary<string, string> query, out bool on)
    {
        on = query.GetValueOrDefault("effect") == "on";
        return query.Count == 1 && query.GetValueOrDefault("effect") is "on" or "off";
    }
}

/// <summary>The /audio-tap answers: numbers and fixed names only (no titles, URLs or paths).</summary>
internal static class DebugAudioTapText
{
    internal static string StatusName(uint status) => status switch
    {
        1 => "armed",
        2 => "full",
        3 => "stopped",
        4 => "format_changed",
        _ => "idle",
    };

    internal static string ResultName(int code) => code switch
    {
        0 => "ok",
        -1 => "not armed",
        -2 => "bad arguments",
        -3 => "format changed",
        -4 => "full",
        -5 => "nothing captured",
        -6 => "buffer too small",
        -7 => "out of memory",
        _ => code.ToString(CultureInfo.InvariantCulture),
    };

    private static string FormatName(uint format) => format switch
    {
        1 => "float32",
        2 => "pcm16",
        3 => "pcm24",
        4 => "pcm32",
        _ => "none",
    };

    private static string Pts(long pts) => pts == long.MinValue ? "null" : pts.ToString(CultureInfo.InvariantCulture);

    /// <summary>One point's state as one JSON line (scripts/bale-debug.sh audio-tap polls "armed").</summary>
    internal static string StateJson(uint point, in BaleAudioTapState s)
    {
        var text = new StringBuilder(384);
        text.Append(CultureInfo.InvariantCulture, $"{{\"point\":\"{DebugAudioTapRequest.PointName(point)}\",\"armed\":{s.Armed},\"status\":\"{StatusName(s.Status)}\",");
        text.Append(CultureInfo.InvariantCulture, $"\"channels\":{s.Channels},\"sample_rate\":{s.SampleRate},\"channel_mask\":{s.ChannelMask},");
        text.Append(CultureInfo.InvariantCulture, $"\"frames\":{s.Frames},\"capacity_frames\":{s.CapacityFrames},\"requested_seconds\":{s.RequestedSeconds},");
        text.Append(CultureInfo.InvariantCulture, $"\"blocks\":{s.Blocks},\"gaps\":{s.Gaps},\"discontinuities\":{s.Discontinuities},\"switches\":{s.Switches},");
        text.Append(CultureInfo.InvariantCulture, $"\"errors\":{s.Errors},\"events\":{s.Events},\"events_lost\":{s.EventsLost},");
        text.Append("\"first_pts_100ns\":").Append(Pts(s.FirstPts100ns)).Append(",\"last_pts_100ns\":").Append(Pts(s.LastPts100ns)).Append('}');
        return text.ToString();
    }

    /// <summary>The POST effect's line: the switch, the last InsertAudioEffect result and whether samples went through.</summary>
    internal static string EffectLine(in BaleAudioTapEffectInfo info)
    {
        var insert = info.InsertHr switch
        {
            1 => "not tried",
            0 => "inserted",
            _ => string.Create(CultureInfo.InvariantCulture, $"0x{unchecked((uint)info.InsertHr):X8} (playing without it)"),
        };
        var error = info.LastErrorHr == 0 ? "none" : info.LastErrorHr < 0 && info.LastErrorHr >= -7
            ? ResultName(info.LastErrorHr)
            : string.Create(CultureInfo.InvariantCulture, $"0x{unchecked((uint)info.LastErrorHr):X8}");
        return string.Create(CultureInfo.InvariantCulture,
            $"POST effect: {(info.Requested != 0 ? "on" : "off")}; last insert {insert}; attempts {info.Attempts}; input {FormatName(info.InputFormat)} "
            + $"{info.Channels} ch {info.SampleRate} Hz; samples {info.Samples}; frames {info.Frames}; last error {error}; types refused {info.TypeRefusals}\n");
    }
}
#endif
