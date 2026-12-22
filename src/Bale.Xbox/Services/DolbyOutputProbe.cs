using System.Runtime.InteropServices;

namespace Bale.Xbox.Services;

/// <summary>Caches the default endpoint's Dolby passthrough answer for opens that cannot wait for WASAPI activation.</summary>
internal static class DolbyOutputProbe
{
    private const int NoAnswer = 2;
    private const int UnexpectedFailure = unchecked((int)0x8000FFFF);
    private static int _lastAnswer = NoAnswer;
    private static int _running;

    internal static int? LastAnswer
    {
        get
        {
            var answer = Volatile.Read(ref _lastAnswer);
            return answer == NoAnswer ? null : answer;
        }
    }

    internal static void Refresh()
    {
        if (Interlocked.CompareExchange(ref _running, 1, 0) == 0)
            _ = Task.Run(Probe);
    }

    private static void Probe()
    {
        try
        {
            int answer;
            try { answer = bale_gpu_dolby_bitstream_output(); }
            catch (Exception ex) { answer = ex.HResult < 0 ? ex.HResult : UnexpectedFailure; }
            if (answer > 1) answer = UnexpectedFailure;

            if (Interlocked.Exchange(ref _lastAnswer, answer) != answer)
            {
                var status = answer switch { 1 => "yes", 0 => "no", _ => "unknown" };
                Log.Info($"player: Dolby bitstream output = {status} (0x{answer:X8})");
            }
        }
        finally { Volatile.Write(ref _running, 0); }
    }

    [DllImport("bale_gpu.dll", ExactSpelling = true)]
    private static extern int bale_gpu_dolby_bitstream_output();
}
