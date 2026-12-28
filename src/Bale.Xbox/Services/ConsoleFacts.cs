using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization.Metadata;
using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Xbox.Services;

/// <summary>
/// What this console can decode, show and pass on as sound, and what the app is to a server: Rust finds it out and has the answers
/// (native/bale-native/src/console), which this asks for the player's page and the debug server. What has to do with the display is
/// for the UI thread.
/// </summary>
internal static unsafe class ConsoleFacts
{
    private const string Library = "bale_native";

    /// <summary>console/system/windows.rs's <c>HostCalls</c>.</summary>
    [StructLayout(LayoutKind.Sequential)]
    private struct HostCalls
    {
        public delegate* unmanaged<byte*, nuint, void> Log;
        public delegate* unmanaged<int> FilmRuns;
        public delegate* unmanaged<int> Av1;
        public delegate* unmanaged<byte*, nuint, void> DisplayMatch;
    }

    private static bool _hasBegun;

    /// <summary>The first thing at the app's start, on the UI thread.</summary>
    internal static void Begin()
    {
        if (_hasBegun) return;
        try
        {
            // An older DLL is told of by the window, which can't draw with it either.
            if (bale_ui_abi_version() != RustUi.ExpectedAbi) return;
            var calls = new HostCalls { Log = &OnLog, FilmRuns = &OnFilmRuns, DisplayMatch = &OnDisplayMatch };
#if DEBUG_SERVER
            calls.Av1 = &OnAv1;
#endif
            var wrapper = Encoding.UTF8.GetBytes(FfmpegWrapperVersion.Value);
            fixed (byte* version = wrapper)
                Marshal.ThrowExceptionForHR(bale_console_begin(&calls, version, (nuint)wrapper.Length));
            _hasBegun = true;
        }
        catch (Exception ex)
        {
            Log.Error("this console", ex);
        }
    }

    /// <summary>The window is there: its display is read, and the sound output followed from now on.</summary>
    internal static void Launched()
    {
        if (_hasBegun) bale_console_launched();
    }

    /// <summary>The claims of a start have nothing to wait for.</summary>
    internal static bool IsKnown(bool rav1g) => !_hasBegun || bale_console_is_known(rav1g ? 1 : 0) != 0;

    /// <summary>Until the claims of a start have nothing to wait for. Never on the UI thread.</summary>
    internal static void Wait(bool rav1g)
    {
        if (_hasBegun) bale_console_wait(rav1g ? 1 : 0);
    }

    internal static void ReadSoundOutput()
    {
        if (_hasBegun) bale_console_read_sound_output();
    }

    internal static T? Read<T>(string ask, JsonTypeInfo<T> type) => Read(ConsoleAnswer.Question(ask), type);

    internal static T? Read<T>(byte[] question, JsonTypeInfo<T> type)
    {
        byte* answer = null;
        nuint length = 0;
        fixed (byte* text = question)
            Marshal.ThrowExceptionForHR(bale_console_read(text, (nuint)question.Length, &answer, &length));
        try
        {
            return JsonSerializer.Deserialize(new ReadOnlySpan<byte>(answer, checked((int)length)), type);
        }
        finally
        {
            bale_ui_free(answer, length);
        }
    }

    // ---- What Rust asks. An exception must not cross into it.

    [UnmanagedCallersOnly]
    private static void OnLog(byte* line, nuint length)
    {
        try { Log.Info(Encoding.UTF8.GetString(line, checked((int)length))); }
        catch { }
    }

    [UnmanagedCallersOnly]
    private static int OnFilmRuns()
    {
        try { return PlaybackResources.Lifetime.Active ? 1 : 0; }
        catch { return 0; }
    }

    /// <summary>What Auto goes by now; nothing: the official apps' own choice, the largest version first.</summary>
    [UnmanagedCallersOnly]
    private static void OnDisplayMatch(byte* match, nuint length)
    {
        try
        {
            DisplayVersionMatch.Current = match is null ? null
                : JsonSerializer.Deserialize(new ReadOnlySpan<byte>(match, checked((int)length)), ConsoleAnswer.DisplayMatch);
        }
        catch (Exception ex)
        {
            DisplayVersionMatch.Current = null;
            Log.Error("version match", ex);
        }
    }

#if DEBUG_SERVER
    [UnmanagedCallersOnly]
    private static int OnAv1() => (DebugAv1DecoderSwitch.Mode == "rav1g" ? 1 : 0) | (DebugAv1ClaimSwitch.MaxHeight == 2160 ? 2 : 0);
#endif

    [DllImport(Library, ExactSpelling = true)] private static extern uint bale_ui_abi_version();
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_ui_free(byte* text, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_console_begin(HostCalls* calls, byte* wrapper, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_console_launched();
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_console_is_known(int asksRav1g);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_console_wait(int asksRav1g);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_console_read(byte* question, nuint length, byte** answer, nuint* answerLength);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_console_read_sound_output();
}
