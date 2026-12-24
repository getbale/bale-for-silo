using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>The tone map's shaders compiled ahead of the first film (Services/ToneMapPrepare.cs).</summary>
public sealed class ToneMapPrepareTests
{
    [Theory]
    [InlineData("2.1.0-bale.146", false)]
    [InlineData("2.1.0-bale.147", true)]
    [InlineData("2.1.0-bale.200", true)]
    [InlineData("2.1.0", false)]
    [InlineData("", false)]
    public void OnlyAWrapperWithWritableOutputsLetsTheComputePassDraw(string version, bool draws) =>
        Assert.Equal(draws, ConsoleToneMapPolicy.ComputePassWrapperSupported(version));

    [Fact]
    public void OnlyARestingHomeCompilesThemOnceAndNeverBesideAPlayback()
    {
        var root = Path.Combine(AppContext.BaseDirectory, "xbox-src");
        var callers = Directory.GetFiles(root, "*.cs", SearchOption.AllDirectories)
            .Where(file => File.ReadAllText(file).Contains("ToneMapPrepare.ForHome();", StringComparison.Ordinal))
            .Select(Path.GetFileName);
        Assert.Equal(new[] { "RustLandingPage.xaml.cs" }, callers);

        var landing = File.ReadAllText(Path.Combine(root, "RustLandingPage.xaml.cs"));
        Assert.Contains("        _rest.Stop();\n        if (Rows is { } rows) Rav1gPrewarm.ForHome(rows);\n        ToneMapPrepare.ForHome();\n", landing);

        var prepare = File.ReadAllText(Path.Combine(root, "Services", "ToneMapPrepare.cs"));
        Assert.DoesNotContain("#if", prepare); // every build
        // One run at a time and none after the last; a playback is looked for before the first shader and after each.
        Assert.Contains("PlaybackResources.Lifetime.Active) return;\n        if (Interlocked.CompareExchange(ref _state, Running, Idle) != Idle) return;", prepare);
        Assert.Contains("            _step++;\n            if (PlaybackResources.Lifetime.Active) break;\n", prepare);
        Assert.Contains("Volatile.Write(ref _state, result == 0 ? Idle : Done);", prepare);
        // The compile and its device stay off the UI thread and below it.
        Assert.Contains("new Thread(() => Run(", prepare);
        Assert.Contains("Priority = ThreadPriority.BelowNormal", prepare);
    }
}
