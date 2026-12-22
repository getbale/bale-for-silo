#if DEBUG_SERVER
using System.Diagnostics;
using System.Globalization;
using System.Text;
using Windows.ApplicationModel.Core;
using Windows.UI.Core;

namespace Bale.Xbox.Services;

/// <summary>
/// How long the UI thread keeps a caller waiting: a thread of its own queues an empty call every 10 ms and times when it
/// ran. Key presses wait in the same queue, so this shows what a page's response loses to whatever runs beside it.
/// </summary>
internal static class DebugUiDelay
{
    internal const string Usage = "usage: GET /ui-delay?seconds=1..30 (default 10)\n";

    private const double PeriodMs = 10;
    private static readonly TimeSpan GiveUp = TimeSpan.FromSeconds(10);

    internal static async Task<(string Status, string Body)> MeasureAsync(string? secondsText)
    {
        var seconds = 10;
        if (secondsText is not null
            && (!int.TryParse(secondsText, NumberStyles.None, CultureInfo.InvariantCulture, out seconds) || seconds is < 1 or > 30))
        {
            return ("400 Bad Request", Usage);
        }

        var dispatcher = CoreApplication.MainView.CoreWindow.Dispatcher;
        var body = await Task.Factory.StartNew(() => Report(Sample(dispatcher, seconds)), CancellationToken.None,
            TaskCreationOptions.LongRunning, TaskScheduler.Default).ConfigureAwait(false);
        return ("200 OK", body);
    }

    private static List<(double AtMs, double DelayMs)> Sample(CoreDispatcher dispatcher, int seconds)
    {
        // Ahead of the work it measures against: its own late start would count as the UI thread's.
        Thread.CurrentThread.Priority = ThreadPriority.Highest;
        var samples = new List<(double, double)>(seconds * 100);
        using var ran = new AutoResetEvent(false);
        var clock = Stopwatch.StartNew();
        while (clock.Elapsed.TotalSeconds < seconds)
        {
            var queued = clock.Elapsed.TotalMilliseconds;
            var at = 0d;
            _ = dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
            {
                at = clock.Elapsed.TotalMilliseconds;
                ran.Set();
            });
            if (!ran.WaitOne(GiveUp))
            {
                samples.Add((queued, GiveUp.TotalMilliseconds));
                break;
            }
            samples.Add((queued, at - queued));
            var rest = PeriodMs - (clock.Elapsed.TotalMilliseconds - queued);
            if (rest > 0) Thread.Sleep((int)Math.Ceiling(rest));
        }
        return samples;
    }

    private static string Report(List<(double AtMs, double DelayMs)> samples)
    {
        var sorted = samples.Select(sample => sample.DelayMs).Order().ToArray();
        double At(double share) => sorted[Math.Min(sorted.Length - 1, (int)(share * sorted.Length))];
        var text = new StringBuilder();
        text.Append(CultureInfo.InvariantCulture,
            $"ui delay: n={sorted.Length} median={At(0.5):0.0} p95={At(0.95):0.0} p99={At(0.99):0.0} max={sorted[^1]:0.0} ms; over 16 ms: {sorted.Count(ms => ms > 16)}, over 33: {sorted.Count(ms => ms > 33)}, over 100: {sorted.Count(ms => ms > 100)}\n");
        foreach (var second in samples.GroupBy(sample => (int)(sample.AtMs / 1000)))
        {
            text.Append(CultureInfo.InvariantCulture,
                $"  {second.Key,2} s  n={second.Count()} max={second.Max(sample => sample.DelayMs):0.0} total over 16 ms={second.Sum(sample => Math.Max(0, sample.DelayMs - 16)):0}\n");
        }
        return text.ToString();
    }
}
#endif
