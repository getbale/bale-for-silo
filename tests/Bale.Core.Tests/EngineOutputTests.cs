using static Bale.Core.Tests.FilmOpeningTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// Owner's bit-depth rule: work at source depth, deliver at display depth (AGENTS.md). The rule by itself is tested in Rust
/// (native/bale-core/tests/fixtures/film-rules.json).
/// </summary>
public sealed class EngineOutputTests
{
    [Fact]
    public void EveryEngineOpenPassesThePolicyTarget()
    {
        var media = Read("PlayerPage.Media.cs.txt");
        Assert.Contains("DisplayHdrOutput.CurrentRawSize(), DisplayHdrOutput.CurrentBitsPerPixel(), console", media);
        Assert.Contains("ConsoleToneMapRuntime.SupportsP010, ConsoleToneMapRuntime.SupportsDownscale, ConsoleToneMapRuntime.SupportsSdrDownscale,\n            ConsoleToneMapRuntime.SupportsDitheredNv12,", media);
        // Decided once for the mount: the stage depth key, the guards and the engine share it.
        foreach (var (dithers, depth) in new[] { (true, "8"), (false, null) })
        foreach (var film in new[] { "hevc hdr10 4k", "av1 hdr10 4k", "av1 4k 60" })
        {
            var opening = Open(film: film, change: on => on with { Console = on.Console with { StageDitheredNv12 = dithers } });
            Assert.Equal(depth, Option(opening, "bale_tonemap_output_depth"));
            Assert.Equal(dithers, opening.Source!.Guard?.Stage?.Nv12Requested ?? opening.Source.Guard!.Rav1g!.Nv12Requested);
            Assert.Contains(opening.Engine.Lines, line => line.Contains(dithers ? "frames=nv12" : "frames=p010"));
        }
        Assert.DoesNotContain("until rav1g is stable", File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "PlayerPage.Media.cs.txt")));
        // That the engine gets the target: native/bale-native/src/film (parts.rs, engine.rs).
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
