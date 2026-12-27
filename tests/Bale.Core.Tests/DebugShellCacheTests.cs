using Bale.Xbox.Services;

namespace Bale.Core.Tests;

/// <summary>
/// The re-entry experiment "shell-cache" (docs/ui-memory.md) is over: what a shell knows is Rust's. Its name still works, and says
/// so. What the navlog and the Home readings need of a return to the shell stays out of release builds.
/// </summary>
public sealed class DebugShellCacheTests
{
    private const StringComparison Ordinal = StringComparison.Ordinal;

    [Fact]
    public void ShellCacheIsTakenAndDoesNothing()
    {
        Assert.Contains("shell-cache", DebugReentrySwitches.Names.Split('|'));
        var switches = new DebugReentrySwitches();
        Assert.EndsWith("shell-cache=does-nothing-any-more playback-teardown=on", switches.Describe());
        Assert.True(switches.TryApply(new Dictionary<string, string> { ["shell-cache"] = "off", ["playback-teardown"] = "off" }));
        Assert.EndsWith("shell-cache=does-nothing-any-more playback-teardown=off", switches.Describe());
    }

    [Fact]
    public void ReleaseBuildsMeasureNoReturn()
    {
        string[] hooks = ["RecordShellReturn", "_debugNavigatingAt", "DebugNoteNavigation", "_debugRoot"];
        foreach (var file in new[] { "ShellPage.xaml.cs", "ShellPage.Requests.cs", Path.Combine("Services", "PageFrame.xaml.cs") })
        {
            var source = Source(file);
            var release = ReleaseView(source);
            Assert.All(hooks, hook => Assert.DoesNotContain(hook, release));
            // The hooks are there for debug-server builds (the same files, DEBUG_SERVER defined).
            Assert.Contains(hooks, hook => source.Contains(hook, Ordinal));
        }
    }

    [Fact]
    public void EveryBackToTheShellIsTimedOnceFocusHasSettled()
    {
        var frame = Source(Path.Combine("Services", "PageFrame.xaml.cs"));
        Assert.Contains("DebugServer.RecordShellReturn(fresh: !shell.DebugIsReentry", frame);
        Assert.True(frame.IndexOf("await FocusRetry.WhenSettledAsync(page, cancellation);", Ordinal)
            < frame.IndexOf("DebugServer.RecordShellReturn(", Ordinal));
    }

    private static string Source(string name) =>
        File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", name)).ReplaceLineEndings("\n");

    /// <summary>The source as a build without DEBUG_SERVER sees it: debug-server branches out, their #else branches in.</summary>
    internal static string ReleaseView(string source)
    {
        var kept = new List<string>();
        // Per open #if: whether its current branch compiles without DEBUG_SERVER (other conditions count as compiled).
        var open = new Stack<(bool Debug, bool Compiled)>();
        foreach (var line in source.Split('\n'))
        {
            var directive = line.TrimStart();
            if (directive.StartsWith("#if ", Ordinal))
            {
                var condition = directive[4..].Trim();
                open.Push((condition is "DEBUG_SERVER" or "!DEBUG_SERVER", condition != "DEBUG_SERVER"));
            }
            else if (directive.StartsWith("#else", Ordinal))
            {
                var (debug, compiled) = open.Pop();
                open.Push((debug, debug ? !compiled : compiled));
            }
            else if (directive.StartsWith("#endif", Ordinal))
            {
                open.Pop();
            }
            else if (open.All(entry => entry.Compiled))
            {
                kept.Add(line);
            }
        }
        Assert.Empty(open);
        return string.Join("\n", kept);
    }
}
