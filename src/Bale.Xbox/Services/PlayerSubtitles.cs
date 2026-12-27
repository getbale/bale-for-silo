using System.Collections.Concurrent;
using System.Runtime.InteropServices;
using System.Text;
using Bale.Core.Playback;
using Bale.Core.Settings;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Services;

/// <summary>Where the film is as the player tells or asks something (subtitles_abi.rs's <c>Now</c>; the fields' order is the C ABI).</summary>
[StructLayout(LayoutKind.Sequential)]
internal struct SubtitleMoment
{
    /// <summary>The mount that plays or opens. 0 while there is none, also when it failed and another comes.</summary>
    public ulong Mount;
    public long NowMs;
    /// <summary>Seconds of the film.</summary>
    public double Position;
    public double Rate;
    /// <summary>Where the source's own times begin in the film.</summary>
    public double TimelineOffset;
    public uint IsPlaying;
    public uint IsSeeking;
}

/// <summary>The panel that subtitles are drawn on, and the video in it (player_subtitles/layout.rs's <c>Panel</c>).</summary>
[StructLayout(LayoutKind.Sequential)]
internal struct SubtitlePanel
{
    /// <summary>Effective pixels.</summary>
    public double Width, Height;
    public double ScaleX, ScaleY;
    /// <summary>0 while the video's size is unknown.</summary>
    public uint VideoWidth, VideoHeight;
}

/// <summary>A mount and what it plays, for its subtitle (subtitles_abi.rs's <c>MountStart</c>).</summary>
/// <param name="Stream">The stream of a file that no server plays, or null.</param>
/// <param name="HasRecovered">The play's one recovery from a failure is spent.</param>
/// <param name="IsStyleRead">Else a text waits a moment for the style that the server knows.</param>
/// <param name="IsChange">The mount plays already, and gets another subtitle.</param>
internal sealed record SubtitleStart(ulong Mount, SubtitlePanel Panel, SubtitleTextStyle Style, int? Stream, bool IsFfmpeg, bool HasRecovered,
    bool IsStyleRead, bool IsChange);

/// <summary>What the player does for the subtitle: the FFmpeg source hands over a stream's pictures under a token that isn't 0.</summary>
internal readonly record struct SubtitleStarted(int? Stream, ulong Token, bool NeedsNewPlan);

/// <summary>What the player does after the viewer picked a row of the subtitle menu (subtitles_abi.rs, <c>bale_ui_subtitles_pick</c>).</summary>
internal enum SubtitlePick
{
    Nothing = 0,
    /// <summary>Closed captions went on.</summary>
    CaptionsOn = 1,
    /// <summary>They go on once the server's subtitle is off. Then <see cref="PlayerSubtitles.SettlePick"/>.</summary>
    TurnOffServers = 2,
    /// <summary>They went off, and the server is asked for the track.</summary>
    AskServerCaptionsOff = 3,
    AskServer = 4,
}

/// <summary>
/// The player's subtitles, closed captions and picture subtitles, which are Rust (native/bale-core/src/player_subtitles, drawn
/// by bale_gpu.dll): the page opens them once, tells them what happens to its film, and closes them when it goes. UI thread
/// only. Nothing here throws; a film goes on without subtitles.
/// </summary>
internal sealed unsafe partial class PlayerSubtitles : IDisposable
{
    private const string Library = "bale_native";

    [StructLayout(LayoutKind.Sequential)]
    private struct Look
    {
        public uint FontSize, PrimaryColour, OutlineColour, BackColour, BorderStyle;
        public float Outline, Shadow;
        public uint Alignment, MarginV;

        public static Look Of(SubtitleTextStyle style) => new()
        {
            FontSize = style.FontSize,
            PrimaryColour = style.PrimaryColour,
            OutlineColour = style.OutlineColour,
            BackColour = style.BackColour,
            BorderStyle = style.BorderStyle,
            Outline = style.Outline,
            Shadow = style.Shadow,
            Alignment = style.Alignment,
            MarginV = style.MarginV,
        };
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct MountStart
    {
        public ulong Mount;
        public SubtitlePanel Panel;
        public Look Look;
        public int Stream;
        public uint IsFfmpeg, HasRecovered, IsStyleRead, IsChange;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct MountStarted
    {
        public ulong Token;
        public int Stream;
        public uint NeedsNewPlan;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct CaptionsState
    {
        public uint Channel, Found, IsOn;
    }

    [DllImport(Library, ExactSpelling = true)] private static extern uint bale_ui_abi_version();
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_open(nint panel, delegate* unmanaged<byte*, nuint, void> log, delegate* unmanaged<nint, void> wake, nint context, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_close(ulong handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_begin_play(ulong handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_start(ulong handle, nint viewer, ulong attempt, MountStart* start, byte* font, nuint fontLength, SubtitleMoment* now, MountStarted* started);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_open_captions(ulong handle, ulong mount, byte* codec, nuint codecLength, SubtitleMoment* now, ulong* token);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_found_streams(ulong handle, ulong mount, int* streams, nuint count);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_opened(ulong handle, ulong mount, int hasRecovered);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_close_mount(ulong handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_clock(ulong handle, SubtitleMoment* now, int force);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_layout(ulong handle, SubtitlePanel* panel);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_cover(ulong handle, int isCovered, uint milliseconds);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_style(ulong handle, Look* look, byte* font, nuint fontLength, SubtitleMoment* now);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_clear(ulong handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_drop_layer(ulong handle, int keepsFile);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_pick(ulong handle, int index, SubtitleMoment* now);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_settle_pick(ulong handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_captions(ulong handle, CaptionsState* state);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_step(ulong handle, SubtitleMoment* now);

    // Rust knows the page by its number here: a worker may end after the page closed, and then finds nobody.
    private static readonly ConcurrentDictionary<nint, PlayerSubtitles> Pages = new();
    private static long s_pages;

    private readonly nint _number = (nint)Interlocked.Increment(ref s_pages);
    private readonly Action _wake;
    /// <summary>0: they couldn't be opened, or are closed. Every call then does nothing.</summary>
    private ulong _handle;

    /// <param name="panel">What they are drawn on, from the first film that has any.</param>
    /// <param name="wake">Has <see cref="Step"/> called on the UI thread. Comes from any thread.</param>
    internal PlayerSubtitles(SwapChainPanel panel, Action wake)
    {
        _wake = wake;
        nint native = 0;
        try
        {
            var abi = bale_ui_abi_version();
            if (abi != RustUi.ExpectedAbi)
            {
                Log.Info($"player: subtitles failed stage=open abi={abi} expected={RustUi.ExpectedAbi}");
                return;
            }
            Pages[_number] = this;
            // Rust takes a reference of its own.
            native = WinRT.MarshalInspectable<object>.FromManaged(panel);
            ulong handle = 0;
            if (Checked("open", bale_ui_subtitles_open(native, &OnLog, &OnWake, _number, &handle)) >= 0) _handle = handle;
        }
        catch (Exception ex)
        {
            Log.Info($"player: subtitles failed stage=open type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}");
        }
        finally
        {
            if (native != 0) Marshal.Release(native);
        }
    }

    /// <summary>Their number in Rust, for the player's face, which reads the closed captions there.</summary>
    internal ulong Id => _handle;

    /// <summary>What was found of closed captions, and which are on.</summary>
    internal PlaybackClosedCaptions Captions
    {
        get
        {
            CaptionsState state = default;
            return _handle != 0 && bale_ui_subtitles_captions(_handle, &state) >= 0
                ? new(state.Channel, state.Found, state.IsOn != 0) : PlaybackClosedCaptions.None;
        }
    }

    /// <summary>Another play begins, with closed captions off.</summary>
    internal void BeginPlay()
    {
        if (_handle != 0) Checked("begin", bale_ui_subtitles_begin_play(_handle));
    }

    /// <summary>A mount before its source is made, or the one that plays, gets the subtitle of its play's plan.</summary>
    /// <param name="viewer">The player's session in Rust with the play's number there (<see cref="PlaybackAttempt.InRust"/>).</param>
    internal SubtitleStarted Start((nint Session, ulong Attempt) viewer, SubtitleStart start, SubtitleMoment now)
    {
        if (_handle == 0) return default;
        var mount = new MountStart
        {
            Mount = start.Mount,
            Panel = start.Panel,
            Look = Look.Of(start.Style),
            Stream = start.Stream ?? -1,
            IsFfmpeg = Flag(start.IsFfmpeg),
            HasRecovered = Flag(start.HasRecovered),
            IsStyleRead = Flag(start.IsStyleRead),
            IsChange = Flag(start.IsChange),
        };
        MountStarted started = default;
        var name = Encoding.UTF8.GetBytes(start.Style.FontName);
        fixed (byte* font = name)
            Checked("start", bale_ui_subtitles_start(_handle, viewer.Session, viewer.Attempt, &mount, font, (nuint)name.Length, &now, &started));
        return new(started.Token == 0 ? null : started.Stream, started.Token, started.NeedsNewPlan != 0);
    }

    /// <summary>The mount's source is about to be made.</summary>
    /// <param name="codec">The video's, or null when FFmpeg doesn't read the film.</param>
    /// <returns>The token under which the source hands over the video's packets, or 0.</returns>
    internal ulong OpenCaptions(ulong mount, string? codec, SubtitleMoment now)
    {
        if (_handle == 0) return 0;
        ulong token = 0;
        var bytes = codec is null ? null : Encoding.UTF8.GetBytes(codec);
        fixed (byte* text = bytes)
            Checked("captions", bale_ui_subtitles_open_captions(_handle, mount, text, (nuint)(bytes?.Length ?? 0), &now, &token));
        return token;
    }

    /// <summary>FFmpeg opened the mount's film and can decode these subtitle streams.</summary>
    internal void FoundStreams(ulong mount, int[] streams)
    {
        if (_handle == 0) return;
        fixed (int* first = streams)
            Checked("streams", bale_ui_subtitles_found_streams(_handle, mount, first, (nuint)streams.Length));
    }

    /// <summary>The mount is open and about to play. True: the player asks for another plan instead.</summary>
    internal bool Opened(ulong mount, bool hasRecovered) =>
        _handle != 0 && Checked("opened", bale_ui_subtitles_opened(_handle, mount, hasRecovered ? 1 : 0)) == 1;

    /// <summary>The mount's source is about to go: its last packets must find no decoder.</summary>
    internal void CloseMount()
    {
        if (_handle != 0) Checked("close mount", bale_ui_subtitles_close_mount(_handle));
    }

    /// <summary>The player's tick, and with <paramref name="force"/> after a jump. True: the menus have another row for closed captions.</summary>
    internal bool SetClock(SubtitleMoment now, bool force) =>
        _handle != 0 && Checked("clock", bale_ui_subtitles_clock(_handle, &now, force ? 1 : 0)) == 1;

    internal void SetLayout(SubtitlePanel panel)
    {
        if (_handle != 0) Checked("layout", bale_ui_subtitles_layout(_handle, &panel));
    }

    /// <summary>The player's controls came up or went; the lines that they cover rise or return within this time.</summary>
    internal void SetCovered(bool isCovered, uint milliseconds)
    {
        if (_handle != 0) Checked("cover", bale_ui_subtitles_cover(_handle, isCovered ? 1 : 0, milliseconds));
    }

    /// <summary>How SubRip, WebVTT and captions look, now that the server was asked.</summary>
    internal void SetStyle(SubtitleTextStyle style, SubtitleMoment now)
    {
        if (_handle == 0) return;
        var look = Look.Of(style);
        var name = Encoding.UTF8.GetBytes(style.FontName);
        fixed (byte* font = name) Checked("style", bale_ui_subtitles_style(_handle, &look, font, (nuint)name.Length, &now));
    }

    /// <summary>Takes the subtitle off the screen.</summary>
    internal void Clear()
    {
        if (_handle != 0) Checked("clear", bale_ui_subtitles_clear(_handle));
    }

    /// <summary>Gives back what draws, its device included.</summary>
    /// <param name="keepsFile">The film comes back, and its text isn't fetched again.</param>
    internal void DropLayer(bool keepsFile)
    {
        if (_handle != 0) Checked("drop", bale_ui_subtitles_drop_layer(_handle, keepsFile ? 1 : 0));
    }

    /// <summary>The viewer picked the row of this track in the subtitle menu.</summary>
    internal SubtitlePick Pick(int index, SubtitleMoment now) =>
        _handle == 0 ? SubtitlePick.Nothing : (SubtitlePick)Math.Max(0, Checked("pick", bale_ui_subtitles_pick(_handle, index, &now)));

    /// <summary>The server was asked to turn its subtitle off for captions.</summary>
    internal void SettlePick()
    {
        if (_handle != 0) Checked("settle", bale_ui_subtitles_settle_pick(_handle));
    }

    /// <summary>Takes what the workers have done.</summary>
    internal void Step(SubtitleMoment now)
    {
        if (_handle != 0) Checked("step", bale_ui_subtitles_step(_handle, &now));
    }

    public void Dispose()
    {
        Pages.TryRemove(_number, out _);
        var handle = _handle;
        _handle = 0;
        if (handle != 0) Checked("close", bale_ui_subtitles_close(handle));
    }

    private static uint Flag(bool value) => value ? 1u : 0u;

    /// <summary>Only what can't be: every failure of a subtitle is logged where it happens.</summary>
    private static int Checked(string operation, int result)
    {
        if (result < 0) Log.Info($"player: subtitles failed stage={operation} hr=0x{unchecked((uint)result):X8}");
        return result;
    }

    [UnmanagedCallersOnly]
    private static void OnLog(byte* text, nuint length)
    {
        try { Log.Info(Encoding.UTF8.GetString(text, checked((int)length))); }
        catch { /* Nothing may go back into Rust. */ }
    }

    [UnmanagedCallersOnly]
    private static void OnWake(nint number)
    {
        try
        {
            if (Pages.TryGetValue(number, out var page)) page._wake();
        }
        catch (Exception ex) { Log.Info($"player: subtitles failed stage=wake type={ex.GetType().Name}"); }
    }

#if DEBUG_SERVER
    [StructLayout(LayoutKind.Sequential)]
    private struct Font
    {
        public byte* Name;
        public nuint NameLength;
        public byte* Data;
        public nuint Length;
    }

    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_load(ulong handle, uint format, byte* script, nuint length, Font* fonts, nuint count, SubtitleMoment* now);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_report(ulong handle, byte** report, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_subtitles_captions_report(ulong handle, byte* route, nuint routeLength, byte** report, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_ui_free(byte* text, nuint length);

    /// <summary>Draws a UTF-8 text of this format (subtitles.rs's numbers) over the film. Answers the layer's HRESULT.</summary>
    internal int DebugLoad(uint format, byte[] script, IReadOnlyList<(string Name, byte[] Data)> fonts, SubtitleMoment now)
    {
        var pins = new List<GCHandle>();
        byte* Pin(byte[] data)
        {
            // An empty array has no address, and its length says enough.
            pins.Add(GCHandle.Alloc(data.Length == 0 ? new byte[1] : data, GCHandleType.Pinned));
            return (byte*)pins[^1].AddrOfPinnedObject();
        }
        try
        {
            var native = new Font[fonts.Count];
            for (var i = 0; i < native.Length; i++)
            {
                var name = Encoding.UTF8.GetBytes(fonts[i].Name);
                native[i] = new()
                {
                    Name = Pin(name),
                    NameLength = (nuint)name.Length,
                    Data = Pin(fonts[i].Data),
                    Length = (nuint)fonts[i].Data.Length,
                };
            }
            fixed (Font* first = native)
                return bale_ui_subtitles_load(_handle, format, Pin(script), (nuint)script.Length, first, (nuint)native.Length, &now);
        }
        finally
        {
            foreach (var pin in pins) pin.Free();
        }
    }

    /// <summary>What draws and how it does.</summary>
    internal string DebugReport
    {
        get
        {
            byte* text;
            nuint length;
            return bale_ui_subtitles_report(_handle, &text, &length) >= 0 ? Take(text, length) : "State: not created\n";
        }
    }

    /// <param name="route">How the film plays, or null without a mount.</param>
    internal string DebugCaptions(string? route)
    {
        byte* text;
        nuint length;
        var bytes = route is null ? null : Encoding.UTF8.GetBytes(route);
        fixed (byte* words = bytes)
            return bale_ui_subtitles_captions_report(_handle, words, (nuint)(bytes?.Length ?? 0), &text, &length) >= 0
                ? Take(text, length) : "offered=no picked=no decoder=none (no mount)";
    }

    private static string Take(byte* text, nuint length)
    {
        var taken = Encoding.UTF8.GetString(text, checked((int)length));
        bale_ui_free(text, length);
        return taken;
    }
#endif
}
