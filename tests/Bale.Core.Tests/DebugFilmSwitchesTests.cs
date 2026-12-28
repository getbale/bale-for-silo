namespace Bale.Core.Tests;

/// <summary>
/// What scripts/bale-debug.sh sends for the switches of a film's decoders, picture and frames. What becomes of it is Rust's
/// (native/bale-app/src/debug_server/tests/film_switches.rs and ffmpeg_tune/tests.rs).
/// </summary>
public class DebugFilmSwitchesTests
{
    private static string Read(string name) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, name)).ReplaceLineEndings("\n");

    [Theory]
    [InlineData("frame-log", "on|off", "mode", true)]
    [InlineData("engine-target", "auto|default|bgra|rgb10|fp16", "mode", false)]
    [InlineData("output-depth", "display|source", "mode", false)]
    [InlineData("av1-decoder", "dav1d|rav1g", "mode", false)]
    [InlineData("av1-claim", "1080|2160|2160-dav1d", "height", true)]
    public void TheScriptSetsASwitchByItsWords(string command, string words, string key, bool isListed)
    {
        Assert.Contains("/" + command, DebugRoutes.KeysOnce);
        Assert.Equal(isListed, DebugRoutes.All.Contains($"GET /{command}, POST /{command}?{key}={{", StringComparison.Ordinal));
        var script = Read("bale-debug.sh");
        var handler = script[script.IndexOf($"\n  {command})\n", StringComparison.Ordinal)..];
        handler = handler[..handler.IndexOf("\n    ;;", StringComparison.Ordinal)];
        Assert.Contains($"! \"$2\" =~ ^({words})$", handler);
        Assert.Contains($"curl --fail-with-body -sS --max-time 5 \"$BASE/{command}\"", handler);
        Assert.Contains($"-X POST -G \"$BASE/{command}\" --data-urlencode \"{key}=$2\"", handler);
    }

    [Fact]
    public void TheScriptsHelpNamesTheWords()
    {
        var script = Read("bale-debug.sh");
        Assert.Contains("#   scripts/bale-debug.sh frame-log [on|off]", script);
        Assert.Contains("scripts/bale-debug.sh av1-claim [1080|2160|2160-dav1d]", script);
        Assert.Contains("[white=nits|default]", script);
        Assert.Contains("grain=default: GPU (d3d11 default); on/dav1d: dav1d", script);
        Assert.Contains("software mode uses CPU buffers and GPU grain on D3D11", script);
    }

    /// <summary><c>ffmpeg-tune</c> asks for the wrapper's version before it takes some words, so the app must know the one it has.</summary>
    [Fact]
    public void TheWrappersVersionIsThatOfThePackage()
    {
        var package = System.Xml.Linq.XDocument.Parse(Read("Bale.Xbox.csproj.txt")).Descendants("PackageReference")
            .Single(p => p.Attribute("Include")!.Value == "FFmpegInteropX.UWP.Lib").Attribute("Version")!.Value.Trim('[', ']');
        using var pin = System.Text.Json.JsonDocument.Parse(Read("ffmpeginteropx-wrapper.json"));
        Assert.Equal(Bale.Xbox.Services.FfmpegWrapperVersion.Value, pin.RootElement.GetProperty("version").GetString());
        Assert.Equal(Bale.Xbox.Services.FfmpegWrapperVersion.Value, package);
    }
}
