using System.Buffers;
using System.Runtime.InteropServices;

namespace Bale.Core.Native;

/// <summary>
/// The log masking (native/bale-core/src/log_redaction.rs, abi_log_redaction.rs): one UTF-16 call per line, without JSON,
/// because the debug frame log writes about 60 lines a second.
/// </summary>
internal static unsafe class BaleCoreLogRedaction
{
    /// <summary>What a line becomes when it can't be masked, followed by the native failure's type and HRESULT.</summary>
    public const string Withheld = "[line withheld: log masking unavailable]";

    private const string Library = "bale_native";
    private const int Unchanged = -2;
    private const int StackLength = 1024;
    /// <summary>Room for several longer replacements; a line that grows more takes a second call.</summary>
    private const int Growth = 128;

    /// <summary>One masking call: the masked length (written when it fits), or a negative number.</summary>
    internal delegate int NativeMask(char* text, nuint length, char* output, nuint capacity);

    public static readonly NativeMask Credentials = (text, length, output, capacity) =>
    {
        BaleCoreNative.EnsureLoaded();
        return bale_core_log_mask_credentials(text, length, output, capacity);
    };

    public static readonly NativeMask Production = (text, length, output, capacity) =>
    {
        BaleCoreNative.EnsureLoaded();
        return bale_core_log_for_production(text, length, output, capacity);
    };

    /// <summary>
    /// The masked line; the same instance when there was nothing to mask. Never throws, never logs (Log.Write calls it) and
    /// never returns a line it couldn't check: any failure gives <see cref="Withheld"/>, so a library that doesn't load can
    /// still be diagnosed from the log.
    /// </summary>
    public static string Mask(string text, NativeMask mask)
    {
        try
        {
            return Call(text, mask);
        }
        catch (Exception failure)
        {
            // Not the message: it is the loader's or the library's text, not ours.
            return $"{Withheld} {failure.GetType().Name} 0x{failure.HResult:X8}";
        }
    }

    private static string Call(string text, NativeMask mask)
    {
        int capacity = text.Length + Growth;
        char[]? rented = capacity > StackLength ? ArrayPool<char>.Shared.Rent(capacity) : null;
        try
        {
            Span<char> buffer = rented ?? stackalloc char[StackLength];
            int length = Call(text, mask, buffer);
            if (length == Unchanged) return text;
            if (length < 0) throw Failed();
            if (length <= buffer.Length) return new string(buffer[..length]);
            var longer = new char[length];
            return Call(text, mask, longer) == length ? new string(longer) : throw Failed();
        }
        finally
        {
            if (rented is not null) ArrayPool<char>.Shared.Return(rented);
        }
    }

    private static int Call(string text, NativeMask mask, Span<char> buffer)
    {
        fixed (char* input = text)
        fixed (char* output = buffer)
            return mask(input, (nuint)text.Length, output, (nuint)buffer.Length);
    }

    private static BaleCoreException Failed() => new("bale_core could not mask a log line.");

    [DllImport(Library, ExactSpelling = true)]
    private static extern int bale_core_log_mask_credentials(char* text, nuint length, char* output, nuint capacity);
    [DllImport(Library, ExactSpelling = true)]
    private static extern int bale_core_log_for_production(char* text, nuint length, char* output, nuint capacity);
}
