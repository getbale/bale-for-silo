#if DEBUG_SERVER
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.WindowsRuntime;
using System.Text;
using Windows.Storage.Streams;

namespace Bale.Xbox.Services;

internal sealed partial class DebugServer
{
    // bale_gpu's audio tap, app side (native/bale-gpu/include/bale_audio_tap.h): debug-probes DLLs only, so an older or
    // production DLL throws EntryPointNotFoundException, answered as unavailable. Pointer-only signatures:
    // DisableRuntimeMarshalling=true, Native AOT and CA1420.
    [DllImport("bale_gpu.dll", ExactSpelling = true)]
    private static extern uint bale_audio_tap_abi_version();

    [DllImport("bale_gpu.dll", ExactSpelling = true)]
    private static extern int bale_audio_tap_arm(uint point, uint seconds);

    [DllImport("bale_gpu.dll", ExactSpelling = true)]
    private static extern unsafe int bale_audio_tap_state(uint point, BaleAudioTapState* state);

    [DllImport("bale_gpu.dll", ExactSpelling = true)]
    private static extern int bale_audio_tap_stop(uint point);

    [DllImport("bale_gpu.dll", ExactSpelling = true)]
    private static extern unsafe int bale_audio_tap_take_wav(uint point, byte* output, ulong capacity, ulong* size);

    [DllImport("bale_gpu.dll", ExactSpelling = true)]
    private static extern unsafe int bale_audio_tap_take_log(uint point, byte* output, ulong capacity, ulong* size);

    [DllImport("bale_gpu.dll", ExactSpelling = true)]
    private static extern int bale_audio_tap_disarm(uint point);

    [DllImport("bale_gpu.dll", ExactSpelling = true)]
    private static extern unsafe int bale_audio_tap_effect(int mode, BaleAudioTapEffectInfo* info);

    /// <summary>
    /// GET/POST /audio-tap (DebugAudioTap.cs): the debug audio tap's text and JSON answers. PRE is fed by the
    /// FFmpegInteropX wrapper (the PCM it hands to Media Foundation), POST by bale_gpu's effect inside the media engine,
    /// which only engine opens after POST effect=on insert. The WAV take is binary and answered by
    /// <see cref="TryAudioTapWavAsync"/> before routing.
    /// </summary>
    private static (string Status, string Body) AudioTap(string method, IReadOnlyDictionary<string, string> query)
    {
        try
        {
            if (method == "POST")
            {
                if (!DebugAudioTapRequest.TryParseEffect(query, out var on))
                    return ("400 Bad Request", DebugAudioTapRequest.Usage);
                var info = Effect(on ? 1 : 0);
                Log.Info("Debug audio-tap: POST effect " + (on ? "on" : "off"));
                return ("200 OK", DebugAudioTapText.EffectLine(info).TrimEnd('\n') + "; applies to the next engine open\n");
            }
            if (!DebugAudioTapRequest.TryParse(query, out var request) || request.Action == DebugAudioTapAction.TakeWav)
                return ("400 Bad Request", DebugAudioTapRequest.Usage);
            var name = DebugAudioTapRequest.PointName(request.Point);
            switch (request.Action)
            {
                case DebugAudioTapAction.Status:
                    return ("200 OK", $"Audio tap (bale_gpu ABI {bale_audio_tap_abi_version()})\n"
                        + DebugAudioTapText.StateJson(DebugAudioTapRequest.Pre, State(DebugAudioTapRequest.Pre)) + "\n"
                        + DebugAudioTapText.StateJson(DebugAudioTapRequest.Post, State(DebugAudioTapRequest.Post)) + "\n"
                        + DebugAudioTapText.EffectLine(Effect(-1)));
                case DebugAudioTapAction.Arm:
                    var armed = bale_audio_tap_arm(request.Point, request.Seconds);
                    Log.Info($"Debug audio-tap: arm {name} {request.Seconds} s: {DebugAudioTapText.ResultName(armed)}");
                    return armed == 0
                        ? ("200 OK", DebugAudioTapText.StateJson(request.Point, State(request.Point)) + "\n")
                        : ("409 Conflict", $"arm {name}: {DebugAudioTapText.ResultName(armed)}\n");
                case DebugAudioTapAction.State:
                    return ("200 OK", DebugAudioTapText.StateJson(request.Point, State(request.Point)) + "\n");
                case DebugAudioTapAction.Stop:
                    bale_audio_tap_stop(request.Point);
                    return ("200 OK", DebugAudioTapText.StateJson(request.Point, State(request.Point)) + "\n");
                case DebugAudioTapAction.TakeLog:
                    return ("200 OK", TakeLog(request.Point));
                case DebugAudioTapAction.Disarm:
                    bale_audio_tap_disarm(request.Point);
                    Log.Info($"Debug audio-tap: disarm {name}");
                    return ("200 OK", DebugAudioTapText.StateJson(request.Point, State(request.Point)) + "\n");
                default:
                    return ("400 Bad Request", DebugAudioTapRequest.Usage);
            }
        }
        catch (Exception ex) when (ex is EntryPointNotFoundException or DllNotFoundException)
        {
            return ("409 Conflict", $"audio tap unavailable in this bale_gpu.dll ({ex.GetType().Name})\n");
        }
    }

    private static unsafe BaleAudioTapState State(uint point)
    {
        BaleAudioTapState state = default;
        bale_audio_tap_state(point, &state);
        return state;
    }

    private static unsafe BaleAudioTapEffectInfo Effect(int mode)
    {
        BaleAudioTapEffectInfo info = default;
        bale_audio_tap_effect(mode, &info);
        return info;
    }

    private static unsafe string TakeLog(uint point)
    {
        ulong size = 0;
        bale_audio_tap_take_log(point, null, 0, &size);
        // The log may grow between the two calls only if a writer is still running: take stopped the capture first.
        var buffer = new byte[size];
        int result;
        fixed (byte* output = buffer)
            result = bale_audio_tap_take_log(point, output, (ulong)buffer.Length, &size);
        return result == 0 ? Encoding.UTF8.GetString(buffer, 0, (int)size) : $"{{\"error\":\"{DebugAudioTapText.ResultName(result)}\"}}\n";
    }

    /// <summary>
    /// GET /audio-tap?point=pre|post&amp;action=take&amp;part=wav, answered before routing because its body is binary
    /// (audio/wav, up to 30 s of 8 ch float32 at 48 kHz, ~46 MB): one managed copy of the capture, sent from the array as
    /// it is (no base64, no second buffer). False for any other request.
    /// </summary>
    private static async Task<bool> TryAudioTapWavAsync(string requestLine, IOutputStream output)
    {
        var parts = requestLine.Split(' ');
        if (parts.Length < 2 || parts[0] != "GET" || !Uri.TryCreate("http://bale" + parts[1], UriKind.Absolute, out var target)
            || target.AbsolutePath.TrimEnd('/') != "/audio-tap")
            return false;
        var query = ParseQuery(target.Query, out var duplicateKeys);
        if (duplicateKeys || !DebugAudioTapRequest.TryParse(query, out var request) || request.Action != DebugAudioTapAction.TakeWav)
            return false;
        byte[]? wav = null;
        int length = 0;
        string? failure = null;
        try
        {
            // Off the socket thread: the copy of a full capture takes tens of milliseconds.
            (wav, length, failure) = await Task.Run(() => TakeWav(request.Point));
        }
        catch (Exception ex) when (ex is EntryPointNotFoundException or DllNotFoundException)
        {
            failure = $"audio tap unavailable in this bale_gpu.dll ({ex.GetType().Name})\n";
        }
        if (wav is null)
        {
            await WriteResponseAsync(output, "409 Conflict", failure ?? "nothing captured\n");
            return true;
        }
        Log.Info($"Debug audio-tap: take {DebugAudioTapRequest.PointName(request.Point)} wav {length} bytes");
        var header = Encoding.ASCII.GetBytes(
            $"HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n");
        await output.WriteAsync(header.AsBuffer());
        await output.WriteAsync(wav.AsBuffer(0, length));
        await output.FlushAsync();
        return true;
    }

    private static unsafe (byte[]? Wav, int Length, string? Failure) TakeWav(uint point)
    {
        ulong size = 0;
        var result = bale_audio_tap_take_wav(point, null, 0, &size);
        if (result != -6 || size == 0 || size > int.MaxValue)
            return (null, 0, $"take {DebugAudioTapRequest.PointName(point)}: {DebugAudioTapText.ResultName(result)}\n");
        var wav = GC.AllocateUninitializedArray<byte>((int)size);
        fixed (byte* buffer = wav)
            result = bale_audio_tap_take_wav(point, buffer, (ulong)wav.Length, &size);
        return result == 0 ? (wav, (int)size, null) : (null, 0, $"take {DebugAudioTapRequest.PointName(point)}: {DebugAudioTapText.ResultName(result)}\n");
    }
}
#endif
