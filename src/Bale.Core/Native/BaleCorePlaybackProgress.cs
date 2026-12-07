using System.Runtime.InteropServices;
using Bale.Core.Playback;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Native;

// Allocation-free C ABI for playback progress/stop receipt and journal rules
// (native/bale-core/src/abi_playback_progress.rs).

[StructLayout(LayoutKind.Sequential)]
internal readonly struct NativeProgressPosition(PlaybackPosition? value)
{
    public readonly double Position = value?.Position ?? 0;
    public readonly byte IsPaused = Convert.ToByte(value?.IsPaused == true);
    public readonly byte HasValue = Convert.ToByte(value is not null);
    private readonly byte _pad0 = 0;
    private readonly byte _pad1 = 0;
    private readonly byte _pad2 = 0;
    private readonly byte _pad3 = 0;
    private readonly byte _pad4 = 0;
    private readonly byte _pad5 = 0;
}

[StructLayout(LayoutKind.Sequential)]
internal readonly struct NativeNextSequenceResult
{
    public readonly long Sequence;
    public readonly byte Ok;
    private readonly byte _pad0;
    private readonly byte _pad1;
    private readonly byte _pad2;
    private readonly byte _pad3;
    private readonly byte _pad4;
    private readonly byte _pad5;
    private readonly byte _pad6;
}

[StructLayout(LayoutKind.Sequential)]
internal readonly struct NativeProgressReceiptArgs(
    PlaybackProgressV2 sent,
    long entrySequence,
    string? outcome,
    long? acceptedSequence,
    double? acceptedPosition,
    bool? acceptedIsPaused)
{
    public readonly long SentSequence = sent.Sequence;
    public readonly double SentPosition = sent.Position;
    public readonly long EntrySequence = entrySequence;
    public readonly long AcceptedSequence = acceptedSequence.GetValueOrDefault();
    public readonly double AcceptedPosition = acceptedPosition.GetValueOrDefault();
    public readonly byte Outcome = outcome switch
    {
        "applied" => 1,
        "replayed" => 2,
        "stale_sample" => 3,
        _ => 0,
    };
    public readonly byte SentIsPaused = Convert.ToByte(sent.IsPaused);
    public readonly byte HasAcceptedSequence = Convert.ToByte(acceptedSequence.HasValue);
    public readonly byte HasAcceptedPosition = Convert.ToByte(acceptedPosition.HasValue);
    public readonly byte HasAcceptedIsPaused = Convert.ToByte(acceptedIsPaused.HasValue);
    public readonly byte AcceptedIsPaused = Convert.ToByte(acceptedIsPaused == true);
    private readonly byte _pad0 = 0;
    private readonly byte _pad1 = 0;
}

internal enum NativeStopPlanStatus : byte
{
    AlreadyTerminal = 0,
    ReuseExistingStop = 1,
    CreateStop = 2,
    InvalidPosition = 3,
    SequenceExhausted = 4,
}

[StructLayout(LayoutKind.Sequential)]
internal readonly struct NativeStopPlanResult
{
    public readonly long EntrySequence;
    public readonly long StopSequence;
    public readonly byte Status;
    public readonly byte HasStopSequence;
    private readonly byte _pad0;
    private readonly byte _pad1;
    private readonly byte _pad2;
    private readonly byte _pad3;
    private readonly byte _pad4;
    private readonly byte _pad5;
}

internal enum NativeStopErrorAction : byte
{
    Rethrow = 0,
    SettleTerminal = 1,
    RetryAfterDelay = 2,
}

[StructLayout(LayoutKind.Sequential)]
internal readonly struct NativeStopErrorResult
{
    public readonly int DelayMs;
    public readonly byte Action;
    private readonly byte _pad0;
    private readonly byte _pad1;
    private readonly byte _pad2;
}

[StructLayout(LayoutKind.Sequential)]
internal readonly struct NativeJournalSaveEntry(bool sameKeyAsNew, bool isCurrentOwner, bool isTerminal)
{
    public readonly byte SameKeyAsNew = Convert.ToByte(sameKeyAsNew);
    public readonly byte IsCurrentOwner = Convert.ToByte(isCurrentOwner);
    public readonly byte IsTerminal = Convert.ToByte(isTerminal);
}

internal static unsafe class BaleCorePlaybackProgress
{
    private const string Library = "bale_core";
    private const uint AbiVersion = 1;

    static BaleCorePlaybackProgress()
    {
        if (bale_core_progress_abi_version() != AbiVersion)
            throw new InvalidOperationException("bale_core progress ABI does not match Bale.Core.");
    }

    internal static bool IsValidPosition(double position) =>
        bale_core_progress_is_valid_position(position) != 0;

    internal static bool TryNextSequence(long sequence, out long next)
    {
        var result = bale_core_progress_next_sequence(sequence);
        next = result.Sequence;
        return result.Ok != 0;
    }

    internal static bool ShouldRecordPosition(PlaybackPosition? saved, double position, bool isPaused) =>
        bale_core_progress_should_record_position(new(saved), position, Convert.ToByte(isPaused)) != 0;

    internal static bool ShouldSaveLastPosition(PlaybackPosition? saved, PlaybackPosition position) =>
        bale_core_progress_should_save_last_position(new(saved), position.Position, Convert.ToByte(position.IsPaused)) != 0;

    internal static bool IsReportDue(TimeSpan elapsed) =>
        bale_core_progress_is_report_due(elapsed.Ticks) != 0;

    internal static bool IsActiveEntry(bool isLive, bool isTerminal, bool hasStop) =>
        bale_core_progress_is_active_entry(Convert.ToByte(isLive), Convert.ToByte(isTerminal), Convert.ToByte(hasStop)) != 0;

    internal static bool IsReplayableEntry(bool sameOwner, bool isTerminal, bool isLive, bool hasStop) =>
        bale_core_progress_is_replayable_entry(
            Convert.ToByte(sameOwner), Convert.ToByte(isTerminal), Convert.ToByte(isLive), Convert.ToByte(hasStop)) != 0;

    internal static bool TryApplyProgressReceipt(
        PlaybackProgressV2 sent,
        long entrySequence,
        string? outcome,
        long? acceptedSequence,
        double? acceptedPosition,
        bool? acceptedIsPaused,
        out long nextSequence)
    {
        var result = bale_core_progress_apply_progress_receipt(new(
            sent, entrySequence, outcome, acceptedSequence, acceptedPosition, acceptedIsPaused));
        nextSequence = result.Sequence;
        return result.Ok != 0;
    }

    internal static NativeStopPlanResult PlanStop(
        bool isTerminal,
        bool hasStop,
        long entrySequence,
        PlaybackPosition? position) =>
        bale_core_progress_plan_stop(
            Convert.ToByte(isTerminal),
            Convert.ToByte(hasStop),
            entrySequence,
            Convert.ToByte(position is not null),
            position?.Position ?? 0);

    internal static bool ValidateStopReceipt(string? outcome, bool stopIdMatches)
    {
        byte code = outcome switch
        {
            "replayed" => 1,
            "stopped" => 2,
            _ => 0,
        };
        return bale_core_progress_validate_stop_receipt(code, Convert.ToByte(stopIdMatches)) != 0;
    }

    internal static int StopAttempts(bool isReplay) =>
        bale_core_progress_stop_attempts(Convert.ToByte(isReplay));

    internal static NativeStopErrorResult StopErrorDecision(Exception error, int attempt, int maxAttempts)
    {
        byte kind;
        var statusCode = 0;
        if (error is ApiException api)
        {
            kind = 2;
            statusCode = api.ResponseStatusCode;
        }
        else if (error is HttpRequestException)
        {
            kind = 1;
        }
        else
        {
            kind = 0;
        }
        return bale_core_progress_stop_error_decision(kind, statusCode, attempt, maxAttempts);
    }

    internal static PlaybackJournalEntry[] PlanJournalSave(
        IReadOnlyList<PlaybackJournalEntry> existing,
        PlaybackJournalOwner currentOwner,
        PlaybackJournalEntry newEntry)
    {
        var count = existing.Count;
        if (count == 0) return [newEntry];

        Span<NativeJournalSaveEntry> flags = count <= 64
            ? stackalloc NativeJournalSaveEntry[count]
            : new NativeJournalSaveEntry[count];
        Span<byte> keep = count <= 64
            ? stackalloc byte[count]
            : new byte[count];

        for (var i = 0; i < count; i++)
        {
            var old = existing[i];
            flags[i] = new NativeJournalSaveEntry(
                sameKeyAsNew: old.Owner == newEntry.Owner && old.SessionId == newEntry.SessionId,
                isCurrentOwner: old.Owner == currentOwner,
                isTerminal: old.Terminal);
        }

        int kept;
        fixed (NativeJournalSaveEntry* flagsPtr = flags)
        fixed (byte* keepPtr = keep)
        {
            kept = checked((int)bale_core_progress_plan_save(
                flagsPtr,
                (nuint)count,
                Convert.ToByte(newEntry.Owner == currentOwner),
                Convert.ToByte(newEntry.Terminal),
                keepPtr));
        }

        var next = new PlaybackJournalEntry[kept + 1];
        var dst = 0;
        for (var i = 0; i < count; i++)
        {
            if (keep[i] != 0) next[dst++] = existing[i];
        }
        next[dst] = newEntry;
        return next;
    }

    [DllImport(Library, ExactSpelling = true)]
    private static extern uint bale_core_progress_abi_version();

    [DllImport(Library, ExactSpelling = true)]
    private static extern byte bale_core_progress_is_valid_position(double position);

    [DllImport(Library, ExactSpelling = true)]
    private static extern NativeNextSequenceResult bale_core_progress_next_sequence(long sequence);

    [DllImport(Library, ExactSpelling = true)]
    private static extern byte bale_core_progress_should_record_position(
        NativeProgressPosition saved, double position, byte isPaused);

    [DllImport(Library, ExactSpelling = true)]
    private static extern byte bale_core_progress_should_save_last_position(
        NativeProgressPosition saved, double position, byte isPaused);

    [DllImport(Library, ExactSpelling = true)]
    private static extern byte bale_core_progress_is_report_due(long elapsedTicks);

    [DllImport(Library, ExactSpelling = true)]
    private static extern byte bale_core_progress_is_active_entry(byte isLive, byte isTerminal, byte hasStop);

    [DllImport(Library, ExactSpelling = true)]
    private static extern byte bale_core_progress_is_replayable_entry(
        byte sameOwner, byte isTerminal, byte isLive, byte hasStop);

    [DllImport(Library, ExactSpelling = true)]
    private static extern NativeNextSequenceResult bale_core_progress_apply_progress_receipt(NativeProgressReceiptArgs args);

    [DllImport(Library, ExactSpelling = true)]
    private static extern NativeStopPlanResult bale_core_progress_plan_stop(
        byte isTerminal, byte hasStop, long entrySequence, byte hasPosition, double position);

    [DllImport(Library, ExactSpelling = true)]
    private static extern byte bale_core_progress_validate_stop_receipt(byte outcome, byte stopIdMatches);

    [DllImport(Library, ExactSpelling = true)]
    private static extern int bale_core_progress_stop_attempts(byte isReplay);

    [DllImport(Library, ExactSpelling = true)]
    private static extern NativeStopErrorResult bale_core_progress_stop_error_decision(
        byte kind, int statusCode, int attempt, int maxAttempts);

    [DllImport(Library, ExactSpelling = true)]
    private static extern nuint bale_core_progress_plan_save(
        NativeJournalSaveEntry* entries,
        nuint count,
        byte newIsCurrentOwner,
        byte newIsTerminal,
        byte* keepOut);
}
