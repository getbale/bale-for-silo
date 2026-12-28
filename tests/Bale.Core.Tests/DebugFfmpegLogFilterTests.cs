using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public class DebugFfmpegLogFilterTests
{
    [Theory]
    [InlineData(null)]
    [InlineData("")]
    [InlineData("Bale")]
    [InlineData("BaleD3D11 upload")]
    [InlineData("bale D3D11 upload")]
    [InlineData("BALE D3D11 upload")]
    [InlineData(" Bale D3D11 upload")]
    [InlineData("\nBale D3D11 upload")]
    [InlineData("[ffmpeg] Bale D3D11 upload")]
    [InlineData("Opening private media input")]
    [InlineData("HTTP request headers")]
    [InlineData("D3D11 decoder pool")]
    [InlineData(" D3D11 decoder pool: 8 surfaces")]
    public void DropsEveryMessageWithoutTheExactPrefix(string? message)
    {
        Assert.Null(DebugFfmpegLogFilter.Message(message));
    }

    [Theory]
    [InlineData("Bale D3D11 upload active.", "ffmpeg: Bale D3D11 upload active.")]
    [InlineData("Bale D3D11 upload Map failed (hr=0x80070057).\n", "ffmpeg: Bale D3D11 upload Map failed (hr=0x80070057).")]
    [InlineData("Bale D3D11 upload Processed index=1.\r\n\r\n", "ffmpeg: Bale D3D11 upload Processed index=1.")]
    [InlineData("Bale compressed colour info: transfer=16 primaries=9 matrix=9 range=1 hdr=1\n", "ffmpeg: Bale compressed colour info: transfer=16 primaries=9 matrix=9 range=1 hdr=1")]
    [InlineData("Bale diagnostic \n", "ffmpeg: Bale diagnostic ")]
    [InlineData("D3D11 decoder pool: 8 surfaces 3840x2176 (stream buffer 5, FFmpeg default 20)\n", "ffmpeg: D3D11 decoder pool: 8 surfaces 3840x2176 (stream buffer 5, FFmpeg default 20)")]
    public void ForwardsBaleDiagnosticsWithATagAndOnlyTrimsTrailingNewlines(string message, string expected)
    {
        Assert.Equal(expected, DebugFfmpegLogFilter.Message(message));
    }

    [Fact]
    public void BothSourcePathsShareAnExceptionSafeAotProviderThatIsAbsentFromProduction()
    {
        foreach (var file in new[] { "xbox-src/PlayerPage.Host.cs", "DebugFfmpegSource.cs.txt" })
        {
            var source = Read(file);
            Assert.Contains("FfmpegLogging.Configure();", source);
            Assert.DoesNotContain("SetLogProvider", source);
        }
        var logging = Read("FfmpegLogging.cs.txt");
        var debugStart = logging.IndexOf("#if DEBUG_SERVER", StringComparison.Ordinal);
        var productionStart = logging.IndexOf("#else", debugStart, StringComparison.Ordinal);
        var end = logging.IndexOf("#endif", productionStart, StringComparison.Ordinal);
        Assert.Contains("FFmpegInteropLogging.SetLogLevel(LogLevel.Info);", logging[debugStart..productionStart]);
        Assert.Contains("FFmpegInteropLogging.SetLogProvider(new DebugFfmpegLogProvider());", logging[debugStart..productionStart]);
        Assert.Contains("FFmpegInteropLogging.SetLogProvider(null);", logging[productionStart..end]);
        Assert.DoesNotContain("DebugFfmpegLogProvider", logging[productionStart..end]);
        Assert.Contains("#if DEBUG_SERVER\n// Partial", logging);
        Assert.Contains("internal sealed partial class DebugFfmpegLogProvider : ILogProvider", logging);
        Assert.Contains("public void Log(LogLevel level, string message)", logging);
        Assert.Contains("try\n        {\n            // The debug rav1g switch reads which decoder the open used from the fork's fixed lines.\n"
            + "            DebugRav1gLog.Observe(message);\n"
            + "            DebugDecoderLog.Observe(message);\n"
            + "            if (DebugFfmpegLogFilter.Message(message) is { } safe) Bale.Xbox.Services.Log.Info(safe);\n        }\n        catch", logging);
        Assert.DoesNotContain("Log.Error", logging);
        Assert.DoesNotContain("Dispatcher", logging);
        Assert.DoesNotContain("ex.Message", logging);
    }

    [Fact]
    public void DebugBuildsInstallTheProviderAtLaunchBeforeAnyPrewarm()
    {
        var app = Read("App.cs.txt");
        var debugStart = app.IndexOf("#if DEBUG_SERVER\n        if (_debugServer is null)", StringComparison.Ordinal);
        var end = app.IndexOf("#endif", debugStart, StringComparison.Ordinal);
        Assert.True(debugStart >= 0);
        var block = app[debugStart..end];
        Assert.True(block.IndexOf("FfmpegLogging.Configure();", StringComparison.Ordinal)
            < block.IndexOf("_debugServer = new DebugServer();", StringComparison.Ordinal));
        Assert.Equal(1, app.Split("FfmpegLogging.Configure();").Length - 1);
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
