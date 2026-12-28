using System.Globalization;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using FFmpegInteropX;

namespace Bale.Core.Tests;

public sealed class DebugFfmpegInputTuningTests : IDisposable
{
    private readonly DebugFfmpegInputTuning _previous = DebugFfmpegInputTuning.Current;

    public DebugFfmpegInputTuningTests() => Set(new());
    public void Dispose() => Set(_previous);

    [Fact]
    public void DefaultsKeepReleaseSettingsAndDescribeOnlyOverrides()
    {
        Assert.Equal(new DebugFfmpegInputTuning(), DebugFfmpegInputTuning.Current);
        Assert.Equal("readahead=default readsize=default prefetch=default", DebugFfmpegInputTuning.Current.Description);
        Assert.Contains("default restores the release setting (buffer=1000 for software video;", DebugFfmpegInputTuning.Usage);
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string>(), out var current));
        Assert.Same(DebugFfmpegInputTuning.Current, current);
    }

    [Fact]
    public void FastSeekTakesOnOffOrDefaultAndReachesTheWrapperConfig()
    {
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["fastseek"] = "off" }, out var off));
        Assert.False(off.FastSeek);
        Assert.Equal("readahead=default readsize=default prefetch=default fastseek=off", off.Description);
        foreach (var invalid in new[] { "OFF", "", "0", "false", "exact" })
            Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["fastseek"] = invalid }, out _));
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["fastseek"] = "default" }, out var cleared));
        Assert.Null(cleared.FastSeek);
        Assert.Contains("[fastseek=on|off|default]", DebugFfmpegInputTuning.Usage);
        var source = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "FfmpegSource.cs.txt"));
        Assert.Contains("if (tuning.FastSeek is { } fastSeek) config.General.FastSeek = fastSeek;", source);
    }

    [Fact]
    public void OpenAtTakesFourWaysOrDefault()
    {
        foreach (var (value, way) in new[] { ("window", DebugOpenAt.Window), ("exact", DebugOpenAt.Exact), ("seek", DebugOpenAt.Seek), ("off", DebugOpenAt.Off) })
        {
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["openat"] = value }, out var set));
            Assert.Equal(way, set.OpenAt);
            Assert.EndsWith(" openat=" + value, set.Description);
        }
        foreach (var invalid in new[] { "on", "", "0", "1", "Window", "exact,off" })
            Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["openat"] = invalid }, out _));
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["openat"] = "default" }, out var cleared));
        Assert.Null(cleared.OpenAt);
        Assert.Contains("[openat=window|exact|seek|off|default]", DebugFfmpegInputTuning.Usage);
    }

    [Fact]
    public void DecoderPoolTakesStreamFfmpegOrDefaultAndReachesTheWrapperOption()
    {
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["pool"] = "stream" }, out var stream));
        Assert.True(stream.DecoderPoolFromStream);
        Assert.EndsWith(" pool=stream", stream.Description);
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["pool"] = "ffmpeg" }, out var ffmpeg));
        Assert.False(ffmpeg.DecoderPoolFromStream);
        foreach (var invalid in new[] { "on", "", "1", "Stream" })
            Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["pool"] = invalid }, out _));
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["pool"] = "default" }, out var cleared));
        Assert.Null(cleared.DecoderPoolFromStream);
        Assert.Contains("[pool=stream|ffmpeg|default]", DebugFfmpegInputTuning.Usage);
        var source = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "FfmpegSource.cs.txt"));
        Assert.Contains("var pool = tuning.DecoderPoolFromStream ?? codec is \"hevc\" or \"h264\" or \"vp9\";", source);
        Assert.Contains("config.FFmpegOptions[\"bale_d3d11va_pool_from_stream\"] = pool ? \"1\" : \"0\";", source);
        // Release default (2026-11-24): hardware-decoded HEVC/H.264/VP9 ask for stream-sized pools outside DEBUG_SERVER too.
        Assert.Contains("if (!route.SoftwareVideo && route.VideoCodec is \"hevc\" or \"h264\" or \"vp9\")", source);
        Assert.Contains("route.VideoCodec is not (\"hevc\" or \"vp9\" or \"h264\")", source);
    }

    [Fact]
    public void SdrWhiteTakes80To400OrDefaultAndKeepsTheOtherOverrides()
    {
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["prio"] = "2" }, out _));
        foreach (var (value, nits) in new[] { ("80", 80), ("400", 400), ("150", 150), ("0250", 250) })
        {
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["white"] = value }, out var set));
            Assert.Equal(nits, set.SdrWhiteNits);
            Assert.Equal(2, set.DecodeThreadPriority);
            Assert.EndsWith(" prio=2 white=" + nits.ToString(CultureInfo.InvariantCulture), set.Description);
        }
        var before = DebugFfmpegInputTuning.Current;
        // The fork treats 1-79 as 80 and refuses more than 400, so the override takes exactly 80-400.
        foreach (var invalid in new[] { "79", "401", "0", "-80", "+80", " 80", "80 ", "80.0", "8e1", "0x50", "", "DEFAULT", "2147483648" })
        {
            Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["prio"] = "1", ["white"] = invalid }, out var rejected), invalid);
            Assert.Same(before, rejected);
            Assert.Same(before, DebugFfmpegInputTuning.Current);
        }
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["white"] = "default" }, out var cleared));
        Assert.Null(cleared.SdrWhiteNits);
        Assert.DoesNotContain("white=", cleared.Description);
        Assert.Equal(2, cleared.DecodeThreadPriority);
        Assert.Contains("[white=80..400|default]", DebugFfmpegInputTuning.Usage);
        // Applied after the other overrides, so it wins over the device setting (SdrBrightnessTests covers the result).
        var source = Read("FfmpegSource.cs.txt");
        Assert.True(source.IndexOf("ApplyInputTuning(config, tuning, softwareVideo, route.VideoCodec);", StringComparison.Ordinal)
            < source.IndexOf("if (tuning.SdrWhiteNits is { } white) sdrWhiteNits = white;", StringComparison.Ordinal));
        Assert.Contains("white=80..400|default", Read("DebugServer.cs.txt"));
        Assert.Contains("[white=nits|default]", Read("bale-debug.sh"));
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["prio"] = "default" }, out _));
    }

    [Fact]
    public void BufferTimeIsBoundedMillisecondsAndDescribedOnlyWhenSet()
    {
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["buffer"] = "1500" }, out var set));
        Assert.Equal(1500, set.BufferMs);
        Assert.Equal("readahead=default readsize=default prefetch=default buffer=1500", set.Description);
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["buffer"] = "0" }, out var zero));
        Assert.Equal(0, zero.BufferMs);
        Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["buffer"] = "5001" }, out _));
        Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["buffer"] = "-1" }, out _));
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["buffer"] = "default" }, out var cleared));
        Assert.Null(cleared.BufferMs);
        Assert.Equal("readahead=default readsize=default prefetch=default", cleared.Description);
    }

    [Fact]
    public void BufferTimeIsAppliedAfterItemCreationWithOnlyTheOverrideDebugGuarded()
    {
        var player = Read("PlayerPage.Media.cs.txt");
        Assert.Contains("int? bufferOverrideMs = rav1gRoute ? rav1g.BufferMs : null;\n                var softwareVideo = media.Route.SoftwareVideo;\n#if DEBUG_SERVER\n                bufferOverrideMs = attempt.FfmpegTuning.BufferMs ?? bufferOverrideMs;\n                softwareVideo = media.SoftwareVideo;\n#endif\n                if (SoftwareDecodeTuning.BufferTimeMs(softwareVideo, bufferOverrideMs,\n                        media.Route.VideoWidth, media.Route.VideoHeight) is { } bufferMs)", player);
        var item = player.IndexOf("media.Item = media.FfmpegSource.CreateMediaPlaybackItem();", StringComparison.Ordinal);
        var buffering = player.IndexOf("if (SoftwareDecodeTuning.BufferTimeMs(", StringComparison.Ordinal);
        Assert.True(item >= 0 && buffering > item);
        Assert.Contains("var mss = media.FfmpegSource.GetMediaStreamSource();\n                    if (mss is null)", player);
        Assert.Contains("mss.BufferTime = TimeSpan.FromMilliseconds(bufferMs);", player);
        Assert.Contains("Log.Info($\"player: FFmpeg MediaStreamSource BufferTime={bufferMs} ms\");", player);
    }

    [Fact]
    public void UpdatesPublishImmutableSnapshotsAndOmittedKeysKeepTheirOverrides()
    {
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string>
        {
            ["prefetch"] = "8", ["readahead"] = "on", ["readsize"] = "65536",
        }, out var captured));
        Assert.Equal(new DebugFfmpegInputTuning(true, 65536, 8), captured);
        Assert.Equal("readahead=on readsize=65536 prefetch=8", captured.Description);
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["readsize"] = "1048576", ["readahead"] = "off" }, out var next));
        Assert.Equal(new DebugFfmpegInputTuning(false, 1048576, 8), next);
        Assert.Equal(new DebugFfmpegInputTuning(true, 65536, 8), captured);
        Assert.NotSame(captured, next);
        Assert.Same(next, DebugFfmpegInputTuning.Current);
    }

    [Fact]
    public void EachKeyCanBeClearedWithoutResettingTheOtherKeys()
    {
        Set(new(true, 65536, 8));
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["readahead"] = "default" }, out var first));
        Assert.Equal(new DebugFfmpegInputTuning(null, 65536, 8), first);
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["readsize"] = "default", ["prefetch"] = "default" }, out var cleared));
        Assert.Equal(new DebugFfmpegInputTuning(), cleared);
    }

    [Theory]
    [InlineData("16384", "2")]
    [InlineData("1048576", "16")]
    [InlineData("065536", "08")]
    public void NumericBoundsAreInclusiveAndParsedAsInvariantDecimal(string size, string prefetch)
    {
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["readsize"] = size, ["prefetch"] = prefetch }, out var current));
        Assert.Equal(int.Parse(size, CultureInfo.InvariantCulture), current.ReadSize);
        Assert.Equal(int.Parse(prefetch, CultureInfo.InvariantCulture), current.Prefetch);
    }

    [Theory]
    [InlineData("readahead", "true")]
    [InlineData("readahead", "ON")]
    [InlineData("readahead", "")]
    [InlineData("readsize", "16383")]
    [InlineData("readsize", "1048577")]
    [InlineData("readsize", "-16384")]
    [InlineData("readsize", "+16384")]
    [InlineData("readsize", "16KB")]
    [InlineData("readsize", "16,384")]
    [InlineData("readsize", " 16384")]
    [InlineData("readsize", "18446744073709551616")]
    [InlineData("readsize", "")]
    [InlineData("prefetch", "1")]
    [InlineData("prefetch", "17")]
    [InlineData("prefetch", "2.0")]
    [InlineData("hdr", "ON")]
    [InlineData("hdr", "")]
    [InlineData("hdr", "true")]
    [InlineData("hdr", "1")]
    [InlineData("hdr", "pretend")]
    [InlineData("decoder", "AUTO")]
    [InlineData("decoder", "Automatic")]
    [InlineData("decoder", "d3d11")]
    [InlineData("decoder", "1")]
    [InlineData("decoder", "")]
    [InlineData("decoder", " auto")]
    [InlineData("decoder", "system ")]
    [InlineData("unknown", "1")]
    public void InvalidUpdatesAreAtomicAndNeverChangeTheCurrentOverride(string key, string value)
    {
        Set(new(false, 65536, 4));
        var before = DebugFfmpegInputTuning.Current;
        var options = new Dictionary<string, string> { ["readahead"] = "on", ["readsize"] = "1048576", ["prefetch"] = "16" };
        options[key] = value;
        Assert.False(DebugFfmpegInputTuning.TrySet(options, out var current));
        Assert.Same(before, current);
        Assert.Same(before, DebugFfmpegInputTuning.Current);
    }

    [Theory]
    [InlineData("on", true)]
    [InlineData("off", false)]
    public void HdrOverridesUseTheProbeParserAndAreCapturedUntilExplicitlyCleared(string value, bool enabled)
    {
        Set(new(ReadAhead: true, DecodeAheadFrames: 8));
        var before = DebugFfmpegInputTuning.Current;
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["hdr"] = value }, out var captured));
        Assert.Equal(before with { HdrSupport = enabled }, captured);
        Assert.Contains(" hdr=" + value, captured.Description);
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["prefetch"] = "8" }, out var next));
        Assert.Equal(captured with { Prefetch = 8 }, next);
        Assert.Equal(enabled, next.HdrSupport);
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["hdr"] = "default" }, out var cleared));
        Assert.Equal(before with { Prefetch = 8 }, cleared);
        Assert.DoesNotContain("hdr=", cleared.Description);
        Assert.Equal(enabled, captured.HdrSupport);
        Assert.Null(before.HdrSupport);
    }

    [Theory]
    [InlineData("0", "0", "0", "0", "0")]
    [InlineData("64", "64", "2", "1", "16")]
    [InlineData("0008", "001", "001", "001", "003")]
    public void ForkOptionsUseInclusiveBoundsAndInvariantDescriptions(string ahead, string delay, string prio, string maxres, string dpb)
    {
        var previous = CultureInfo.CurrentCulture;
        try
        {
            CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("fr-FR");
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string>
            {
                ["delay"] = delay, ["prio"] = prio, ["ahead"] = ahead, ["dpb"] = dpb, ["maxres"] = maxres,
            }, out var tuning));
            var expected = new DebugFfmpegInputTuning(DecodeAheadFrames: int.Parse(ahead, CultureInfo.InvariantCulture),
                Dav1dMaxFrameDelay: int.Parse(delay, CultureInfo.InvariantCulture),
                DecodeThreadPriority: int.Parse(prio, CultureInfo.InvariantCulture), DecoderUseMaxResolution: int.Parse(maxres, CultureInfo.InvariantCulture),
                DecoderMaxDpbCount: int.Parse(dpb, CultureInfo.InvariantCulture));
            Assert.Equal(expected, tuning);
            Assert.Equal($"readahead=default readsize=default prefetch=default ahead={expected.DecodeAheadFrames} delay={expected.Dav1dMaxFrameDelay} prio={expected.DecodeThreadPriority} maxres={expected.DecoderUseMaxResolution} dpb={expected.DecoderMaxDpbCount}", tuning.Description);
        }
        finally { CultureInfo.CurrentCulture = previous; }
    }

    [Fact]
    public void ForkOptionsAreCapturedAndClearedIndependentlyWithoutResettingOtherOverrides()
    {
        Set(new(true, 65536, 8, 1500, 8, 1, 2));
        var captured = DebugFfmpegInputTuning.Current;
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["ahead"] = "default" }, out var first));
        Assert.Equal(captured with { DecodeAheadFrames = null }, first);
        Assert.DoesNotContain(" ahead=", first.Description);
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["delay"] = "default" }, out var third));
        Assert.Equal(new DebugFfmpegInputTuning(true, 65536, 8, 1500, DecodeThreadPriority: 2), third);
        Assert.Equal("readahead=on readsize=65536 prefetch=8 buffer=1500 prio=2", third.Description);
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["prio"] = "default" }, out var fourth));
        Assert.Equal(new DebugFfmpegInputTuning(true, 65536, 8, 1500), fourth);
        Assert.DoesNotContain("prio=", fourth.Description);
        Assert.Equal(new DebugFfmpegInputTuning(true, 65536, 8, 1500, 8, 1, 2), captured);
    }

    [Theory]
    [InlineData("ahead", 0, 64)]
    [InlineData("delay", 0, 64)]
    [InlineData("prio", 0, 2)]
    [InlineData("maxres", 0, 1)]
    [InlineData("dpb", 0, 16)]
    public void InvalidForkOptionUpdatesAreStrictAndAtomic(string key, int minimum, int maximum)
    {
        Set(new(false, 65536, 4, 1500, 8, 1, 1));
        var before = DebugFfmpegInputTuning.Current;
        foreach (var value in new[] { "-1", "+1", " 1", "1 ", "1.0", "1,0", "1e0", "0x1", "", "DEFAULT", "2147483648",
            (minimum - 1).ToString(CultureInfo.InvariantCulture), (maximum + 1).ToString(CultureInfo.InvariantCulture) })
        {
            var options = new Dictionary<string, string>
            {
                ["readahead"] = "on", ["buffer"] = "0", ["ahead"] = "64", ["delay"] = "64", ["prio"] = "2",
                ["maxres"] = "1", ["dpb"] = "16",
            };
            options[key] = value;
            Assert.False(DebugFfmpegInputTuning.TrySet(options, out var current), key + "=" + value);
            Assert.Same(before, current);
            Assert.Same(before, DebugFfmpegInputTuning.Current);
        }
    }

    [Theory]
    [InlineData("0")]
    [InlineData("1")]
    [InlineData("2")]
    public void PriorityUpdatesAndClearingPreserveOtherOverridesAndCapturedAttempts(string prio)
    {
        Set(new(true, 65536, 8, 1500, 8, 1));
        var captured = DebugFfmpegInputTuning.Current;
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["prio"] = prio }, out var set));
        Assert.Equal(captured with { DecodeThreadPriority = int.Parse(prio, CultureInfo.InvariantCulture) }, set);
        Assert.Contains(" prio=" + prio, set.Description);
        Assert.Null(captured.DecodeThreadPriority);
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["prio"] = "default" }, out var cleared));
        Assert.Equal(captured, cleared);
        Assert.DoesNotContain("prio=", cleared.Description);
    }

    [Theory]
    [InlineData("0", "0")]
    [InlineData("1", "3")]
    [InlineData("1", "16")]
    public void DecoderHintsAreCapturedAndClearedIndependentlyWithoutChangingOtherOverrides(string maxres, string dpb)
    {
        Set(new(true, 65536, 8, 1500, 8, 1, 2));
        var captured = DebugFfmpegInputTuning.Current;
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["maxres"] = maxres, ["dpb"] = dpb }, out var set));
        Assert.Equal(captured with
        {
            DecoderUseMaxResolution = int.Parse(maxres, CultureInfo.InvariantCulture),
            DecoderMaxDpbCount = int.Parse(dpb, CultureInfo.InvariantCulture),
        }, set);
        Assert.Contains(" maxres=" + maxres + " dpb=" + dpb, set.Description);
        Assert.Null(captured.DecoderUseMaxResolution);
        Assert.Null(captured.DecoderMaxDpbCount);
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["maxres"] = "default" }, out var first));
        Assert.Equal(set with { DecoderUseMaxResolution = null }, first);
        Assert.DoesNotContain("maxres=", first.Description);
        Assert.Contains(" dpb=" + dpb, first.Description);
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dpb"] = "default" }, out var cleared));
        Assert.Equal(captured, cleared);
        Assert.DoesNotContain("dpb=", cleared.Description);
        Assert.Equal(int.Parse(maxres, CultureInfo.InvariantCulture), set.DecoderUseMaxResolution);
        Assert.Equal(int.Parse(dpb, CultureInfo.InvariantCulture), set.DecoderMaxDpbCount);
    }

    [Fact]
    public void AppliedValuesHaveCompactInvariantTextAndExplicitReadAheadCaps()
    {
        Assert.Equal(64L * 1024 * 1024, DebugFfmpegInputTuning.ReadAheadCapBytes);
        Assert.Equal(TimeSpan.FromSeconds(30), DebugFfmpegInputTuning.ReadAheadCapDuration);
        var previousCulture = CultureInfo.CurrentCulture;
        try
        {
            CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("fr-FR");
            Assert.Equal("on · 64 MiB / 30 s", DebugFfmpegInputTuning.ReadAheadText(true,
                DebugFfmpegInputTuning.ReadAheadCapBytes, DebugFfmpegInputTuning.ReadAheadCapDuration));
            Assert.Equal("off · 64 MiB / 30.5 s", DebugFfmpegInputTuning.ReadAheadText(false,
                DebugFfmpegInputTuning.ReadAheadCapBytes, TimeSpan.FromSeconds(30.5)));
            Assert.Equal("65536 B · older reader, prefetch=8", DebugFfmpegInputTuning.StreamReadsText(65536, 8));
        }
        finally { CultureInfo.CurrentCulture = previousCulture; }
    }

    [Fact]
    public void OnlyDebugSessionsApplyTheCapturedOverrideAndLogEffectiveValuesOnce()
    {
        var tuning = Read("DebugFfmpegInputTuning.cs.txt");
        Assert.StartsWith("#if DEBUG_SERVER", tuning);
        Assert.DoesNotContain("Settings", tuning);
        Assert.DoesNotContain("Storage", tuning);
        var production = DebugFfmpegDecoderTests.ProductionSource();
        // Production sets only exact seeks on General (2026-11-16); input experiments stay debug-only.
        Assert.Equal(1, System.Text.RegularExpressions.Regex.Count(production, @"config\.General\.\w+ ="));
        Assert.Contains("config.General.FastSeek = route.SoftwareVideo;", production);
        Assert.Contains("if (route.DolbyVision7BaseLayer && !route.ConsoleToneMap) config.Video.HdrSupport = HdrSupport.Enabled", production);
        Assert.DoesNotContain("bale_decode_thread_priority", production);
        var settings = new DebugFfmpegInputTuning(true, 65536, 8, DecodeAheadFrames: 12,
            Dav1dMaxFrameDelay: 3, DecodeThreadPriority: 1, HdrSupport: true);
        var config = FfmpegSource.Configuration(new(true, true, "av1", "aac", 0, 1920, 1080), settings);
        Assert.True(config.General.ReadAheadBufferEnabled);
        Assert.Equal(DebugFfmpegInputTuning.ReadAheadCapBytes, config.General.ReadAheadBufferSize);
        Assert.Equal(DebugFfmpegInputTuning.ReadAheadCapDuration, config.General.ReadAheadBufferDuration);
        Assert.Equal(65536u, config.General.FileStreamReadSize);
        Assert.Equal(HdrSupport.Enabled, config.Video.HdrSupport);
        Assert.Equal("12", config.FFmpegOptions["bale_decode_ahead_frames"]);
        Assert.Equal("3", config.FFmpegOptions["bale_dav1d_max_frame_delay"]);
        Assert.Equal("1", config.FFmpegOptions["bale_decode_thread_priority"]);
        Assert.Contains("public DebugFfmpegInputTuning FfmpegTuning { get; } = DebugFfmpegInputTuning.Current", Read("PlayerPage.cs.txt"));
        var player = Read("PlayerPage.Media.cs.txt");
        // Bale's older reader is a debug build's choice only: a release has the engine's.
        Assert.Contains("#if DEBUG_SERVER\n        return attempt.FfmpegTuning.Prefetch;\n#else\n        return null;\n#endif", File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", "PlayerPage.EarlyStream.cs")));
        Assert.Contains("FfmpegSource.Configuration(media.Route, attempt.FfmpegTuning, media.Rav1g,\n                    attempt.SdrWhiteNits, dolbyRoute)", player);
        Assert.Contains("prefetched.PrefetchBlocks", player);
        Assert.Contains("if (!attempt.FfmpegTuningLogged)", player);
        Assert.Contains("attempt.FfmpegTuningLogged = true", player);
        Assert.DoesNotContain("DebugFfmpegInputTuning.Current", player);
        Assert.DoesNotContain("ex.Message", player);
    }

    [Fact]
    public void DecoderHintsAreDebugOnlyAndAppliedOnlyToTheSystemVideoRoute()
    {
        var production = DebugFfmpegDecoderTests.ProductionSource();
        foreach (var option in new[] { "bale_decoder_use_max_resolution", "bale_decoder_max_dpb_count" })
            Assert.DoesNotContain(option, production);
        var tuning = new DebugFfmpegInputTuning(DecoderUseMaxResolution: 1, DecoderMaxDpbCount: 3);
        var config = FfmpegSource.Configuration(new(true, false, "hevc", "aac", 0, 1920, 1080), tuning);
        Assert.Equal("1", config.FFmpegOptions["bale_decoder_use_max_resolution"]);
        Assert.Equal("3", config.FFmpegOptions["bale_decoder_max_dpb_count"]);
        var software = FfmpegSource.Configuration(new(true, true, "av1", "aac", 0, 1920, 1080), tuning);
        Assert.DoesNotContain("bale_decoder_use_max_resolution", software.FFmpegOptions.Keys);
        Assert.DoesNotContain("bale_decoder_max_dpb_count", software.FFmpegOptions.Keys);
        Assert.Contains("maxres=0|1|default", DebugFfmpegInputTuning.Usage);
        Assert.Contains("dpb=0..16|default", DebugFfmpegInputTuning.Usage);
    }

    [Theory]
    [InlineData("on", "Dav1d", " grain=dav1d")]
    [InlineData("dav1d", "Dav1d", " grain=dav1d")]
    [InlineData("off", "Off", " grain=off")]
    public void FilmGrainOverrideIsCapturedAndClearedWithoutChangingOtherOverrides(string value, string expected, string description)
    {
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["prio"] = "2" }, out _));
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["grain"] = value }, out var set));
        Assert.Equal(expected, set.FilmGrain?.ToString());
        Assert.Equal(2, set.DecodeThreadPriority);
        Assert.EndsWith(" prio=2" + description, set.Description);
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["grain"] = "default" }, out var cleared));
        Assert.Null(cleared.FilmGrain);
        Assert.DoesNotContain("grain=", cleared.Description);
        Assert.Equal(3, SoftwareDecodeTuning.FilmGrainMode);
        Assert.Null(DebugFfmpegPlaytest.GrainOption(cleared.FilmGrain));
        foreach (var invalid in new[] { "OFF", "1", "", "true", "cpu" })
            Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["grain"] = invalid }, out _));
        Assert.Null(DebugFfmpegInputTuning.Current.FilmGrain);
    }

    [Fact]
    public void FilmGrainExportIsDebugOnlyAndAppliedOnlyToSoftwareVideo()
    {
        var production = DebugFfmpegDecoderTests.ProductionSource();
        Assert.DoesNotContain("DebugFfmpegPlaytest.GrainOption", production);
        var tuning = new DebugFfmpegInputTuning(FilmGrain: DebugFilmGrain.Off);
        var system = FfmpegSource.Configuration(new(true, false, "hevc", "aac", 0, 1920, 1080), tuning);
        Assert.DoesNotContain("bale_dav1d_export_film_grain", system.FFmpegOptions.Keys);
        var software = FfmpegSource.Configuration(new(true, true, "av1", "aac", 0, 1920, 1080), tuning);
        Assert.Equal("1", software.FFmpegOptions["bale_dav1d_export_film_grain"]);
        Assert.Contains("grain=dav1d|d3d11|off|on|default", DebugFfmpegInputTuning.Usage);
        Assert.Contains("config.FFmpegOptions[\"bale_film_grain_mode\"] = SoftwareDecodeTuning.FilmGrainMode.ToString(CultureInfo.InvariantCulture);", production);
        Assert.Equal(("bale_film_grain_mode", "0"), DebugFfmpegPlaytest.GrainOption(DebugFilmGrain.Dav1d));
        Assert.Contains("default=GPU (d3d11), on/dav1d=dav1d", DebugFfmpegInputTuning.Usage);
        Assert.Contains("production default=GPU, on/dav1d=dav1d", Read("DebugServer.cs.txt"));
        Assert.Contains("grain=default: GPU (d3d11 default); on/dav1d: dav1d", Read("bale-debug.sh"));
        Assert.Contains("software mode uses CPU buffers and GPU grain on D3D11", Read("bale-debug.sh"));
    }

    [Fact]
    public void SoftwareAv1UsesD3d11WithoutD3d12InProductionAndProbes()
    {
        var production = DebugFfmpegDecoderTests.ProductionSource();
        Assert.Contains("if (softwareVideo && route.VideoCodec == \"av1\")", production);
        Assert.Contains("ApplySoftwareVideo(config);", production);
        Assert.DoesNotContain("ZeroCopyRuntime.Register()", production);
        Assert.DoesNotContain("bale_d3d11_upload", production);
        Assert.DoesNotContain("bale_zero_copy", production);
        var probe = Read("DebugFfmpegSource.cs.txt");
        var shared = probe.IndexOf("if (mode == \"software\") FfmpegSource.ApplySoftwareVideo(config);", StringComparison.Ordinal);
        Assert.True(shared >= 0 && shared < probe.IndexOf("DebugFfmpegPlaytest.GrainOption(tuning.FilmGrain)", StringComparison.Ordinal));
        Assert.DoesNotContain("ZeroCopyRuntime", probe);
        Assert.DoesNotContain("DebugDav1dPathSwitch", probe);
        Assert.Contains("software AV1 uses D3D11 CPU output", DebugFfmpegInputTuning.Usage);
        var server = Read("DebugServer.cs.txt");
        Assert.Contains("FFmpeg tuning: {DebugFfmpegInputTuning.Current.Description}", server);
        Assert.Contains("FFmpeg tuning: {tuning.Description}", server);
    }

    [Theory]
    [InlineData("sws", "4")]
    [InlineData("upload", "6")]
    [InlineData("upload", "default")]
    [InlineData("uploadfault", "5")]
    [InlineData("repack", "on")]
    [InlineData("zerocopy", "off")]
    [InlineData("grain", "cpu")]
    public void RemovedSoftwareFallbackKnobsAreRejectedAtomically(string key, string value)
    {
        Set(new(DecodeAheadFrames: 8, FilmGrain: DebugFilmGrain.Off));
        var captured = DebugFfmpegInputTuning.Current;
        Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["prio"] = "1", [key] = value }, out var rejected));
        Assert.Same(captured, rejected);
        Assert.Same(captured, DebugFfmpegInputTuning.Current);
        foreach (var text in new[] { "sws=", "upload=", "uploadfault=", "repack=", "zerocopy=", "cpu" })
            Assert.DoesNotContain(text, DebugFfmpegInputTuning.Usage);
    }

    [Fact]
    public void PlayerSharesTheSoftwareDeviceGateWithDisplayMatchingWithoutD3d12()
    {
        // The gate lives in the claims helper the player shares with Auto's display matching.
        var claims = Read("PlaybackClaims.cs.txt");
        Assert.Contains("private static bool SoftwareVideo() => DeviceIdentity.SoftwareVideoSupported;", claims);
        Assert.DoesNotContain("ZeroCopyRuntime.Register()", claims);
        Assert.Contains("SoftwareDecodePolicy.ForSoftwareVideo(capabilities, softwareVideo)", claims);
        Assert.Contains("SoftwareDecodePolicy.ForSoftwareVideo(claims, softwareVideo)", claims);
        Assert.Contains("var softwareVideo = SoftwareVideo();", claims);
        Assert.DoesNotContain("#if", claims);
        var player = Read("PlayerPage.cs.txt");
        var detect = player.IndexOf("var capabilities = await DetectClaimsAsync(attempt);", StringComparison.Ordinal);
        var build = player.IndexOf("PlaybackStart.Of(request.Detail", StringComparison.Ordinal);
        Assert.True(detect >= 0 && build > detect);
    }

    [Fact]
    public void StatsAndWhereShareTheAppliedValuesAndRangeWaitCounters()
    {
        var stats = Read("PlayerPage.Stats.cs.txt");
        foreach (var text in new[] { "(\"Stream waits\",", "SupportsRanges: true", "stream.DemandWaits", "stream.MaxDemandWaitTime.TotalMilliseconds",
            "stream.DemandWaitTime.TotalMilliseconds", "(\"Read-ahead\", media?.FfmpegReadAhead", "(\"Stream reads\", media?.FfmpegStreamReads" })
            Assert.Contains(text, stats);
        Assert.True(stats.IndexOf("(\"Late frames\",", StringComparison.Ordinal) < stats.IndexOf("(\"Stream waits\",", StringComparison.Ordinal));
        var server = Read("DebugServer.cs.txt");
        Assert.StartsWith("#if DEBUG_SERVER", server);
        Assert.Contains("case (\"GET\", \"/ffmpeg-tune\"):", server);
        Assert.Contains("case (\"POST\", \"/ffmpeg-tune\"):", server);
        Assert.Contains("DebugFfmpegInputTuning.TrySet(query, out var tuning, out var tuningError)", server);
        Assert.Contains("foreach (var (label, value) in player.DebugStatsRows)", server);
    }

    [Theory]
    [InlineData("auto", "Auto")]
    [InlineData("system", "System")]
    [InlineData("software", "Software")]
    public void DecoderOverrideIsCapturedPreservedAndClearedIndependently(string value, string expected)
    {
        Set(new(ReadAhead: true, DecodeAheadFrames: 8));
        var before = DebugFfmpegInputTuning.Current;
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["decoder"] = value }, out var captured));
        Assert.Equal(expected, captured.Decoder?.ToString());
        Assert.Equal(value, captured.DecoderOverride);
        Assert.Contains(" decoder=" + value, captured.Description);
        Assert.Null(before.Decoder);
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["hdr"] = "on" }, out var next));
        Assert.Equal(captured.Decoder, next.Decoder);
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["decoder"] = "default" }, out var cleared));
        Assert.Equal(before with { HdrSupport = true }, cleared);
        Assert.Equal("default", cleared.DecoderOverride);
        Assert.Null(cleared.Decoder);
        Assert.Equal(expected, captured.Decoder?.ToString());
        Assert.Contains("decoder=auto|system|software|default", DebugFfmpegInputTuning.Usage);
    }

    [Fact]
    public void ToneMapEndpointGateIsAtomicAndReturnsAClearError()
    {
        Set(new(ReadAhead: true));
        var before = DebugFfmpegInputTuning.Current;
        var supported = DebugFfmpegToneMap.Supported(FfmpegWrapperVersion.Value);
        var request = new Dictionary<string, string> { ["tonemap"] = "bt2390", ["decoder"] = "auto", ["buffer"] = "1500" };
        Assert.Equal(supported, DebugFfmpegInputTuning.TrySet(request, out var next, out var error));
        if (supported)
        {
            Assert.Null(error);
            Assert.Equal(DebugToneMap.Bt2390, next.ToneMap);
            Assert.Same(next, DebugFfmpegInputTuning.Current);
            Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["decoder"] = "software" }, out _, out error));
            Assert.Contains("requires decoder=auto", error);
        }
        else
        {
            Assert.Contains("2.1.0-bale.25", error);
            Assert.Same(before, next);
            Assert.Same(before, DebugFfmpegInputTuning.Current);
        }
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["tonemap"] = "default", ["decoder"] = "default" }, out _));
    }

    [Fact]
    public void ColorInfoEndpointPublishesCapturedTuningAndRejectsInvalidUpdatesAtomically()
    {
        Set(new(ReadAhead: true));
        var before = DebugFfmpegInputTuning.Current;
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["colorinfo"] = "on" }, out var captured, out var error));
        Assert.Null(error);
        Assert.Null(before.ColorInfo);
        Assert.True(captured.ColorInfo);
        Assert.Same(captured, DebugFfmpegInputTuning.Current);
        Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["buffer"] = "1500", ["colorinfo"] = "invalid" }, out var rejected, out error));
        Assert.Same(captured, rejected);
        Assert.Same(captured, DebugFfmpegInputTuning.Current);
        Assert.Contains("colorinfo=on|off|default", error);
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["decoder"] = "system", ["colorinfo"] = "off" }, out var next));
        Assert.False(next.ColorInfo);
        Assert.True(captured.ColorInfo);
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["colorinfo"] = "default" }, out var cleared));
        Assert.Null(cleared.ColorInfo);
        Assert.Equal(DebugFfmpegDecoder.System, cleared.Decoder);
        Assert.True(cleared.ReadAhead);
    }

    private static void Set(DebugFfmpegInputTuning tuning) => Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string>
    {
        ["readahead"] = tuning.ReadAhead is { } enabled ? enabled ? "on" : "off" : "default",
        ["readsize"] = tuning.ReadSize?.ToString(CultureInfo.InvariantCulture) ?? "default",
        ["prefetch"] = tuning.Prefetch?.ToString(CultureInfo.InvariantCulture) ?? "default",
        ["buffer"] = tuning.BufferMs?.ToString(CultureInfo.InvariantCulture) ?? "default",
        ["ahead"] = tuning.DecodeAheadFrames?.ToString(CultureInfo.InvariantCulture) ?? "default",
        ["delay"] = tuning.Dav1dMaxFrameDelay?.ToString(CultureInfo.InvariantCulture) ?? "default",
        ["prio"] = tuning.DecodeThreadPriority?.ToString(CultureInfo.InvariantCulture) ?? "default",
        ["maxres"] = tuning.DecoderUseMaxResolution?.ToString(CultureInfo.InvariantCulture) ?? "default",
        ["dpb"] = tuning.DecoderMaxDpbCount?.ToString(CultureInfo.InvariantCulture) ?? "default",
        ["grain"] = DebugFfmpegPlaytest.GrainName(tuning.FilmGrain),
        ["hdr"] = tuning.HdrSupport is { } hdr ? hdr ? "on" : "off" : "default",
        ["decoder"] = tuning.DecoderOverride,
        ["tonemap"] = tuning.ToneMapOverride,
        ["colorinfo"] = tuning.ColorInfoOverride,
        ["white"] = tuning.SdrWhiteNits?.ToString(CultureInfo.InvariantCulture) ?? "default",
        ["threads"] = tuning.DecoderThreads?.ToString(CultureInfo.InvariantCulture) ?? "default",
        ["swfallback"] = tuning.SoftwareFallback ? "on" : "default",
        ["d3d12probe"] = tuning.D3d12Probe ? "on" : "default",
        ["switchinplace"] = tuning.AudioSwitchInPlaceOff ? "off" : "default",
        ["dolbytype"] = tuning.DolbyUniformType is { } dolby ? dolby > 0 ? dolby.ToString(CultureInfo.InvariantCulture) : "off" : "default",
        ["pcmtype"] = tuning.PcmUniformTypeOff ? "off" : "default",
        ["truehd"] = tuning.TrueHdDecoderOff ? "off" : "default",
        ["flac"] = tuning.FlacDecoderOff ? "off" : "default",
        ["swr"] = tuning.SwrConverter ? "on" : "default",
        ["opus"] = tuning.OpusDecoder ? "on" : "default",
        ["vorbis"] = tuning.VorbisDecoder ? "on" : "default",
        ["dvdsub"] = tuning.DvdSubDecoder ? "on" : "default",
        ["dvbsub"] = tuning.DvbSubDecoder ? "on" : "default",
        ["startstack"] = tuning.StartStack?.ToString(CultureInfo.InvariantCulture) ?? "default",
        ["codecpar"] = tuning.CodecPar ? "on" : "default",
        ["alac"] = tuning.AlacDecoder ? "on" : "default",
        ["mp2"] = tuning.Mp2Decoder ? "on" : "default",
        ["pcm"] = tuning.PcmDecoder ? "on" : "default",
    }, out _));

    [Fact]
    public void SoftwareFallbackAndDecoderThreadsParseDescribeAndClear()
    {
        // docs/software-decode.md: swfallback=on decodes H.264/HEVC/VP9 past the hardware decoder in FFmpeg software;
        // threads= sets FFmpeg's software decoder threads (DebugSoftwareFallbackTests covers what reaches the wrapper).
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["swfallback"] = "on", ["threads"] = "04" }, out var set));
        Assert.True(set.SoftwareFallback);
        Assert.Equal(4, set.DecoderThreads);
        Assert.Equal("readahead=default readsize=default prefetch=default threads=4 swfallback=on", set.Description);
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["threads"] = "0" }, out var zero));
        Assert.Equal(0, zero.DecoderThreads);
        Assert.True(zero.SoftwareFallback);
        foreach (var off in new[] { "off", "default" })
        {
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["swfallback"] = off }, out var cleared));
            Assert.False(cleared.SoftwareFallback);
            Assert.Equal(0, cleared.DecoderThreads);
            Assert.DoesNotContain("swfallback", cleared.Description);
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["swfallback"] = "on" }, out _));
        }
        var before = DebugFfmpegInputTuning.Current;
        foreach (var (key, value) in new[] { ("swfallback", "ON"), ("swfallback", "1"), ("swfallback", ""), ("swfallback", "true"),
            ("threads", "17"), ("threads", "-1"), ("threads", "+4"), ("threads", "4 "), ("threads", ""), ("threads", "DEFAULT"),
            ("threads", "2147483648") })
        {
            Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["prio"] = "1", [key] = value }, out var rejected), key + "=" + value);
            Assert.Same(before, rejected);
            Assert.Same(before, DebugFfmpegInputTuning.Current);
        }
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["threads"] = "default", ["swfallback"] = "default" }, out var reset));
        Assert.Equal(new DebugFfmpegInputTuning(), reset);
        Assert.Contains("[swfallback=on|off|default]", DebugFfmpegInputTuning.Usage);
        Assert.Contains("[threads=0..16|default]", DebugFfmpegInputTuning.Usage);
        Assert.Contains("software also takes H.264/HEVC/VP9 past the hardware decoder", DebugFfmpegInputTuning.Usage);
    }

    [Fact]
    public void TheD3d12ProbeParsesDescribesClearsAndReachesTheWrapper()
    {
        // Wrapper bale.82: bale_d3d12va_probe=1 logs whether D3D12 video decode supports each hardware video stream.
        var route = new PlaybackRouteDecision(true, false, "hevc", "aac", 0, 1920, 1080);
        try
        {
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["d3d12probe"] = "on" }, out var set));
            Assert.True(set.D3d12Probe);
            Assert.EndsWith(" d3d12probe=on", set.Description);
            Assert.Equal("1", FfmpegSource.Configuration(route, set).FFmpegOptions["bale_d3d12va_probe"]);
            foreach (var value in new[] { "ON", "1", "" })
                Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["d3d12probe"] = value }, out _), value);
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["d3d12probe"] = "default" }, out var cleared));
            Assert.False(cleared.D3d12Probe);
            Assert.DoesNotContain("bale_d3d12va_probe", FfmpegSource.Configuration(route, cleared).FFmpegOptions.Keys);
            Assert.Contains("[d3d12probe=on|off|default]", DebugFfmpegInputTuning.Usage);
        }
        finally { DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["d3d12probe"] = "default" }, out _); }
    }

    [Fact]
    public void RetiredAudioSwitchExperimentsAreRejectedAndNeverReachTheWrapper()
    {
        // seekstart (wrapper bale.95) and audioordinal=off looped MF's Starting; docs/player-plan.md keeps the record.
        var route = new PlaybackRouteDecision(true, false, "hevc", "aac", 0, 1920, 1080);
        var before = DebugFfmpegInputTuning.Current;
        foreach (var key in new[] { "seekstart", "audioordinal" })
        {
            Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { [key] = "on" }, out var rejected), key);
            Assert.Same(before, rejected);
            Assert.DoesNotContain(key, DebugFfmpegInputTuning.Usage);
        }
        Assert.DoesNotContain("bale_seek_actual_start", FfmpegSource.Configuration(route, new DebugFfmpegInputTuning()).FFmpegOptions.Keys);
        var player = Read("PlayerPage.Media.cs.txt");
        Assert.DoesNotContain("AudioOrdinalOff", player);
        Assert.Contains("PlaybackOriginalAudioSelection.OpenOrdinalKey", player);
    }

    [Fact]
    public void OpusParsesDescribesClearsAndSetsTheWrapperKey()
    {
        // Wrapper bale.112: bale_opus_decoder=1 (debug opt-in of bale_gpu's Opus decoder; release leaves it unset).
        try
        {
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["opus"] = "on" }, out var set));
            Assert.True(set.OpusDecoder);
            Assert.Equal("readahead=default readsize=default prefetch=default opus=on", set.Description);
            var before = DebugFfmpegInputTuning.Current;
            foreach (var value in new[] { "1", "ON", "", "true" })
            {
                Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["opus"] = value }, out var rejected), value);
                Assert.Same(before, rejected);
            }
            foreach (var release in new[] { "off", "default" })
            {
                Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["opus"] = release }, out var cleared));
                Assert.False(cleared.OpusDecoder);
                Assert.DoesNotContain("opus", cleared.Description);
            }
            Assert.Contains("[opus=on|off|default]", DebugFfmpegInputTuning.Usage);
            var player = Read("PlayerPage.Media.cs.txt");
            var key = player.IndexOf("config.FFmpegOptions[FfmpegAudioSwitch.OpusDecoderKey] = \"1\"", StringComparison.Ordinal);
            Assert.True(key > player.IndexOf("if (opusDecoder)", StringComparison.Ordinal));
            Assert.True(player.IndexOf("var opusDecoder = false;", StringComparison.Ordinal) < player.IndexOf("attempt.FfmpegTuning.OpusDecoder", StringComparison.Ordinal));
        }
        finally { DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["opus"] = "default" }, out _); }
    }


    [Fact]
    public void VorbisParsesDescribesClearsAndSetsTheWrapperKey()
    {
        // Wrapper bale.113: bale_vorbis_decoder=1 (debug opt-in of bale_gpu's Vorbis decoder; release leaves it unset).
        try
        {
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["vorbis"] = "on" }, out var set));
            Assert.True(set.VorbisDecoder);
            Assert.Equal("readahead=default readsize=default prefetch=default vorbis=on", set.Description);
            var before = DebugFfmpegInputTuning.Current;
            foreach (var value in new[] { "1", "ON", "", "true" })
            {
                Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["vorbis"] = value }, out var rejected), value);
                Assert.Same(before, rejected);
            }
            foreach (var release in new[] { "off", "default" })
            {
                Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["vorbis"] = release }, out var cleared));
                Assert.False(cleared.VorbisDecoder);
                Assert.DoesNotContain("vorbis", cleared.Description);
            }
            Assert.Contains("[vorbis=on|off|default]", DebugFfmpegInputTuning.Usage);
            var player = Read("PlayerPage.Media.cs.txt");
            var key = player.IndexOf("config.FFmpegOptions[FfmpegAudioSwitch.VorbisDecoderKey] = \"1\"", StringComparison.Ordinal);
            Assert.True(key > player.IndexOf("if (vorbisDecoder)", StringComparison.Ordinal));
            Assert.True(player.IndexOf("var vorbisDecoder = false;", StringComparison.Ordinal) < player.IndexOf("attempt.FfmpegTuning.VorbisDecoder", StringComparison.Ordinal));
        }
        finally { DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["vorbis"] = "default" }, out _); }
    }

    [Fact]
    public void DvdSubParsesDescribesClearsAndSetsTheWrapperKey()
    {
        // Wrapper bale.118: bale_sub_dvd_decoder=1 (debug opt-in of bale_gpu's DVD subtitle decoder; release leaves it unset).
        try
        {
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dvdsub"] = "on" }, out var set));
            Assert.True(set.DvdSubDecoder);
            Assert.Equal("readahead=default readsize=default prefetch=default dvdsub=on", set.Description);
            var before = DebugFfmpegInputTuning.Current;
            foreach (var value in new[] { "1", "ON", "", "true" })
            {
                Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dvdsub"] = value }, out var rejected), value);
                Assert.Same(before, rejected);
            }
            foreach (var release in new[] { "off", "default" })
            {
                Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dvdsub"] = release }, out var cleared));
                Assert.False(cleared.DvdSubDecoder);
                Assert.DoesNotContain("dvdsub", cleared.Description);
            }
            Assert.Contains("[dvdsub=on|off|default]", DebugFfmpegInputTuning.Usage);
            var player = Read("PlayerPage.Media.cs.txt");
            var key = player.IndexOf("config.FFmpegOptions[FfmpegAudioSwitch.DvdSubDecoderKey] = \"1\"", StringComparison.Ordinal);
            Assert.True(key > player.IndexOf("if (dvdSubDecoder)", StringComparison.Ordinal));
            Assert.True(player.IndexOf("var dvdSubDecoder = false;", StringComparison.Ordinal) < player.IndexOf("attempt.FfmpegTuning.DvdSubDecoder", StringComparison.Ordinal));
        }
        finally { DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dvdsub"] = "default" }, out _); }
    }

    [Fact]
    public void DemuxShadowParsesDescribesAndClears()
    {
        // Wrapper bale.128 bale_demux=1 (shadow comparison, logs only); release leaves it unset.
        try
        {
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["demux"] = "shadow" }, out var set));
            Assert.True(set.DemuxShadow);
            Assert.Contains(" demux=shadow", set.Description);
            var before = DebugFfmpegInputTuning.Current;
            foreach (var bad in new[] { "on", "1", "", "replace" })
            {
                Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["demux"] = bad }, out var rejected), bad);
                Assert.Same(before, rejected);
            }
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["demux"] = "packets" }, out var packets));
            Assert.True(packets.DemuxShadow);
            Assert.True(packets.DemuxPackets);
            Assert.Contains(" demux=packets", packets.Description);
            Assert.DoesNotContain("demux=shadow", packets.Description);
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["demux"] = "play" }, out var play));
            Assert.True(play.DemuxPlay);
            Assert.False(play.DemuxShadow);
            Assert.False(play.DemuxPackets);
            Assert.Contains(" demux=play", play.Description);
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["demux"] = "off" }, out var off));
            Assert.False(off.DemuxPlay);
            Assert.False(off.DemuxShadow);
            Assert.False(off.DemuxPackets);
            Assert.True(off.DemuxOff);
            Assert.Contains(" demux=off", off.Description);
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["demux"] = "default" }, out var restored));
            Assert.False(restored.DemuxOff);
            Assert.DoesNotContain("demux=", restored.Description);
            Assert.Contains("[demux=play|shadow|packets|off|default]", DebugFfmpegInputTuning.Usage);
        }
        finally { DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["demux"] = "default" }, out _); }
    }

    [Fact]
    public void DolbyRouteAndLevelOverridesParseDescribeAndClear()
    {
        var defaults = new Dictionary<string, string> { ["dolbysys"] = "default", ["dolbylevel"] = "default" };
        try
        {
            foreach (var (word, route) in new[]
            {
                ("on", DolbyDecoderRoute.System),
                ("off", DolbyDecoderRoute.FFmpeg),
                ("auto", DolbyDecoderRoute.SystemForAtmos),
            })
            {
                Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dolbysys"] = word }, out var set));
                Assert.Equal(route, set.DolbyRoute);
                Assert.Contains($" dolbysys={word}", set.Description);
            }
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dolbylevel"] = "off" }, out var off));
            Assert.False(off.DolbyLevelMatch);
            Assert.Contains(" dolbylevel=off", off.Description);
            Assert.Equal(DolbyDecoderRoute.SystemForAtmos, off.DolbyRoute);
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dolbylevel"] = "on" }, out var on));
            Assert.True(on.DolbyLevelMatch);
            Assert.Contains(" dolbylevel=on", on.Description);

            foreach (var (key, bad) in new[]
            {
                ("dolbysys", "0"), ("dolbysys", "1"), ("dolbysys", ""), ("dolbysys", "system"),
                ("dolbylevel", "auto"), ("dolbylevel", "1"),
            })
            {
                Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { [key] = bad }, out var rejected), bad);
                Assert.Same(on, rejected);
            }
            Assert.True(DebugFfmpegInputTuning.TrySet(defaults, out var restored));
            Assert.Null(restored.DolbyRoute);
            Assert.Null(restored.DolbyLevelMatch);
            Assert.DoesNotContain("dolbysys=", restored.Description);
            Assert.DoesNotContain("dolbylevel=", restored.Description);
            Assert.Contains("[dolbysys=on|off|auto|default]", DebugFfmpegInputTuning.Usage);
            Assert.Contains("[dolbylevel=off|on|default]", DebugFfmpegInputTuning.Usage);
        }
        finally { DebugFfmpegInputTuning.TrySet(defaults, out _); }
    }

    [Fact]
    public void DolbyReopenOffParsesDescribesAndClears()
    {
        // Release reopens on an unfed pick into Dolby on the system decoder; dolbyreopen=off runs the MF switch (A/B).
        try
        {
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dolbyreopen"] = "off" }, out var set));
            Assert.True(set.DolbyReopenOff);
            Assert.Contains(" dolbyreopen=off", set.Description);
            var before = DebugFfmpegInputTuning.Current;
            foreach (var bad in new[] { "0", "1", "", "reopen" })
            {
                Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dolbyreopen"] = bad }, out var rejected), bad);
                Assert.Same(before, rejected);
            }
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dolbyreopen"] = "on" }, out var on));
            Assert.False(on.DolbyReopenOff);
            Assert.DoesNotContain("dolbyreopen", on.Description);
            Assert.Contains("[dolbyreopen=on|off|default]", DebugFfmpegInputTuning.Usage);
            // Read only in debug builds, after the release decision.
            var player = Read("PlayerPage.Media.cs.txt").ReplaceLineEndings("\n");
            var target = player[player.IndexOf("private static int? DolbyReopenTarget(", StringComparison.Ordinal)..];
            target = target[..target.IndexOf("\n    }\n", StringComparison.Ordinal)];
            Assert.True(target.IndexOf("PlaybackDolbyReopen.ShouldReopen(", StringComparison.Ordinal)
                < target.IndexOf("#if DEBUG_SERVER\n            // ffmpeg-tune dolbyreopen=off", StringComparison.Ordinal));
            Assert.Contains("Log.Info(\"player: audio reopen skipped (debug dolbyreopen=off)\");", target);
        }
        finally { DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dolbyreopen"] = "default" }, out _); }
    }

    [Fact]
    public void StartStackAndCodecParParseDescribeClearAndSetTheWrapperKeys()
    {
        // Wrapper bale.126 bale_debug_start_stack=N (1..64) and bale.125 bale_codecpar=1: debug opt-ins, release leaves both unset.
        try
        {
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["startstack"] = "20", ["codecpar"] = "on" }, out var set));
            Assert.Equal(20, set.StartStack);
            Assert.True(set.CodecPar);
            Assert.Equal("readahead=default readsize=default prefetch=default startstack=20 codecpar=on", set.Description);
            var before = DebugFfmpegInputTuning.Current;
            foreach (var bad in new[] { ("startstack", "65"), ("startstack", "-1"), ("startstack", "on"), ("codecpar", "1"), ("codecpar", "") })
            {
                Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { [bad.Item1] = bad.Item2 }, out var rejected), bad.ToString());
                Assert.Same(before, rejected);
            }
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["startstack"] = "0", ["codecpar"] = "off" }, out var cleared));
            Assert.Null(cleared.StartStack);
            Assert.False(cleared.CodecPar);
            Assert.DoesNotContain("startstack", cleared.Description);
            Assert.DoesNotContain("codecpar", cleared.Description);
            Assert.Contains("[startstack=0..64|default]", DebugFfmpegInputTuning.Usage);
            Assert.Contains("[codecpar=on|off|default]", DebugFfmpegInputTuning.Usage);
        }
        finally { DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["startstack"] = "default", ["codecpar"] = "default" }, out _); }
    }

    [Fact]
    public void DvbSubParsesDescribesClearsAndSetsTheWrapperKey()
    {
        // Wrapper bale.124: bale_sub_dvb_decoder=1 (debug opt-in of bale_gpu's DVB subtitle decoder; release leaves it unset).
        try
        {
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dvbsub"] = "on" }, out var set));
            Assert.True(set.DvbSubDecoder);
            Assert.Equal("readahead=default readsize=default prefetch=default dvbsub=on", set.Description);
            var before = DebugFfmpegInputTuning.Current;
            foreach (var value in new[] { "1", "ON", "", "true" })
            {
                Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dvbsub"] = value }, out var rejected), value);
                Assert.Same(before, rejected);
            }
            foreach (var release in new[] { "off", "default" })
            {
                Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dvbsub"] = release }, out var cleared));
                Assert.False(cleared.DvbSubDecoder);
                Assert.DoesNotContain("dvbsub", cleared.Description);
            }
            Assert.Contains("[dvbsub=on|off|default]", DebugFfmpegInputTuning.Usage);
            var player = Read("PlayerPage.Media.cs.txt");
            var key = player.IndexOf("config.FFmpegOptions[FfmpegAudioSwitch.DvbSubDecoderKey] = \"1\"", StringComparison.Ordinal);
            Assert.True(key > player.IndexOf("if (dvbSubDecoder)", StringComparison.Ordinal));
            Assert.True(player.IndexOf("var dvbSubDecoder = false;", StringComparison.Ordinal) < player.IndexOf("attempt.FfmpegTuning.DvbSubDecoder", StringComparison.Ordinal));
        }
        finally { DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dvbsub"] = "default" }, out _); }
    }

    [Fact]
    public void AlacParsesDescribesClearsAndSetsTheWrapperKey()
    {
        // Wrapper bale.117: bale_alac_decoder=1 (debug opt-in of bale_gpu's ALAC decoder; release leaves it unset).
        try
        {
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["alac"] = "on" }, out var set));
            Assert.True(set.AlacDecoder);
            Assert.Equal("readahead=default readsize=default prefetch=default alac=on", set.Description);
            var before = DebugFfmpegInputTuning.Current;
            foreach (var value in new[] { "1", "ON", "", "true" })
            {
                Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["alac"] = value }, out var rejected), value);
                Assert.Same(before, rejected);
            }
            foreach (var release in new[] { "off", "default" })
            {
                Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["alac"] = release }, out var cleared));
                Assert.False(cleared.AlacDecoder);
                Assert.DoesNotContain("alac", cleared.Description);
            }
            Assert.Contains("[alac=on|off|default]", DebugFfmpegInputTuning.Usage);
            var player = Read("PlayerPage.Media.cs.txt");
            var key = player.IndexOf("config.FFmpegOptions[FfmpegAudioSwitch.AlacDecoderKey] = \"1\"", StringComparison.Ordinal);
            Assert.True(key > player.IndexOf("if (alacDecoder)", StringComparison.Ordinal));
            Assert.True(player.IndexOf("var alacDecoder = false;", StringComparison.Ordinal) < player.IndexOf("attempt.FfmpegTuning.AlacDecoder", StringComparison.Ordinal));
        }
        finally { DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["alac"] = "default" }, out _); }
    }

    [Fact]
    public void Mp2ParsesDescribesClearsAndSetsTheWrapperKey()
    {
        // Wrapper bale.121: bale_mp2_decoder=1 (debug opt-in of bale_gpu's MPEG audio Layer I/II decoder; release leaves it unset).
        try
        {
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["mp2"] = "on" }, out var set));
            Assert.True(set.Mp2Decoder);
            Assert.Equal("readahead=default readsize=default prefetch=default mp2=on", set.Description);
            var before = DebugFfmpegInputTuning.Current;
            foreach (var value in new[] { "1", "ON", "", "true" })
            {
                Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["mp2"] = value }, out var rejected), value);
                Assert.Same(before, rejected);
            }
            foreach (var release in new[] { "off", "default" })
            {
                Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["mp2"] = release }, out var cleared));
                Assert.False(cleared.Mp2Decoder);
                Assert.DoesNotContain("mp2", cleared.Description);
            }
            Assert.Contains("[mp2=on|off|default]", DebugFfmpegInputTuning.Usage);
            var player = Read("PlayerPage.Media.cs.txt");
            var key = player.IndexOf("config.FFmpegOptions[FfmpegAudioSwitch.Mp2DecoderKey] = \"1\"", StringComparison.Ordinal);
            Assert.True(key > player.IndexOf("if (mp2Decoder)", StringComparison.Ordinal));
            Assert.True(player.IndexOf("var mp2Decoder = false;", StringComparison.Ordinal) < player.IndexOf("attempt.FfmpegTuning.Mp2Decoder", StringComparison.Ordinal));
        }
        finally { DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["mp2"] = "default" }, out _); }
    }

    [Fact]
    public void PcmParsesDescribesClearsAndSetsTheWrapperKey()
    {
        // Wrapper bale.122: bale_pcm_decoder=1 (debug opt-in of bale_gpu's PCM/LPCM decoder; release leaves it unset).
        try
        {
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["pcm"] = "on" }, out var set));
            Assert.True(set.PcmDecoder);
            Assert.Equal("readahead=default readsize=default prefetch=default pcm=on", set.Description);
            var before = DebugFfmpegInputTuning.Current;
            foreach (var value in new[] { "1", "ON", "", "true" })
            {
                Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["pcm"] = value }, out var rejected), value);
                Assert.Same(before, rejected);
            }
            foreach (var release in new[] { "off", "default" })
            {
                Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["pcm"] = release }, out var cleared));
                Assert.False(cleared.PcmDecoder);
                Assert.DoesNotContain("pcm", cleared.Description);
            }
            Assert.Contains("[pcm=on|off|default]", DebugFfmpegInputTuning.Usage);
            var player = Read("PlayerPage.Media.cs.txt");
            var key = player.IndexOf("config.FFmpegOptions[FfmpegAudioSwitch.PcmDecoderKey] = \"1\"", StringComparison.Ordinal);
            Assert.True(key > player.IndexOf("if (pcmDecoder)", StringComparison.Ordinal));
            Assert.True(player.IndexOf("var pcmDecoder = false;", StringComparison.Ordinal) < player.IndexOf("attempt.FfmpegTuning.PcmDecoder", StringComparison.Ordinal));
        }
        finally { DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["pcm"] = "default" }, out _); }
    }

    [Fact]
    public void SwrParsesDescribesClearsAndSetsTheWrapperKey()
    {
        // Wrapper bale.111: bale_swr=1 (debug opt-in of bale_gpu's converter; release leaves it unset).
        try
        {
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["swr"] = "on" }, out var set));
            Assert.True(set.SwrConverter);
            Assert.Equal("readahead=default readsize=default prefetch=default swr=on", set.Description);
            var before = DebugFfmpegInputTuning.Current;
            foreach (var value in new[] { "1", "ON", "", "true" })
            {
                Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["swr"] = value }, out var rejected), value);
                Assert.Same(before, rejected);
            }
            foreach (var release in new[] { "off", "default" })
            {
                Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["swr"] = release }, out var cleared));
                Assert.False(cleared.SwrConverter);
                Assert.DoesNotContain("swr", cleared.Description);
            }
            Assert.Contains("[swr=on|off|default]", DebugFfmpegInputTuning.Usage);
            var player = Read("PlayerPage.Media.cs.txt");
            var key = player.IndexOf("config.FFmpegOptions[FfmpegAudioSwitch.SwrConverterKey] = \"1\"", StringComparison.Ordinal);
            Assert.True(key > player.IndexOf("if (swrConverter)", StringComparison.Ordinal));
            Assert.True(player.IndexOf("var swrConverter = false;", StringComparison.Ordinal) < player.IndexOf("attempt.FfmpegTuning.SwrConverter", StringComparison.Ordinal));
        }
        finally { DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["swr"] = "default" }, out _); }
    }

    [Fact]
    public void FlacIsReleaseDefaultAndOffLeavesTheWrapperKeyUnset()
    {
        // Wrapper bale.110: release sets bale_flac_decoder=1 on every FFmpeg open (owner, 2026-12-09); off = FFmpeg's decoder.
        try
        {
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["flac"] = "off" }, out var set));
            Assert.True(set.FlacDecoderOff);
            Assert.Equal("readahead=default readsize=default prefetch=default flac=off", set.Description);
            var before = DebugFfmpegInputTuning.Current;
            foreach (var value in new[] { "1", "ON", "", "true" })
            {
                Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["flac"] = value }, out var rejected), value);
                Assert.Same(before, rejected);
            }
            foreach (var release in new[] { "on", "default" })
            {
                Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["flac"] = release }, out var cleared));
                Assert.False(cleared.FlacDecoderOff);
                Assert.DoesNotContain("flac", cleared.Description);
            }
            Assert.Contains("[flac=on|off|default]", DebugFfmpegInputTuning.Usage);
            var player = Read("PlayerPage.Media.cs.txt");
            var key = player.IndexOf("config.FFmpegOptions[FfmpegAudioSwitch.FlacDecoderKey] = \"1\"", StringComparison.Ordinal);
            Assert.True(key > player.IndexOf("if (flacDecoder)", StringComparison.Ordinal));
            Assert.True(key > player.IndexOf("#endif", player.IndexOf("attempt.FfmpegTuning.FlacDecoderOff", StringComparison.Ordinal), StringComparison.Ordinal));
            var declared = player.IndexOf("var flacDecoder = true;", StringComparison.Ordinal);
            Assert.True(declared > 0 && declared < player.IndexOf("#if DEBUG_SERVER", declared, StringComparison.Ordinal));
        }
        finally { DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["flac"] = "default" }, out _); }
    }

    [Fact]
    public void TrueHdIsReleaseDefaultAndOffLeavesTheWrapperKeyUnset()
    {
        // Wrapper bale.108: release sets bale_truehd_decoder=1 on every FFmpeg open (owner, 2026-12-09); off = FFmpeg's decoder.
        try
        {
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["truehd"] = "off" }, out var set));
            Assert.True(set.TrueHdDecoderOff);
            Assert.Equal("readahead=default readsize=default prefetch=default truehd=off", set.Description);
            var before = DebugFfmpegInputTuning.Current;
            foreach (var value in new[] { "1", "ON", "", "true" })
            {
                Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["truehd"] = value }, out var rejected), value);
                Assert.Same(before, rejected);
            }
            foreach (var release in new[] { "on", "default" })
            {
                Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["truehd"] = release }, out var cleared));
                Assert.False(cleared.TrueHdDecoderOff);
                Assert.DoesNotContain("truehd", cleared.Description);
            }
            Assert.Contains("[truehd=on|off|default]", DebugFfmpegInputTuning.Usage);
            var player = Read("PlayerPage.Media.cs.txt");
            var key = player.IndexOf("config.FFmpegOptions[FfmpegAudioSwitch.TrueHdDecoderKey] = \"1\"", StringComparison.Ordinal);
            Assert.True(key > player.IndexOf("if (trueHdDecoder)", StringComparison.Ordinal));
            Assert.True(key > player.IndexOf("#endif", player.IndexOf("attempt.FfmpegTuning.TrueHdDecoderOff", StringComparison.Ordinal), StringComparison.Ordinal));
            Assert.True(player.IndexOf("var trueHdDecoder = true;", StringComparison.Ordinal) < player.IndexOf("#if DEBUG_SERVER", player.IndexOf("var trueHdDecoder = true;", StringComparison.Ordinal), StringComparison.Ordinal));
        }
        finally { DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["truehd"] = "default" }, out _); }
    }

    [Fact]
    public void PcmTypeIsReleaseDefaultWithTheFeedAndOffLeavesItUnset()
    {
        // Wrapper bale.104: release sets bale_pcm_uniform_type=1 on direct plays of the original (owner, 2026-12-09).
        try
        {
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["pcmtype"] = "off" }, out var set));
            Assert.True(set.PcmUniformTypeOff);
            Assert.Equal("readahead=default readsize=default prefetch=default pcmtype=off", set.Description);
            var before = DebugFfmpegInputTuning.Current;
            foreach (var value in new[] { "1", "ON", "", "true" })
            {
                Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["pcmtype"] = value }, out var rejected), value);
                Assert.Same(before, rejected);
            }
            foreach (var release in new[] { "on", "default" })
            {
                Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["pcmtype"] = release }, out var cleared));
                Assert.False(cleared.PcmUniformTypeOff);
                Assert.DoesNotContain("pcmtype", cleared.Description);
            }
            Assert.Contains("[pcmtype=on|off|default]", DebugFfmpegInputTuning.Usage);
            var player = Read("PlayerPage.Media.cs.txt");
            var feed = player.IndexOf("if (media.AudioSwitchInPlace)\n", StringComparison.Ordinal);
            var key = player.IndexOf("config.FFmpegOptions[FfmpegAudioSwitch.PcmUniformTypeKey] = \"1\"", StringComparison.Ordinal);
            Assert.True(feed > 0 && key > feed && key < player.IndexOf("if (trueHdDecoder)", StringComparison.Ordinal));
            Assert.True(key > player.IndexOf("#endif", player.IndexOf("attempt.FfmpegTuning.PcmUniformTypeOff", StringComparison.Ordinal), StringComparison.Ordinal));
        }
        finally { DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["pcmtype"] = "default" }, out _); }
    }

    [Fact]
    public void DolbyTypeIsReleaseThreeWithTheFeedAndParsesOverrides()
    {
        // Wrapper bale.103: release sets bale_dolby_uniform_type=3 (bale.141) on direct plays of the original.
        try
        {
            foreach (var (value, level, text) in new[] { ("1", 1, "1"), ("2", 2, "2"), ("3", 3, "3"), ("off", 0, "off") })
            {
                Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dolbytype"] = value }, out var set));
                Assert.Equal(level, set.DolbyUniformType);
                Assert.Equal($"readahead=default readsize=default prefetch=default dolbytype={text}", set.Description);
            }
            var before = DebugFfmpegInputTuning.Current;
            foreach (var value in new[] { "0", "4", "on", "", "02" })
            {
                Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dolbytype"] = value }, out var rejected), value);
                Assert.Same(before, rejected);
            }
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dolbytype"] = "default" }, out var cleared));
            Assert.Null(cleared.DolbyUniformType);
            Assert.DoesNotContain("dolbytype", cleared.Description);
            Assert.Contains("[dolbytype=1|2|3|off|default]", DebugFfmpegInputTuning.Usage);
            Assert.Contains("internal const int ReleaseDolbyUniformType = 3;", Read("FfmpegAudioSwitch.cs.txt"));
            var player = Read("PlayerPage.Media.cs.txt");
            var feed = player.IndexOf("if (media.AudioSwitchInPlace)\n", StringComparison.Ordinal);
            var key = player.IndexOf("config.FFmpegOptions[FfmpegAudioSwitch.DolbyUniformTypeKey]", StringComparison.Ordinal);
            Assert.True(feed > 0 && key > feed && key > player.IndexOf("if (dolbyUniformType > 0)", StringComparison.Ordinal));
            Assert.True(player.IndexOf("var dolbyUniformType = FfmpegAudioSwitch.ReleaseDolbyUniformType;", StringComparison.Ordinal)
                < player.IndexOf("#if DEBUG_SERVER", player.IndexOf("var dolbyUniformType", StringComparison.Ordinal), StringComparison.Ordinal));
        }
        finally { DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["dolbytype"] = "default" }, out _); }
    }

    [Fact]
    public void SwitchInPlaceIsTheReleaseDefaultAndOffTurnsItOff()
    {
        // Wrapper bale.100: the open sets bale_audio_switch_in_place=1 on direct plays of the original (PlayerPage.Media.cs),
        // never in the route configuration; switchinplace=off is the debug A/B without it.
        var route = new PlaybackRouteDecision(true, false, "hevc", "aac", 0, 1920, 1080);
        try
        {
            Assert.DoesNotContain("bale_audio_switch_in_place", FfmpegSource.Configuration(route, new DebugFfmpegInputTuning()).FFmpegOptions.Keys);
            Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["switchinplace"] = "off" }, out var off));
            Assert.True(off.AudioSwitchInPlaceOff);
            Assert.Equal("readahead=default readsize=default prefetch=default switchinplace=off", off.Description);
            Assert.DoesNotContain("bale_audio_switch_in_place", FfmpegSource.Configuration(route, off).FFmpegOptions.Keys);
            var before = DebugFfmpegInputTuning.Current;
            foreach (var value in new[] { "ON", "1", "", "true" })
            {
                Assert.False(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["switchinplace"] = value }, out var rejected), value);
                Assert.Same(before, rejected);
            }
            foreach (var release in new[] { "on", "default" })
            {
                Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["switchinplace"] = "off" }, out _));
                Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["switchinplace"] = release }, out var cleared));
                Assert.False(cleared.AudioSwitchInPlaceOff);
                Assert.DoesNotContain("switchinplace", cleared.Description);
            }
            Assert.Contains("[switchinplace=on|off|default]", DebugFfmpegInputTuning.Usage);

            var player = Read("PlayerPage.Media.cs.txt").ReplaceLineEndings("\n");
            // Only the original's direct play sets the key, in release too (outside any DEBUG_SERVER block); off clears it.
            var key = player.IndexOf("media.AudioSwitchInPlace = attempt.Plan?.Delivery == \"original_http\";", StringComparison.Ordinal);
            var off2 = player.IndexOf("if (media.AudioSwitchInPlace && attempt.FfmpegTuning.AudioSwitchInPlaceOff)", StringComparison.Ordinal);
            var set = player.IndexOf("config.FFmpegOptions[FfmpegAudioSwitch.InPlaceKey] = \"1\";", StringComparison.Ordinal);
            var open = player.IndexOf("FFmpegMediaSource.CreateFromInputStreamAsync(forward, config)", StringComparison.Ordinal);
            Assert.True(key > 0 && key < off2 && off2 < set && set < open);
            var between = player[key..set];
            Assert.Equal(1, between.Split("#if DEBUG_SERVER").Length - 1);
            Assert.Equal(1, between.Split("#endif").Length - 1);
            Assert.Equal(1, player.Split("config.FFmpegOptions[FfmpegAudioSwitch.InPlaceKey]").Length - 1);
            Assert.Contains("internal const string InPlaceKey = \"bale_audio_switch_in_place\";", Read("FfmpegAudioSwitch.cs.txt"));
        }
        finally { DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { ["switchinplace"] = "default" }, out _); }
    }

    [Fact]
    public void TheMidPlayAudioPickFeedsOffTheUiThreadBeforeTheMediaFoundationSwitch()
    {
        var player = Read("PlayerPage.Media.cs.txt").ReplaceLineEndings("\n");
        var feed = player[player.IndexOf("private async Task<OriginalAudioSwitch> SwitchOriginalAudioAsync(", StringComparison.Ordinal)..
            player.IndexOf("private static (FFmpegMediaSource Source, int Index, int Ordinal)? AudioFeedTarget(", StringComparison.Ordinal)];
        var at = -1;
        foreach (var part in new[] { "AudioFeedTarget(attempt, media, planIndex)",
            "await Task.Run(() => FfmpegAudioSwitch.Feed(target.Source, target.Ordinal));", "fed = false;",
            "if (!IsCurrent(attempt, media) || media.FailureQueued || !ReferenceEquals(media.FfmpegSource, target.Source))",
            "return new(OriginalAudioSwitchKind.Dropped, null, 0);", "if (fed) fedIndex = target.Index;",
            // An unfed pick into Dolby on the system decoder reopens instead of the MF switch (PlaybackDolbyReopen).
            "if (fedIndex is null && DolbyReopenTarget(attempt, media, planIndex) is { } from)", "return new(OriginalAudioSwitchKind.Reopen, from, planIndex);",
            "SelectOriginalAudioTrack(attempt, media, planIndex, fedIndex);" })
        {
            var next = feed.IndexOf(part, at + 1, StringComparison.Ordinal);
            Assert.True(next > at, "out of order or missing: " + part);
            at = next;
        }
        // The only feed call is the one on the pool; the target reads no wrapper member, only the mounted snapshot.
        Assert.Equal(1, player.Split("FfmpegAudioSwitch.Feed(").Length - 1);
        var target = player[player.IndexOf("AudioFeedTarget(Attempt attempt", StringComparison.Ordinal)..];
        target = target[..target.IndexOf("\n    }\n", StringComparison.Ordinal)];
        Assert.Contains("if (!media.AudioSwitchInPlace ||", target);
        Assert.Contains("mounted.Select(track => track.StreamIndex!.Value)", target);
        Assert.DoesNotContain("AudioStreams", target);
        // A fed track skips the MF switch; otherwise the MF switch runs and clears the fed track.
        var select = player[player.IndexOf("private void SelectOriginalAudioTrack(", StringComparison.Ordinal)..
            player.IndexOf("private static MountedPlaybackAudioTrack[] OriginalMountedAudio(", StringComparison.Ordinal)];
        Assert.True(select.IndexOf("if (fedIndex == index)", StringComparison.Ordinal) < select.IndexOf("media.FedAudioIndex = null;", StringComparison.Ordinal));
        Assert.True(select.IndexOf("media.FedAudioIndex = null;", StringComparison.Ordinal) < select.IndexOf("player.SelectAudio(index);", StringComparison.Ordinal));
        // The open-time selection stays synchronous and never feeds.
        Assert.Contains("SelectOriginalAudioTrack(attempt, media, attempt.Plan.SelectedTracks?.Audio?.Index);", player);
        // The picker awaits the switch under the lifecycle gate; a dropped feed refuses the pick, a mapping failure replans.
        var tracks = Read("PlayerPage.Tracks.cs.txt").ReplaceLineEndings("\n");
        var local = tracks[tracks.IndexOf("private async Task<bool?> TrySwitchAudioLocallyAsync(", StringComparison.Ordinal)..
            tracks.IndexOf("private bool TryAdoptSubtitleInPlace(", StringComparison.Ordinal)];
        at = -1;
        foreach (var part in new[] { "result = await SwitchOriginalAudioAsync(attempt, media, index);",
            "if (result.Kind == OriginalAudioSwitchKind.Dropped) return null;",
            "catch (PlaybackAudioSelectionException)", "return false;",
            "if (result.Kind == OriginalAudioSwitchKind.Reopen)", "await ReopenOnAudioAsync(attempt, index, result.From);", "return true;", "_bufferingSignals.NoteLocalTrackSwitch(Environment.TickCount64);",
            "SaveTrackPicks(attempt);", "ShowTracks();" })
        {
            var next = local.IndexOf(part, at + 1, StringComparison.Ordinal);
            Assert.True(next > at, "out of order or missing: " + part);
            at = next;
        }
        Assert.True(tracks.IndexOf("if (!_lifecycle.Wait(0))", StringComparison.Ordinal)
            < tracks.IndexOf("switch (await TrySwitchAudioLocallyAsync(", StringComparison.Ordinal));
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
