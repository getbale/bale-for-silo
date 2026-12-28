using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public class DebugStatsRowFilterTests
{
    private static readonly string[] Rows = ["Read-ahead", "Stream reads", "Dropped (engine)", "CPU"];

    [Fact]
    public void AllRowsStartVisibleAndListKeepsSnapshotOrder()
    {
        var filter = new DebugStatsRowFilter();
        Assert.All(Rows.Where(row => row != "Dropped (engine)"), row => Assert.False(filter.IsHidden(row)));
        Assert.False(filter.IsHidden("dropped (engine)"));
        Assert.False(filter.IsHidden("Future row"));
        Assert.Equal("Read-ahead: on\nStream reads: on\nDropped (engine): on\nCPU: on\n", filter.DescribeLabels(Rows));
    }

    [Fact]
    public void ResetRestoresTheVisibleEngineDropRow()
    {
        var filter = new DebugStatsRowFilter();
        Assert.Empty(Apply(filter, "show", "Dropped (engine)"));
        Assert.False(filter.IsHidden("Dropped (engine)"));
        Assert.Empty(Apply(filter, "reset", null));
        Assert.False(filter.IsHidden("Dropped (engine)"));
    }

    [Fact]
    public void HideAndShowAreIdempotentAndMatchWholeLabelsIgnoringCase()
    {
        var filter = new DebugStatsRowFilter();
        Assert.Empty(Apply(filter, "hide", " read-ahead , CPU,read-ahead "));
        Assert.Empty(Apply(filter, "hide", "READ-AHEAD"));
        Assert.True(filter.IsHidden("Read-ahead"));
        Assert.True(filter.IsHidden("cpu"));
        Assert.False(filter.IsHidden("Read"));
        Assert.False(filter.IsHidden("CPU time"));
        Assert.False(filter.IsHidden("Stream reads"));
        Assert.Empty(Apply(filter, "show", "READ-AHEAD"));
        Assert.Empty(Apply(filter, "show", "Read-ahead"));
        Assert.False(filter.IsHidden("Read-ahead"));
        Assert.True(filter.IsHidden("CPU"));
    }

    [Fact]
    public void UnknownLabelsAreReportedOnceAndApplyWhenRowsAppearLater()
    {
        var filter = new DebugStatsRowFilter();
        Assert.Equal(["Future (decoder)"], Apply(filter, "hide", "Future (decoder),cpu,future (DECODER)"));
        Assert.True(filter.IsHidden("future (decoder)"));
        Assert.Equal("Future (decoder): off\n", filter.DescribeLabels(["Future (decoder)"]));
        Assert.False(new DebugStatsRowFilter().IsHidden("Future (decoder)"));
    }

    [Fact]
    public void CommandsWithoutCurrentRowsStillRememberTheNextPlayersSelection()
    {
        var filter = new DebugStatsRowFilter();
        // Before a player opens there are no live rows, but known overlay labels are still not "unknown".
        Assert.True(filter.TryApply("hide", "CPU,Read-ahead,Future row", [], out var unknown));
        Assert.Equal(["Future row"], unknown);
        Assert.Equal("Read-ahead: off\nStream reads: on\nDropped (engine): on\nCPU: off\n", filter.DescribeLabels(Rows));
    }

    [Fact]
    public void OnlyAlsoHidesFutureUnlistedRowsAndSupportsSubsequentHideAndShow()
    {
        var filter = new DebugStatsRowFilter();
        Apply(filter, "hide", "CPU");
        Assert.Equal(["Future row"], Apply(filter, "only", "cpu,Future row"));
        Assert.False(filter.IsHidden("CPU"));
        Assert.False(filter.IsHidden("future ROW"));
        Assert.True(filter.IsHidden("Stream reads"));
        Assert.True(filter.IsHidden("Later row"));
        Apply(filter, "hide", "CPU,Future row");
        Apply(filter, "show", "Stream reads,Later row");
        Assert.True(filter.IsHidden("CPU"));
        Assert.True(filter.IsHidden("Future row"));
        Assert.False(filter.IsHidden("Stream reads"));
        Assert.False(filter.IsHidden("Later row"));
        Apply(filter, "only", "Read-ahead");
        Assert.False(filter.IsHidden("Read-ahead"));
        Assert.True(filter.IsHidden("Stream reads"));
        Assert.True(filter.IsHidden("Later row"));
    }

    [Theory]
    [InlineData("hide")]
    [InlineData("only")]
    public void ListIsReadOnlyAndResetRestoresTheDefaultForCurrentAndFutureRows(string action)
    {
        var filter = new DebugStatsRowFilter();
        Apply(filter, action, "Read-ahead,Future row");
        var before = filter.DescribeLabels(Rows);
        Assert.Empty(Apply(filter, "list", null));
        Assert.Equal(before, filter.DescribeLabels(Rows));
        Assert.Empty(Apply(filter, "reset", null));
        Assert.All(Rows.Where(row => row != "Dropped (engine)"), row => Assert.False(filter.IsHidden(row)));
        Assert.False(filter.IsHidden("Dropped (engine)"));
        Assert.False(filter.IsHidden("Future row"));
        Assert.False(filter.IsHidden("Unlisted row"));
    }

    [Theory]
    [InlineData(null, null)]
    [InlineData("", null)]
    [InlineData("unknown", "CPU")]
    [InlineData("HIDE", "CPU")]
    [InlineData("hide", null)]
    [InlineData("show", "")]
    [InlineData("only", " ")]
    [InlineData("hide", ",CPU")]
    [InlineData("hide", "CPU,")]
    [InlineData("show", "CPU, ,Read-ahead")]
    [InlineData("only", "CPU,,Read-ahead")]
    [InlineData("hide", "CPU\nRead-ahead")]
    [InlineData("hide", "CPU\r")]
    [InlineData("hide", "CPU\t")]
    [InlineData("reset", "")]
    [InlineData("reset", "CPU")]
    [InlineData("list", "CPU")]
    public void InvalidCommandsLeaveTheWholeSelectionUnchanged(string? action, string? labels)
    {
        var filter = new DebugStatsRowFilter();
        Apply(filter, "only", "CPU");
        var before = filter.DescribeLabels(Rows);
        Assert.False(filter.TryApply(action, labels, Rows, out var unknown));
        Assert.Empty(unknown);
        Assert.Equal(before, filter.DescribeLabels(Rows));
        Assert.True(filter.IsHidden("Future row"));
    }

    /// <summary>Rust hides by these (native/bale-app/src/debug_server/stats.rs): what is hidden, or what alone is shown.</summary>
    [Fact]
    public void RustIsToldTheWholeSelection()
    {
        var filter = new DebugStatsRowFilter();
        AssertTold(false, []);
        Apply(filter, "hide", "CPU,Future row");
        AssertTold(false, ["CPU", "Future row"]);
        Apply(filter, "only", "Read-ahead");
        AssertTold(true, ["Read-ahead"]);
        Apply(filter, "reset", null);
        AssertTold(false, []);

        void AssertTold(bool only, string[] labels)
        {
            Assert.Equal(only, filter.IsOnly);
            Assert.Equal(labels.Order(), filter.Labels.Order());
        }
    }

    [Fact]
    public void EveryRowThatOnlySomeFilmsHaveIsKnown()
    {
        foreach (var label in new[] { "Stage GPU", "Tone-map peak", "Late frames", "Video media type (mss)" })
            Assert.Contains(label, DebugStatsRowFilter.KnownLabels);
    }

    [Fact]
    public void EndpointsAreDebugOnlyUseTheMediaSafeDispatcherAndTellRustBeforeTheyAnswer()
    {
        var endpoint = Read("DebugServer.Stats.cs.txt");
        Assert.StartsWith("#if DEBUG_SERVER", endpoint);
        foreach (var required in new[] { "static DebugStatsRowFilter StatsRowFilter { get; } = new()", "OnFfmpegUiAsync(action)",
            "if (action != \"list\") HideRows(StatsRowFilter);", "no active player page\\n", "ex.HResult", "Unknown labels: ",
            "bale_debug_server_hide_rows(filter.IsOnly ? 1u : 0u," })
            Assert.Contains(required, endpoint);
        Assert.DoesNotContain("ex.Message", endpoint);
        Assert.DoesNotContain("ex.ToString()", endpoint);
        var routes = Read("DebugServer.cs.txt");
        Assert.Contains("case (\"GET\", \"/stats-rows\")", routes);
        Assert.Contains("case (\"POST\", \"/stats-rows\")", routes);
        Assert.Contains("/stats-rows", DebugRoutes.KeysOnce);
    }

    private static IReadOnlyList<string> Apply(DebugStatsRowFilter filter, string action, string? labels)
    {
        Assert.True(filter.TryApply(action, labels, Rows, out var unknown));
        return unknown;
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
