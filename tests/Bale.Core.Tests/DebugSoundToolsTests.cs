namespace Bale.Core.Tests;

/// <summary>
/// The debug server's tools for sound (native/bale-app/src/debug_server: audio_probe.rs, audio_out.rs, audio_tap.rs) as the script and
/// CI know them. What they answer is tested there, and what bale_gpu does for them in native/bale-gpu.
/// </summary>
public class DebugSoundToolsTests
{
    [Fact]
    public void TheirRoutesAreListed()
    {
        Assert.Contains("GET /audio-probe, GET /audio-out-test?seconds=5&tone=440, GET /audio-out-test?variants=1,", DebugRoutes.All);
        Assert.Contains("GET /audio-tap?point={pre|post}&action={arm|state|stop|take|disarm}&seconds=1..30&part={wav|log}, POST /audio-tap?effect={on|off},", DebugRoutes.All);
        Assert.Contains("/audio-out-test", DebugRoutes.KeysOnce);
        Assert.Contains("/audio-tap", DebugRoutes.KeysOnce);
    }

    [Fact]
    public void ScriptAndPackagedDllChecksKnowTheProbe()
    {
        var script = Read("bale-debug.sh");
        Assert.Contains("#   scripts/bale-debug.sh audio-probe ", script);
        Assert.Contains("  audio-probe)\n", script);
        Assert.Contains("curl --fail-with-body -sS --max-time 15 \"$BASE/audio-probe\"", script);
        var workflow = Read("ci.yml.txt");
        Assert.Contains("'bale_gpu_d3d11_probe', 'bale_gpu_audio_probe',", workflow);
        Assert.Contains("if ($dependents -match '(?i)mmdevapi\\.dll') { throw 'bale_gpu.dll must not import mmdevapi.dll' }", workflow);
    }

    [Fact]
    public void ScriptAndPackagedDllChecksKnowTheOutput()
    {
        var script = Read("bale-debug.sh");
        Assert.Contains("#   scripts/bale-debug.sh audio-out-test [seconds] [freq] ", script);
        Assert.Contains("#   scripts/bale-debug.sh audio-out-test variants ", script);
        Assert.Contains("  audio-out-test)\n", script);
        var workflow = Read("ci.yml.txt");
        foreach (var export in new[] { "abi_version", "create", "write", "start", "pause", "flush", "sync", "stats", "format", "destroy", "init_variants" })
            Assert.Contains($"'bale_audio_out_{export}'", workflow);
        Assert.Contains("if ($dependents -match '(?i)avrt\\.dll') { throw 'bale_gpu.dll must not import avrt.dll' }", workflow);
    }

    [Fact]
    public void ScriptSavesWavAndJsonAndDisarms()
    {
        var script = Read("bale-debug.sh");
        Assert.Contains("#   scripts/bale-debug.sh audio-tap {pre|post} <seconds> <out-prefix> ", script);
        Assert.Contains("#   scripts/bale-debug.sh audio-tap effect {on|off} ", script);
        var start = script.IndexOf("  audio-tap)\n", StringComparison.Ordinal);
        Assert.True(start >= 0);
        var command = script[start..script.IndexOf("\n    ;;\n", start, StringComparison.Ordinal)];
        XboxSource.InOrder(command, "'action=arm'", "'action=state'", "'part=log' > \"$audio_tap_prefix.json\"",
            "'part=wav' > \"$audio_tap_prefix.wav\"", "'action=disarm'");
        Assert.Contains("[[ \"$#\" -eq 4 && \"$2\" =~ ^(pre|post)$ && \"$3\" =~ ^([1-9]|[12][0-9]|30)$ && -n \"$4\" ]]", command);
    }

    [Fact]
    public void PackagedDllChecksSplitWriterAndAppExports()
    {
        var workflow = Read("ci.yml.txt");
        Assert.Contains("'bale_audio_tap_abi_version', 'bale_audio_tap_armed', 'bale_audio_tap_write', 'bale_audio_tap_event',", workflow);
        Assert.Contains("'bale_audio_tap_arm', 'bale_audio_tap_state', 'bale_audio_tap_stop', 'bale_audio_tap_take_wav', 'bale_audio_tap_take_log',", workflow);
        Assert.Contains("'bale_audio_tap_disarm', 'bale_audio_tap_effect')", workflow);
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
