using Bale.Core.Playback;
using Windows.Foundation;
using static Bale.Xbox.Services.RustOverlayPieces;

namespace Bale.Xbox;

public sealed partial class PlayerPage
{
    private readonly PlaybackTransportFeedback _transportFeedback = new();

    private void ShowSkipFeedback(int deltaSeconds, double target)
    {
        _transportFeedback.ShowSkip(deltaSeconds, target, Environment.TickCount64);
        UpdateTransport();
    }

    private void HideTransport()
    {
        _transportFeedback.Hide();
        SetFeedback(null);
    }

    private void UpdateTransport()
    {
        try
        {
            // With the on-screen controls up their own bar shows the position.
            if (!_active || _leaving || _suspended || _controls.Visible || !_transportFeedback.Visible(Environment.TickCount64)
                || _attempt is not { } attempt)
            {
                SetFeedback(null);
                return;
            }
            var position = _holdScan.Target ?? _skipTarget ?? SourcePosition(attempt);
            var duration = _duration is > 0 and { } end && double.IsFinite(end) ? end : (double?)null;
            var change = _skipLabel ?? PlaybackTransportFeedback.Delta(_transportFeedback.DeltaSeconds);
            var landing = PlaybackTransportFeedback.Clock(_transportFeedback.TargetSeconds, forceHours: duration >= 3600);
            var elapsed = PlaybackTransportFeedback.Clock(position);
            var fraction = PlaybackTransportFeedback.Progress(position, duration);
            var remainingText = duration is { } total ? PlaybackTransportFeedback.Remaining(position, total) : "—";
            if (duration is { } known)
            {
                var remaining = Math.Max(0, known - position);
                var speed = attempt.Media?.Player?.PlaybackSession.PlaybackRate ?? 1;
                var wallRemaining = speed > 0 && double.IsFinite(speed) ? remaining / speed : remaining;
                var now = DateTime.Now;
                // TvPlayerScrubber.kt: device-local 12/24h finish time, omitted at the end.
                if (wallRemaining > 0 && wallRemaining < (DateTime.MaxValue - now).TotalSeconds)
                    remainingText += " · Ends " + now.AddSeconds(wallRemaining).ToString("t");
            }
            SetFeedback(new(change, landing, elapsed, remainingText, fraction));
        }
        catch (Exception ex) { LogFailure("transport", ex); }
    }

    private sealed record Feedback(string Change, string Landing, string Elapsed, string Remaining, double Fraction);
    private Feedback? _feedback;

    private void SetFeedback(Feedback? feedback)
    {
        if (_feedback == feedback) return;
        _feedback = feedback;
        UpdateRustOverlay();
    }

    // B.3 item 7. Passive, so this part never takes focus or announces a selection.
    private List<Piece>? FeedbackPieces(double width, double height)
    {
        if (_feedback is not { } f || _controls.Visible) return null;
        double clock = height - 87 - 15.48;
        double bar = clock - 8 - 28;
        double span = Math.Max(1, width - 96);
        var times = new Rect(48, clock, span, 15.48);
        return new List<Piece>
        {
            new ArtworkTextP(),
            new TransportShadeP(new Rect(0, height - 270, width, 270)),
            new SkipChipP(new Rect(48, bar - 48, span, 40), f.Change, f.Landing),
            new BoxP(new Rect(48, bar + 12, span, 4), 2, 0x38FFFFFF, 0, 0),
            new BoxP(new Rect(48, bar + 12, span * f.Fraction, 4), 2, 0xFFEDEDED, 0, 0),
            new TextP(times, f.Elapsed, 600, 12.04, 15.48, 0xFFEDEDED, 1, false, false, null, 0),
            new TextP(times, f.Remaining, 600, 12.04, 15.48, 0x99EDEDED, 1, false, true, null, 0),
        };
    }
}
