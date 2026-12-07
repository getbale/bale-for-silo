using System.Runtime.InteropServices;
using Bale.Core.Api.Models;
using Bale.Core.Playback;

namespace Bale.Core.Native;

[StructLayout(LayoutKind.Sequential)]
internal readonly struct NativeOptionalSeconds(double? value)
{
    public readonly double Value = value.GetValueOrDefault();
    public readonly byte HasValue = Convert.ToByte(value.HasValue);

    public double? ToNullable() => HasValue != 0 ? Value : null;
}

[StructLayout(LayoutKind.Sequential)]
internal readonly struct NativeSeekPlan(PlaybackPlan plan)
{
    public readonly NativeOptionalSeconds Offset = new(plan.Timeline?.TimelineOffsetSeconds);
    public readonly NativeOptionalSeconds SourceStart = new(plan.Timeline?.SourceStartSeconds);
    public readonly NativeOptionalSeconds Duration = new(plan.Source?.DurationSeconds);
    public readonly NativeOptionalSeconds WindowStart = new(plan.Timeline?.SeekWindowStartSeconds);
    public readonly NativeOptionalSeconds WindowEnd = new(plan.Timeline?.SeekWindowEndSeconds);
    public readonly byte Progressive = Convert.ToByte(PlaybackProgressive.IsProgressive(plan));
    public readonly byte SeekAnywhere = Convert.ToByte(plan.Timeline?.CanSeekAnywhere == true);
}

internal static class BaleCorePlaybackSeek
{
    private const string Library = "bale_core";
    private const uint AbiVersion = 1;
    internal static readonly double TimeSpanLimit = TimeSpan.MaxValue.TotalSeconds;

    static BaleCorePlaybackSeek()
    {
        if (bale_core_seek_abi_version() != AbiVersion)
            throw new InvalidOperationException("bale_core seek ABI does not match Bale.Core.");
    }

    [DllImport(Library, ExactSpelling = true)]
    private static extern uint bale_core_seek_abi_version();

    [DllImport(Library, ExactSpelling = true)]
    internal static extern double bale_core_seek_finite(NativeOptionalSeconds value, byte allowNegative);

    [DllImport(Library, ExactSpelling = true)]
    internal static extern NativeOptionalSeconds bale_core_seek_map(double position, double offset, byte toPlayer);

    [DllImport(Library, ExactSpelling = true)]
    internal static extern NativeOptionalSeconds bale_core_seek_starting_at(double offset, double player);

    [DllImport(Library, ExactSpelling = true)]
    internal static extern double bale_core_seek_resolve_start(
        NativeOptionalSeconds overridePosition, double session, NativeOptionalSeconds detail);

    [DllImport(Library, ExactSpelling = true)]
    internal static extern double bale_core_seek_player_start(double player, NativeOptionalSeconds overridePosition);

    [DllImport(Library, ExactSpelling = true)]
    internal static extern double bale_core_seek_source_start(
        double source, double player, NativeOptionalSeconds request, NativeOptionalSeconds overridePosition);

    [DllImport(Library, ExactSpelling = true)]
    internal static extern double bale_core_seek_skip_target(double origin, NativeOptionalSeconds duration, byte forward);

    [DllImport(Library, ExactSpelling = true)]
    internal static extern NativeOptionalSeconds bale_core_seek_player_position(
        double seconds, double offset, NativeOptionalSeconds duration, double limit);

    [DllImport(Library, ExactSpelling = true)]
    internal static extern byte bale_core_seek_can_seek(NativeSeekPlan plan, double seconds, double limit, byte hls, byte canSeek);

    [DllImport(Library, ExactSpelling = true)]
    internal static extern byte bale_core_seek_starts_at(NativeSeekPlan plan, double seconds, double limit, byte hls);

    [DllImport(Library, ExactSpelling = true)]
    internal static extern byte bale_core_seek_valid_request(double seconds, NativeOptionalSeconds duration, double limit);

    [DllImport(Library, ExactSpelling = true)]
    internal static extern byte bale_core_seek_needs_native_seek(double position, double target);
}
