using System.Net;
using System.Runtime.InteropServices;
using System.Text;
using Bale.Core.Playback;
using Microsoft.Win32.SafeHandles;

namespace Bale.Core.Native;

// Fixed-layout C ABI for native subtitle and font-bundle staging
// (native/bale-core/src/abi_subtitle_stage.rs).

[StructLayout(LayoutKind.Sequential)]
internal unsafe struct NativeSubtitleSlice
{
    public byte* Ptr;
    public nuint Len;
}

[StructLayout(LayoutKind.Sequential)]
internal unsafe struct NativeSubtitleFontSlice
{
    public byte* NamePtr;
    public nuint NameLen;
    public byte* DataPtr;
    public nuint DataLen;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeSubtitleFetchResult
{
    public nint Handle;
    public uint Status;
    public uint FontStatus;
    public ushort HttpStatus;
    public ushort FontHttpStatus;
    public byte TextUnchanged;
    private readonly byte _pad0;
    private readonly byte _pad1;
    private readonly byte _pad2;
}

internal sealed class SubtitleStageHandle : SafeHandleZeroOrMinusOneIsInvalid
{
    public SubtitleStageHandle() : base(true) { }

    protected override bool ReleaseHandle()
    {
        BaleCoreSubtitleStage.Destroy(handle);
        return true;
    }
}

internal sealed class SubtitleCancelHandle : SafeHandleZeroOrMinusOneIsInvalid
{
    public SubtitleCancelHandle() : base(true) { }

    internal void Trigger()
    {
        var held = false;
        try
        {
            DangerousAddRef(ref held);
            BaleCoreSubtitleStage.TriggerCancel(DangerousGetHandle());
        }
        catch (ObjectDisposedException) { }
        finally
        {
            if (held) DangerousRelease();
        }
    }

    protected override bool ReleaseHandle()
    {
        BaleCoreSubtitleStage.DestroyCancel(handle);
        return true;
    }
}

internal static unsafe class BaleCoreSubtitleStage
{
    private const string Library = "bale_native";
    private const uint AbiVersion = 1;

    internal const uint StatusOk = 0;
    internal const uint StatusInvalidArg = 1;
    internal const uint StatusNetwork = 2;
    internal const uint StatusHttpError = 3;
    internal const uint StatusTooLarge = 4;
    internal const uint StatusInvalidJson = 5;
    internal const uint StatusUnauthorized = 6;
    internal const uint StatusBusy = 7;
    internal const uint StatusCancelled = 8;

    static BaleCoreSubtitleStage()
    {
        BaleCoreNative.EnsureLoaded();
        if (bale_core_subtitle_stage_abi_version() != AbiVersion)
            throw new InvalidOperationException("bale_core subtitle stage ABI does not match Bale.Core.");
    }

    internal static SubtitleCancelHandle CreateCancel()
    {
        var raw = bale_core_subtitle_cancel_create();
        var handle = new SubtitleCancelHandle();
        Marshal.InitHandle(handle, raw);
        return handle;
    }

    internal static (uint Status, ushort HttpStatus, uint FontStatus, ushort FontHttpStatus, SubtitleStageHandle? Handle)
        Fetch(string textUrl, string? fontUrl, byte[] headersJson, uint timeoutMs, SubtitleCancelHandle? cancel)
    {
        var textUrlBytes = Encoding.UTF8.GetBytes(textUrl);
        var fontUrlBytes = string.IsNullOrEmpty(fontUrl) ? [] : Encoding.UTF8.GetBytes(fontUrl);
        NativeSubtitleFetchResult result = default;
        var held = false;
        try
        {
            nint cancelPtr = 0;
            if (cancel is not null)
            {
                cancel.DangerousAddRef(ref held);
                cancelPtr = cancel.DangerousGetHandle();
            }
            fixed (byte* tPtr = textUrlBytes)
            fixed (byte* fPtr = fontUrlBytes)
            fixed (byte* hPtr = headersJson)
            {
                bale_core_subtitle_stage_fetch(
                    tPtr, (nuint)textUrlBytes.Length,
                    fPtr, (nuint)fontUrlBytes.Length,
                    hPtr, (nuint)headersJson.Length,
                    timeoutMs,
                    cancelPtr,
                    &result);
            }
        }
        finally
        {
            if (held) cancel!.DangerousRelease();
        }
        SubtitleStageHandle? handle = null;
        if (result.Status == StatusOk && result.Handle != 0)
        {
            handle = new SubtitleStageHandle();
            Marshal.InitHandle(handle, result.Handle);
        }
        return (result.Status, result.HttpStatus, result.FontStatus, result.FontHttpStatus, handle);
    }

    internal static (uint Status, ushort HttpStatus, SubtitleStageHandle? Handle)
        FetchBinary(string url, byte[] headersJson, int maxBytes, uint timeoutMs, SubtitleCancelHandle? cancel)
    {
        var urlBytes = Encoding.UTF8.GetBytes(url);
        NativeSubtitleFetchResult result = default;
        var held = false;
        try
        {
            nint cancelPtr = 0;
            if (cancel is not null)
            {
                cancel.DangerousAddRef(ref held);
                cancelPtr = cancel.DangerousGetHandle();
            }
            fixed (byte* uPtr = urlBytes)
            fixed (byte* hPtr = headersJson)
            {
                bale_core_subtitle_stage_fetch_binary(
                    uPtr, (nuint)urlBytes.Length,
                    hPtr, (nuint)headersJson.Length,
                    (nuint)maxBytes,
                    timeoutMs,
                    cancelPtr,
                    &result);
            }
        }
        finally
        {
            if (held) cancel!.DangerousRelease();
        }
        SubtitleStageHandle? handle = null;
        if (result.Status == StatusOk && result.Handle != 0)
        {
            handle = new SubtitleStageHandle();
            Marshal.InitHandle(handle, result.Handle);
        }
        return (result.Status, result.HttpStatus, handle);
    }

    internal static Exception ExceptionFor(uint status, ushort httpStatus) => status switch
    {
        StatusCancelled => new OperationCanceledException(),
        StatusTooLarge => new InvalidDataException("The subtitle response is too large."),
        StatusInvalidJson => new InvalidDataException("The subtitle font bundle is not valid JSON."),
        StatusUnauthorized => new HttpRequestException("The media request failed.", null, HttpStatusCode.Unauthorized),
        StatusBusy => new HttpRequestException("The media request failed.", null, HttpStatusCode.ServiceUnavailable),
        StatusHttpError => new HttpRequestException("The media request failed.", null, (HttpStatusCode)httpStatus),
        _ => new HttpRequestException("The media request failed."),
    };

    internal static uint GetText(nint handle, out NativeSubtitleSlice slice)
    {
        NativeSubtitleSlice s = default;
        var status = bale_core_subtitle_stage_text(handle, &s);
        slice = s;
        return status;
    }

    internal static uint GetFontCount(nint handle) => bale_core_subtitle_stage_font_count(handle);

    internal static uint GetFont(nint handle, uint index, out NativeSubtitleFontSlice slice)
    {
        NativeSubtitleFontSlice s = default;
        var status = bale_core_subtitle_stage_font(handle, index, &s);
        slice = s;
        return status;
    }

    internal static void TriggerCancel(nint cancel) => bale_core_subtitle_cancel_trigger(cancel);
    internal static void DestroyCancel(nint cancel) => bale_core_subtitle_cancel_destroy(cancel);
    internal static void Destroy(nint handle) => bale_core_subtitle_stage_destroy(handle);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern uint bale_core_subtitle_stage_abi_version();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern nint bale_core_subtitle_cancel_create();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern void bale_core_subtitle_cancel_trigger(nint cancel);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern void bale_core_subtitle_cancel_destroy(nint cancel);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern uint bale_core_subtitle_stage_fetch(
        byte* textUrl,
        nuint textUrlLen,
        byte* fontUrl,
        nuint fontUrlLen,
        byte* headersJson,
        nuint headersLen,
        uint timeoutMs,
        nint cancel,
        NativeSubtitleFetchResult* outResult);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern uint bale_core_subtitle_stage_fetch_binary(
        byte* url,
        nuint urlLen,
        byte* headersJson,
        nuint headersLen,
        nuint maxBytes,
        uint timeoutMs,
        nint cancel,
        NativeSubtitleFetchResult* outResult);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern uint bale_core_subtitle_stage_text(nint handle, NativeSubtitleSlice* outSlice);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern uint bale_core_subtitle_stage_font_count(nint handle);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern uint bale_core_subtitle_stage_font(nint handle, uint index, NativeSubtitleFontSlice* outFont);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern void bale_core_subtitle_stage_destroy(nint handle);
}
