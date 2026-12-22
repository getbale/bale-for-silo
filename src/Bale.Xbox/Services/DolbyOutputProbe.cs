using System.Runtime.InteropServices;
using Windows.Media.Devices;

namespace Bale.Xbox.Services;

/// <summary>
/// Caches what the default audio output can do with Dolby (bitstream, spatial format, plain mix) for opens, which cannot
/// wait for WASAPI activation. Asked again when the output changes, when the app comes back to the foreground (the
/// console's audio settings are outside the app) and at every open.
/// </summary>
internal static class DolbyOutputProbe
{
    private const int NoAnswer = int.MaxValue;
    private const int UnexpectedFailure = unchecked((int)0x8000FFFF);
    private static int _lastAnswer = NoAnswer;
    // 0 = idle, 1 = asking, 2 = asking and asked again meanwhile.
    private static int _state;
    private static int _watching;

    /// <summary>bale_gpu_dolby_output's last answer (PlaybackDolbyRoute.Choose); null before the first one.</summary>
    internal static int? LastAnswer
    {
        get
        {
            var answer = Volatile.Read(ref _lastAnswer);
            return answer == NoAnswer ? null : answer;
        }
    }

    /// <summary>The first question, and a new one whenever the default output changes. At launch.</summary>
    internal static void Start()
    {
        if (Interlocked.Exchange(ref _watching, 1) == 0)
        {
            try { MediaDevice.DefaultAudioRenderDeviceChanged += (_, _) => Refresh(); }
            catch (Exception ex) { Log.Info($"player: audio output changes unavailable (0x{ex.HResult:X8})"); }
        }
        Refresh();
    }

    internal static void Refresh()
    {
        if (Interlocked.Exchange(ref _state, 2) == 0) _ = Task.Run(Run);
    }

    private static void Run()
    {
        do
        {
            Volatile.Write(ref _state, 1);
            Ask();
        }
        while (Interlocked.CompareExchange(ref _state, 0, 1) != 1);
    }

    private static void Ask()
    {
        int answer;
        try { answer = bale_gpu_dolby_output(); }
        catch (Exception ex) { answer = ex.HResult < 0 ? ex.HResult : UnexpectedFailure; }
        if (Interlocked.Exchange(ref _lastAnswer, answer) == answer) return;
        var output = answer switch { 0 => "plain mix", 1 => "Dolby bitstream", 2 => "spatial format", _ => "unknown" };
        Log.Info($"player: Dolby output = {output} (0x{answer:X8})");
    }

    [DllImport("bale_gpu.dll", ExactSpelling = true)]
    private static extern int bale_gpu_dolby_output();
}
