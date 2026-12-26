using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

namespace Bale.Core.Native;

// The intro/recap/credits skip handle ABI (native/bale-core/src/abi_skip_markers.rs):
// MarkerTimeline, IntroSkipPrompt and PlaybackSkipMarkers with explicit clock and fixed-layout tick results.

internal sealed class MarkerTimelineHandle() : SafeHandleZeroOrMinusOneIsInvalid(true)
{
    public static MarkerTimelineHandle Null { get; } = new();
    protected override bool ReleaseHandle() { BaleCoreSkipMarkers.bale_core_marker_timeline_destroy(handle); return true; }
}

internal sealed class IntroPromptHandle() : SafeHandleZeroOrMinusOneIsInvalid(true)
{
    protected override bool ReleaseHandle() { BaleCoreSkipMarkers.bale_core_intro_prompt_destroy(handle); return true; }
}

internal sealed class SkipMarkersHandle() : SafeHandleZeroOrMinusOneIsInvalid(true)
{
    protected override bool ReleaseHandle() { BaleCoreSkipMarkers.bale_core_skip_markers_destroy(handle); return true; }
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeMarkerSegmentArg
{
    public byte Kind;
    public double Start;
    public double End;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeMarkerRange
{
    public double Start;
    public double End;
}

[StructLayout(LayoutKind.Sequential)]
internal struct IntroPromptTickResult
{
    public byte HasSeek;
    public byte HasPill;
    public byte PillKind;
    public byte PillRunning;
    public int PillRun;
    public double SeekTarget;
    public long PillRemainingMs;
    public long PillTotalMs;
}

[StructLayout(LayoutKind.Sequential)]
internal struct SkipMarkersTickResult
{
    public byte HasSeek;
    public byte SeekKind;
    public byte SeekAutomatic;
    public byte HasPill;
    public byte PillKind;
    public byte PillTimed;
    public byte PillTakesFocus;
    public byte Pad;
    public int PillRun;
    public uint Pad2;
    public double SeekTarget;
    public double PillProgress;
}

internal static unsafe class BaleCoreSkipMarkers
{
    private const string Library = "bale_native";

    public const uint FlagAutoSkipCredits = 1u << 0;
    public const uint FlagPresented = 1u << 1;
    public const uint FlagLoading = 1u << 2;
    public const uint FlagCovered = 1u << 3;
    public const uint FlagControlsUp = 1u << 4;

    [DllImport(Library, ExactSpelling = true)]
    public static extern MarkerTimelineHandle bale_core_marker_timeline_create(
        byte hasSegments,
        NativeMarkerSegmentArg* segments,
        nuint segmentsLen,
        byte hasIntro,
        double introStart,
        double introEnd,
        byte hasCredits,
        double creditsStart,
        double creditsEnd,
        byte hasRecap,
        double recapStart,
        double recapEnd,
        byte hasPreview,
        double previewStart,
        double previewEnd);

    /// <summary>The markers that the call playback.markers read, out of its page.</summary>
    [DllImport(Library, ExactSpelling = true)]
    public static extern MarkerTimelineHandle bale_core_page_markers(BaleCorePage page);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_marker_timeline_destroy(nint handle);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_marker_timeline_is_empty(MarkerTimelineHandle handle);

    [DllImport(Library, ExactSpelling = true)]
    public static extern nuint bale_core_marker_timeline_count(MarkerTimelineHandle handle, byte kind);

    [DllImport(Library, ExactSpelling = true)]
    public static extern nuint bale_core_marker_timeline_ranges(
        MarkerTimelineHandle handle,
        byte kind,
        NativeMarkerRange* output,
        nuint capacity);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_marker_timeline_active(
        MarkerTimelineHandle handle,
        byte kind,
        double position,
        out NativeMarkerRange output);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_marker_timeline_occurrence_at(
        MarkerTimelineHandle handle,
        byte kind,
        double position,
        out NativeMarkerRange output);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_marker_timeline_final_credits_start(
        MarkerTimelineHandle handle,
        out double output);

    [DllImport(Library, ExactSpelling = true)]
    public static extern IntroPromptHandle bale_core_intro_prompt_create(long promptMs, long pauseGraceMs);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_intro_prompt_destroy(nint handle);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_intro_prompt_reset(IntroPromptHandle handle);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_intro_prompt_update(
        IntroPromptHandle handle,
        double position,
        byte hasIntro,
        double introStart,
        double introEnd,
        char* keyPtr,
        nuint keyLen,
        byte hasKey,
        byte mode,
        byte activity,
        byte controlsUp,
        long nowMs,
        out IntroPromptTickResult output);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_intro_prompt_select(IntroPromptHandle handle, out double target);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_intro_prompt_dismiss(IntroPromptHandle handle);

    [DllImport(Library, ExactSpelling = true)]
    public static extern SkipMarkersHandle bale_core_skip_markers_create(long promptMs, long pauseGraceMs);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_skip_markers_destroy(nint handle);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_skip_markers_reset(SkipMarkersHandle handle);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_skip_markers_update(
        SkipMarkersHandle handle,
        MarkerTimelineHandle timeline,
        double position,
        char* fileKeyPtr,
        nuint fileKeyLen,
        byte hasFileKey,
        byte mode,
        byte activity,
        uint flags,
        long nowMs,
        out SkipMarkersTickResult output);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_skip_markers_select(
        SkipMarkersHandle handle,
        double position,
        out SkipMarkersTickResult output);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_skip_markers_dismiss(SkipMarkersHandle handle);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_skip_markers_ends_playback(double target, byte hasDuration, double duration);
}
