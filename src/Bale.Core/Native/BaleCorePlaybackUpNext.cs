using System.Runtime.InteropServices;

namespace Bale.Core.Native;

// Fixed-layout C ABI for Up Next state and successor resolution (native/bale-core/src/abi_playback_up_next.rs).

[StructLayout(LayoutKind.Sequential)]
internal struct NativeSeasonChoiceInfo
{
    public long Number;
    public long EpisodeCount;
    public byte IsSpecials;
    public byte Pad0;
    public byte Pad1;
    public byte Pad2;
    public byte Pad3;
    public byte Pad4;
    public byte Pad5;
    public byte Pad6;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeUpNextState
{
    public long EndedAt;
    public int Countdown;
    public byte HasCountdown;
    public byte AutoPlay;
    public byte Handled;
    public byte Dismissed;
    public byte Requested;
    public byte Visible;
    public byte Finished;
    public byte VideoEnded;
    public byte Off;
    public byte Pad0;
    public byte Pad1;
    public byte Pad2;
}

internal static unsafe class BaleCorePlaybackUpNext
{
    private const string Library = "bale_native";

    [DllImport(Library, ExactSpelling = true)]
    public static extern int bale_core_up_next_next_in_season(long* episodeNumbers, nuint len, long episodeNumber);

    [DllImport(Library, ExactSpelling = true)]
    public static extern int bale_core_up_next_first_in_season(long* episodeNumbers, nuint len);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_up_next_next_season(NativeSeasonChoiceInfo* seasons, nuint len, long season, out long next);

    [DllImport(Library, ExactSpelling = true)]
    public static extern int bale_core_up_next_prompt_clamp(long seconds);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_up_next_crosses_prompt_point(double previous, double position, byte hasDuration, double duration, int promptSeconds);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_up_next_state_init(ref NativeUpNextState state, byte autoPlay);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_up_next_state_set_auto_play(ref NativeUpNextState state, byte value, long nowMs, double position, byte hasDuration, double duration);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_up_next_state_set_enabled(ref NativeUpNextState state, byte value);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_up_next_state_show_now(ref NativeUpNextState state);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_up_next_state_on_position(ref NativeUpNextState state, double previous, double current,
        byte hasDuration, double duration, byte hasCredits, double creditsStart, int promptSeconds, byte seeking);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_up_next_state_note_credits(ref NativeUpNextState state, double position, byte hasCredits, double creditsStart);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_up_next_state_note_ended(ref NativeUpNextState state);

    [DllImport(Library, ExactSpelling = true)]
    public static extern int bale_core_up_next_state_on_ended(ref NativeUpNextState state, long nowMs);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_up_next_state_tick(ref NativeUpNextState state, long nowMs, double position, byte hasDuration, double duration);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_up_next_state_dismiss(ref NativeUpNextState state);
}
