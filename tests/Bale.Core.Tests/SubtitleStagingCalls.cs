using System.Runtime.InteropServices;
using System.Text;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// Rust's subtitle staging (native/bale-core/src/subtitle_stage.rs) from memory. The app only stages what it fetches.
/// </summary>
internal static unsafe class SubtitleStagingCalls
{
    /// <summary>The text as the overlay gets it: the same array when nothing had to change.</summary>
    public static byte[] ToUtf8(byte[] data)
    {
        using var staged = Stage(data, [], out var unchanged);
        return unchanged ? data : staged.WithText(Bytes);
    }

    public static IReadOnlyList<SubtitleFont> ParseFonts(ReadOnlySpan<byte> json)
    {
        using var staged = Stage([], json, out _);
        var fonts = new List<SubtitleFont>();
        for (var index = 0; index < staged.FontCount; index++) fonts.Add(Font(staged, index));
        return fonts;
    }

    public static SubtitleFont Font(StagedSubtitle staged, int index) => staged.WithFont(index, (name, nameLength, data, dataLength) =>
        new SubtitleFont(Encoding.UTF8.GetString(Bytes(name, nameLength)), Bytes(data, dataLength)));

    private static byte[] Bytes(byte* data, nuint length) => new ReadOnlySpan<byte>(data, checked((int)length)).ToArray();

    private static StagedSubtitle Stage(ReadOnlySpan<byte> text, ReadOnlySpan<byte> fonts, out bool unchanged)
    {
        BaleCoreNative.EnsureLoaded();
        NativeSubtitleFetchResult result = default;
        fixed (byte* textStart = text)
        fixed (byte* fontsStart = fonts)
            bale_core_subtitle_stage_from_bytes(textStart, (nuint)text.Length, fontsStart, (nuint)fonts.Length, &result);
        if (result.Status != BaleCoreSubtitleStage.StatusOk) throw BaleCoreSubtitleStage.ExceptionFor(result.Status, result.HttpStatus);
        unchanged = result.TextUnchanged != 0;
        var handle = new SubtitleStageHandle();
        Marshal.InitHandle(handle, result.Handle);
        return new(handle);
    }

    [DllImport("bale_native", CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern uint bale_core_subtitle_stage_from_bytes(byte* text, nuint textLength, byte* fontsJson, nuint fontsLength,
        NativeSubtitleFetchResult* result);
}
