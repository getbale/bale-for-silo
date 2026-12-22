using System.Runtime.InteropServices;
using Bale.Xbox.Services;
using Xunit;
using static Bale.Xbox.Services.FfmpegVideoOutputGuardNative;

namespace Bale.Core.Tests;

public sealed class FfmpegVideoOutputGuardTests
{
    [Fact]
    public void GuardOptionsAndStatsMatchTheNativeLayout()
    {
        Assert.Equal(40, Marshal.SizeOf<Options>());
        Assert.Equal(0, Marshal.OffsetOf<Options>(nameof(Options.Flags)).ToInt32());
        Assert.Equal(4, Marshal.OffsetOf<Options>(nameof(Options.BaseLayer)).ToInt32());
        Assert.Equal(8, Marshal.OffsetOf<Options>(nameof(Options.BitDepth)).ToInt32());
        Assert.Equal(16, Marshal.OffsetOf<Options>(nameof(Options.Primaries)).ToInt32());
        Assert.Equal(24, Marshal.OffsetOf<Options>(nameof(Options.Transfer)).ToInt32());
        Assert.Equal(32, Marshal.OffsetOf<Options>(nameof(Options.Matrix)).ToInt32());
        Assert.Equal(8, Marshal.SizeOf<Stats>());
        Assert.Equal(0, Marshal.OffsetOf<Stats>(nameof(Stats.Verdict)).ToInt32());
        Assert.Equal(4, Marshal.OffsetOf<Stats>(nameof(Stats.GpuEngine)).ToInt32());
    }

    [Fact]
    public void CallbackIdsAreRegisteredBeforeCreateAndRemovedBeforeDestroy()
    {
        var guard = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "FfmpegVideoOutputGuard.cs.txt"));
        var register = guard.IndexOf("Active[_id] = this;", StringComparison.Ordinal);
        var create = guard.IndexOf("var hr = bale_video_output_guard_create(", StringComparison.Ordinal);
        var remove = guard.IndexOf("Active.TryRemove(_id, out _);", StringComparison.Ordinal);
        var destroy = guard.IndexOf("bale_video_output_guard_destroy(handle);", StringComparison.Ordinal);
        Assert.True(register >= 0 && create > register);
        Assert.True(remove >= 0 && destroy > remove);
        Assert.Contains("if (Active.TryGetValue(id, out var guard)) guard.ReportFailure();", guard);
        Assert.Contains("if (_disposed) return;", guard);
        Assert.Contains("if (hr < 0) Marshal.ThrowExceptionForHR(hr);", guard);
        Assert.Contains("if (_handle == 0) throw", guard);
        Assert.DoesNotContain("GCHandle", guard);
        Assert.DoesNotContain("GC.Collect", guard);
    }

    [Fact]
    public void MountInstallsGuardBetweenCreatingTheItemAndStartingPlayback()
    {
        var media = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "PlayerPage.Media.cs.txt"));
        var item = media.IndexOf("media.Item = media.FfmpegSource.CreateMediaPlaybackItem();", StringComparison.Ordinal);
        var guard = media.IndexOf("media.VideoOutputGuard = new FfmpegVideoOutputGuard", StringComparison.Ordinal);
        var renderer = media.IndexOf("media.RendererDevice = new PlaybackResources.MediaDevice(media.FfmpegSource);", StringComparison.Ordinal);
        Assert.True(item >= 0 && guard > item && renderer > guard);

        var present = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "PlayerPage.Present.cs.txt"));
        Assert.Contains("media.VideoOutputGuard?.Dispose();", present);
    }
}
