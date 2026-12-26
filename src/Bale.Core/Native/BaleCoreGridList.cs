using System.Buffers;
using System.Runtime.InteropServices;
using System.Text.Json;
using Microsoft.Win32.SafeHandles;

namespace Bale.Core.Native;

/// <summary>
/// The cards a grid has loaded of its query and where its reading stands, held by Rust
/// (native/bale-core/src/catalog/grid_list.rs, abi_grid_list.rs). It takes one named step at a time.
/// </summary>
internal sealed unsafe class BaleCoreGridList : SafeHandleZeroOrMinusOneIsInvalid
{
    private const string Library = "bale_native";
    private const int CallOk = 0;
    private const int CallFailed = 1;

    private BaleCoreGridList(nint list) : base(true) => SetHandle(list);

    public static BaleCoreGridList Open()
    {
        BaleCoreNative.EnsureLoaded();
        return new BaleCoreGridList(bale_core_grid_list_open(0));
    }

    /// <summary>A second list with the same cards, to read their pages again while this one stays on screen.</summary>
    public BaleCoreGridList OpenAgain()
    {
        var held = false;
        try
        {
            DangerousAddRef(ref held);
            return new BaleCoreGridList(bale_core_grid_list_open(handle));
        }
        finally
        {
            if (held) DangerousRelease();
        }
    }

    /// <summary>Takes a step and says where the list stands after it.</summary>
    /// <param name="facts">Writes the step's own members.</param>
    /// <param name="page">The cards of the answer the step brings.</param>
    /// <returns>Cards: all the list has, when the step changed them; the caller disposes them.</returns>
    public (GridListState State, BaleCorePage? Cards) Step(string step, Action<Utf8JsonWriter>? facts = null, BaleCorePage? page = null)
    {
        var input = new ArrayBufferWriter<byte>(256);
        using (var json = new Utf8JsonWriter(input))
        {
            json.WriteStartObject();
            json.WriteString("step", step);
            facts?.Invoke(json);
            json.WriteEndObject();
        }

        nint cards = 0;
        byte* output = null;
        nuint outputLength = 0;
        int status;
        // The marshaller takes no null SafeHandle.
        var pageHeld = false;
        try
        {
            page?.DangerousAddRef(ref pageHeld);
            fixed (byte* inputPointer = input.WrittenSpan)
            {
                status = bale_core_grid_list_step(this, page?.DangerousGetHandle() ?? 0, inputPointer, (nuint)input.WrittenCount,
                    &cards, &output, &outputLength);
            }
        }
        finally
        {
            if (pageHeld) page!.DangerousRelease();
        }

        if (status is not (CallOk or CallFailed)) throw new InvalidOperationException($"bale_core rejected the grid list step {step} ({status}).");
        var changed = BaleCorePage.Own(cards);
        using var answer = new BaleCoreBuffer(output, outputLength);
        return status == CallOk
            ? (JsonSerializer.Deserialize(answer.Span, BaleCoreJson.Default.GridListState)!, changed)
            : throw new BaleCoreException(JsonSerializer.Deserialize(answer.Span, BaleCoreJson.Default.String) ?? step);
    }

    protected override bool ReleaseHandle()
    {
        bale_core_grid_list_free(handle);
        return true;
    }

    [DllImport(Library, ExactSpelling = true)]
    private static extern nint bale_core_grid_list_open(nint onScreen);

    [DllImport(Library, ExactSpelling = true)]
    private static extern int bale_core_grid_list_step(BaleCoreGridList list, nint page, byte* step, nuint stepLength, nint* cards,
        byte** output, nuint* outputLength);

    [DllImport(Library, ExactSpelling = true)]
    private static extern void bale_core_grid_list_free(nint list);
}

/// <summary>Where a list stands after a step.</summary>
/// <param name="HasPage">False before the first page of a query that didn't keep the cards.</param>
/// <param name="Loading">The read under way: <see cref="First"/>, <see cref="More"/> or null.</param>
/// <param name="Failed">The read that failed, likewise; <see cref="More"/> also after a page that added nothing although others follow.</param>
/// <param name="Same">A second list has only seen pages that are as on screen.</param>
/// <param name="Accepted">The answer the step brought counted.</param>
/// <param name="Request">The read the step asked for; null when there is none to make.</param>
internal sealed record GridListState(int Generation, int Count, bool HasPage, bool HasMore, string? Loading, bool Loaded,
    bool Unavailable, string? Failed, bool Same, bool Accepted, GridListRequest? Request)
{
    public const string First = "first";
    public const string More = "more";

    /// <summary>A list that was just opened.</summary>
    public static GridListState New { get; } = new(0, 0, false, false, null, false, false, null, false, false, null);
}

/// <summary>What a read needs, handed to the call as it is.</summary>
/// <param name="After">Null for the first page.</param>
/// <param name="Shown">The digest of the page on screen, when it is read again.</param>
/// <param name="Append">It is not for a query's first page.</param>
internal sealed record GridListRequest(int Generation, JsonElement? After, string? Shown, bool Append);
