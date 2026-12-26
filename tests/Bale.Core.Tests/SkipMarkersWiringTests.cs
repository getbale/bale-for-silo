using System.Xml.Linq;

namespace Bale.Core.Tests;

/// <summary>
/// How the Xbox player uses the skip markers (TvPlayerScreen.kt, TvIntroAutoSkipBanner.kt). The page compiles only on
/// Windows, so its layout and wiring are pinned by source here; the decisions are PlaybackSkipMarkersTests and
/// IntroSkipPromptTests.
/// </summary>
public class SkipMarkersWiringTests
{
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";

    private static string Read(string name) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, name)).ReplaceLineEndings("\n");

    private static string? Setter(string key, string property)
    {
        var theme = XDocument.Parse(Read("Skyline.xaml"));
        return theme.Root!.Elements().Single(element => element.Attribute(Xaml + "Key")?.Value == key)
            .Elements().Single(element => element.Attribute("Property")?.Value == property).Attribute("Value")?.Value;
    }

    private static string Section(string text, string from, string to)
    {
        var start = text.IndexOf(from, StringComparison.Ordinal);
        Assert.True(start >= 0, from);
        var end = text.IndexOf(to, start, StringComparison.Ordinal);
        Assert.True(end > start, to);
        return text[start..end];
    }

    private static void InOrder(string text, params string[] parts)
    {
        var at = -1;
        foreach (var part in parts)
        {
            var next = text.IndexOf(part, at + 1, StringComparison.Ordinal);
            Assert.True(next > at, "out of order or missing: " + part);
            at = next;
        }
    }

    [Fact]
    public void ThePillIsOneButtonInTheBottomEndSlotWithItsCaptionAbove()
    {
        var overlay = Read("xbox-src/PlayerPage.RustOverlay.cs");
        Assert.DoesNotContain("SkipPillHost", Read("PlayerPage.xaml"));
        Assert.Contains("case OverlayFocus.Skip: SelectSkipPill(); break;", overlay);
        InOrder(overlay, "SkipPillVisible ? SkipPieces(host)", "UpNextVisible ? UpNextPieces(host)");
        var pill = Section(overlay, "private List<Piece> SkipPieces", "private List<Piece> BufferingPieces");
        InOrder(pill, "current.Caption", "new BoxP(box, 28, 0xA6000000", "new FillP(box, 28",
            "new BoxP(box, 28, 0, focused", "current.Label, 500, 15.48");
        Assert.Contains("host.ActualWidth - 32", pill);
        Assert.Contains("top - 21, end - 12", pill);
    }

    [Fact]
    public void ThePillUsesTheOfficialPromptPillGeometryAndColours()
    {
        // TvIntroPromptPill: bottom-end 32/56dp, 18sp label (× 0.86) at 32dp padding, 28dp radius, black 65%, white 25%/100%
        // ring and 55%/100% label, 14%/40% fill; caption 14sp at white 70%, 12dp in from the end and 6dp above.
        Assert.Equal("0,0,32,56", Setter("SkylinePlayerSkipPillHostStyle", "Margin"));
        Assert.Equal("Right", Setter("SkylinePlayerSkipPillHostStyle", "HorizontalAlignment"));
        Assert.Equal("Bottom", Setter("SkylinePlayerSkipPillHostStyle", "VerticalAlignment"));
        Assert.Equal("56", Setter("SkylinePlayerSkipPillStyle", "Height"));
        Assert.Equal("32,0", Setter("SkylinePlayerSkipPillStyle", "Padding"));
        Assert.Equal("15.48", Setter("SkylinePlayerSkipPillStyle", "FontSize"));
        Assert.Equal("Medium", Setter("SkylinePlayerSkipPillStyle", "FontWeight"));
        Assert.Equal("#8CFFFFFF", Setter("SkylinePlayerSkipPillStyle", "Foreground"));
        Assert.Equal("28", Setter("SkylinePlayerSkipPillCapsuleStyle", "CornerRadius"));
        Assert.Equal("#A6000000", Setter("SkylinePlayerSkipPillCapsuleStyle", "Background"));
        Assert.Equal("28", Setter("SkylinePlayerSkipPillFillStyle", "CornerRadius"));
        Assert.Equal("#24FFFFFF", Setter("SkylinePlayerSkipPillFillStyle", "Background"));
        Assert.Equal("12.04", Setter("SkylinePlayerSkipPillCaptionStyle", "FontSize"));
        Assert.Equal("#B3FFFFFF", Setter("SkylinePlayerSkipPillCaptionStyle", "Foreground"));
        Assert.Equal("0,0,12,6", Setter("SkylinePlayerSkipPillCaptionStyle", "Margin"));
        var theme = Read("Skyline.xaml");
        var template = Section(theme, "<Style x:Key=\"SkylinePlayerSkipPillStyle\"", "</Style>");
        Assert.Contains("BorderBrush=\"#40FFFFFF\" BorderThickness=\"2\" CornerRadius=\"28\"", template);
        InOrder(template, "<VisualState x:Name=\"Focused\">", "<Setter Target=\"Ring.BorderBrush\" Value=\"White\" />",
            "<Setter Target=\"Content.Foreground\" Value=\"White\" />");
        // No implicit transitions inside the template (AGENTS.md: the first layout crashed natively).
        Assert.DoesNotContain("Transition", template);
        var code = Read("xbox-src/PlayerPage.RustOverlay.cs");
        Assert.Contains("focused ? 0x66FFFFFFu : 0x24FFFFFFu", code);
        Assert.Contains("focused ? 0xFFFFFFFFu : 0x40FFFFFFu, 2", code);
        Assert.Contains("focused ? 0xFFFFFFFFu : 0x8CFFFFFFu", code);
        Assert.Contains("host.ActualHeight - 56 - 56", code);
        Assert.Contains("new SkipLiftP(_controls.Visible ? 56 - 200 : 0", code);
        Assert.Contains("rust.MeasurePlayer(current.Label, 15.48, 500) + 68", code);
    }

    [Fact]
    public void ThePlayerSeeksThroughTheSkipQueueAndCoversThePillUnderOverlays()
    {
        var code = Read("PlayerPage.SkipMarkers.cs.txt");
        // A real seek through the triggers' and scrubber's path, clamped to the file, never a native seek of its own.
        InOrder(Section(code, "private void SkipTo(", "private void ShowSkipPill("), "Math.Min(skip.Target, end)", "QueueSeekTo(target);");
        Assert.DoesNotContain("PlaybackSession.Position =", code);
        // A seek in flight counts at its target.
        Assert.Contains("Position = _skipTarget ?? SourcePosition(attempt),", code);
        // Options, Up Next and the error screen take the pill down (a new pill when it returns).
        InOrder(Section(code, "private void ShowSkipPill()", "private void HideSkipPill()"),
            "OptionsOpen || UpNextVisible || ErrorVisible", "HideSkipPill();",
            "var appeared = _skipPillShown != (pill.Kind, pill.Run, pill.Timed);",
            "if (pill.TakesFocus && !_scrub.Active && !_holdScan.Held)",
            "else if (!pill.TakesFocus && SkipPillHasFocus()) RefocusAfterSkipPill();");
        // Up Next holds the recap and credits timer, and a timed-out offer is back only with the controls themselves.
        InOrder(Section(code, "private SkipMarkerFacts SkipFacts(", "private void SkipTo("), "Covered = UpNextVisible,",
            "ControlsUp = _controls.Visible && !OptionsOpen && !UpNextVisible && !_scrub.Active,");
        InOrder(Section(code, "private void RefocusAfterSkipPill()", "private void UpdateSkipPillLift()"),
            "if (_controls.Visible) FocusControl(\"bar\");", "else if (!FocusBufferingPill()) Focus(FocusState.Programmatic);");

        var lifecycle = Read("PlayerPage.cs.txt");
        InOrder(lifecycle, "_bufferingController?.NewAttempt();", "ResetSkipMarkers();", "Log.Info(\"player: start\");",
            "await PrepareStartAsync(client, headStart);");
        InOrder(Section(lifecycle, "private async void OnTick(", "if (_recording || _seeking) return;"),
            "UpdateUpNext();", "UpdateControls();", "UpdateSkipMarkers();", "UpdateBufferingQuality();");
        // The buffering pill waits while a skip pill shows (TvPlayerScreen.kt bufferingPillBlocked).
        Assert.Contains("|| SkipPillVisible);", Read("PlayerPage.BufferingQuality.cs.txt"));
        // Up Next reads the closing credits from the same markers, and only for the series-page return.
        Assert.Contains("var credits = PlayingMarkers(attempt, fileId).FinalCreditsStart();", Read("PlayerPage.UpNext.cs.txt"));
    }

    [Fact]
    public void ASkipToTheEndOfTheFileTakesTheEndOfMediaPathInsteadOfSeeking()
    {
        var code = Read("PlayerPage.SkipMarkers.cs.txt");
        // Android's credits skip ends the stream at once (ExoPlayer, STATE_ENDED); the console's fast seek would land a
        // keyframe early and play the last seconds first, so a target at the end never becomes a seek.
        InOrder(Section(code, "private void SkipTo(", "private void EndAtSkip("),
            "Math.Min(skip.Target, end)", "if (PlaybackSkipMarkers.EndsPlayback(target, _duration))",
            "EndAtSkip(attempt, target);", "return;", "QueueSeekTo(target);");
        // The end path: the end recorded, the queued seek dropped, the player paused, the end reported at once, then
        // what the stream's own end does (OnMediaEnded): Up Next, or leave.
        InOrder(Section(code, "private void EndAtSkip(", "private void ShowSkipPill("),
            "attempt.Media is not { Opened: true, Started: true, FailureQueued: false }) return;",
            "attempt.EndedAt = target;", "_pendingSkipTarget = null;", "Pause(attempt);",
            "_ = ReportPositionAsync(attempt, SourcePosition(attempt), paused: true);", "BufferingMediaEnded();",
            "if (!HandleEndedWithUpNext()) _ = StopAndGoBackAsync();");
        Assert.Equal(2, code.Split("SkipTo(attempt, skip);").Length - 1);
        InOrder(Section(Read("PlayerPage.Media.cs.txt"), "private void OnMediaEnded(", "private void EndAtEmptyTail("),
            "BufferingMediaEnded();", "if (!HandleEndedWithUpNext()) _ = StopAndGoBackAsync();");
        // Every position read from there is the end (the final report and Up Next too), until a later seek; a seek that
        // was already running lands paused.
        Assert.Contains("public double? EndedAt { get; set; }", Read("PlayerPage.cs.txt"));
        var seek = Read("PlayerPage.Seek.cs.txt");
        InOrder(Section(seek, "private double SourcePosition(", "private void QueueSkip("),
            "if (attempt.EndedAt is { } ended) attempt.Position = ended;", "else if (attempt.Media is");
        // The queue reads as idle only after that pause (a wait that found it idle first saw the stream still playing).
        var queue = Section(seek, "private async Task ProcessSkipsAsync()", "private async Task<SeekResult> SeekAsync(");
        InOrder(queue, "finally", "if (_attempt is { EndedAt: not null } ended) Pause(ended);", "Volatile.Write(ref _skipProcessing, false);");
        Assert.Single(queue.Split('\n'), line => line.Contains("_skipProcessing = false", StringComparison.Ordinal)
            || line.Contains("Volatile.Write(ref _skipProcessing, false)", StringComparison.Ordinal));
        InOrder(Section(seek, "private async Task<SeekResult> SeekAsync(", "BeginReplanSeeks()"),
            "return new(SeekOutcome.InvalidPosition);", "attempt.EndedAt = null;");
    }

    [Fact]
    public void TheControllerReachesThePillAsTheOfficialRootHandlerDoes()
    {
        var controls = Read("PlayerPage.Controls.cs.txt");
        // With the controls hidden, a timed pill gets A / Enter before the reveal.
        InOrder(Section(controls, "case PlaybackKeyAction.Select:", "case PlaybackKeyAction.RevealControls:"),
            "if (!_holdScan.Held && _skipMarkers.Pill is { TakesFocus: true } && SelectSkipPill()) break;",
            "goto case PlaybackKeyAction.RevealControls;");
        // Back: a scrub preview first, then a timed skip pill, then the buffering pill, then the controls.
        InOrder(Section(controls, "private bool BackClosesControls()", "private bool _subtitlesCovered"),
            "if (_controls.Visible && _scrub.Active)", "if (BackDismissesSkipPill()) return true;",
            "if (BackClosesBufferingPill()) return true;", "HideControls();");
        // Up from the bar reaches the pill; a focused pill keeps its focus when the controls hide.
        Assert.Contains("if (SkipPillVisible) FocusOverlay(OverlayFocus.Skip);", Read("xbox-src/PlayerPage.RustV2.cs"));
        InOrder(Section(controls, "private void HideControls()", "/// <summary>Back: a scrub preview first"),
            "UpdateSkipPillLift();", "if (SkipPillHasFocus()) return;", "if (!FocusBufferingPill()) Focus(FocusState.Programmatic);");
    }
}
