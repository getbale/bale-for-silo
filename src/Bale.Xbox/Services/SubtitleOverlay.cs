using System.Runtime.InteropServices;
using System.Text;
using Bale.Core.Playback;
using Bale.Core.Settings;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Services;

/// <summary>The overlay's counters (bale_gpu.dll's BaleSubStats; field order is the C ABI).</summary>
[StructLayout(LayoutKind.Sequential)]
internal struct BaleSubStats
{
    public ulong Presents, Renders;
    public uint LastRenderUs, MaxRenderUs, Images, Events, Width, Height;
}

/// <summary>
/// The style converted SubRip/WebVTT cues are drawn in (bale_gpu.dll's subs::convert::TextStyle; field order is the C
/// ABI), from Bale.Core's <see cref="SubtitleTextStyle"/>.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
internal struct BaleSubTextStyle
{
    public uint FontSize, PrimaryColour, OutlineColour, BackColour, BorderStyle;
    public float Outline, Shadow;
    public uint Alignment, MarginV;

    public static BaleSubTextStyle From(SubtitleTextStyle style) => new()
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

/// <summary>
/// Bale's own subtitle drawing: bale_gpu.dll (Rust) owns a D3D11 composition swap chain attached to a XAML
/// SwapChainPanel and renders the loaded track (ASS/SSA, or SubRip/WebVTT converted to it) with libass on
/// its own thread at the media clock, or the decoded image subtitles (PGS, DVD, DVB) bound by token. This wrapper only feeds it layout, track, fonts and clock. Create
/// and Dispose run on the UI thread. AddFont and LoadText block for the copy/parse, so the player runs
/// them on a worker; every call is counted in and out, and Dispose waits for the calls in flight before
/// it destroys the native overlay, after which calls return RO_E_CLOSED without touching it. No call
/// throws into the player, and failures log a fixed message and an HRESULT only: never subtitle text,
/// font names or URLs.
/// </summary>
internal sealed unsafe partial class SubtitleOverlay : IDisposable
{
    private const uint ExpectedAbi = 5;
    private const int InvalidArgument = unchecked((int)0x80070057);
    private const int Disposed = unchecked((int)0x80000013); // RO_E_CLOSED

    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern uint bale_sub_abi_version();
    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern int bale_sub_overlay_create(nint panel, uint width, uint height, nint* overlay);
    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern int bale_sub_overlay_set_layout(nint overlay, uint width, uint height, float scaleX, float scaleY, float videoX, float videoY, float videoW, float videoH);
    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern int bale_sub_overlay_set_cover(nint overlay, float reach, float rise, uint milliseconds);
    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern int bale_sub_overlay_load_text_styled(nint overlay, uint format, byte* data, nuint length, BaleSubTextStyle* style, byte* fontName, nuint fontNameLength);
    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern int bale_sub_overlay_add_font(nint overlay, byte* name, nuint nameLength, byte* data, nuint length);
    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern int bale_sub_overlay_clear(nint overlay);
    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern int bale_sub_overlay_bind_bitmaps(nint overlay, ulong token);
    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern int bale_sub_overlay_set_clock(nint overlay, long positionMs, double rate, uint playing);
    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern int bale_sub_overlay_stats(nint overlay, BaleSubStats* stats);
    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern void bale_sub_overlay_destroy(nint overlay);
    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern int bale_cc_attach(nint captions, nint overlay, BaleSubTextStyle* style, byte* fontName, nuint fontNameLength, uint flags);

    // Guards _overlay and _inFlight. Never held across a native call: a parse on a worker must not
    // stall the UI thread's clock and layout pushes.
    private readonly object _gate = new();
    private nint _overlay;
    private int _inFlight;

    private SubtitleOverlay(nint overlay) => _overlay = overlay;

    /// <summary>
    /// UI thread. Null when the DLL, its subtitle ABI or the D3D device is unavailable; the player then
    /// simply has no subtitle overlay. <paramref name="layout"/> supplies the panel's physical size.
    /// </summary>
    internal static SubtitleOverlay? Create(SwapChainPanel panel, SubtitleOverlayLayout layout)
    {
        nint native = 0;
        try
        {
            var abi = bale_sub_abi_version();
            if (abi != ExpectedAbi)
            {
                Log.Info($"Subtitle overlay: ABI {abi} (expected {ExpectedAbi}); disabled");
                return null;
            }
            // The panel's IInspectable, AddRef'd for this call only: Rust AddRefs what it keeps.
            native = WinRT.MarshalInspectable<object>.FromManaged(panel);
            if (native == 0)
            {
                Log.Info("Subtitle overlay: panel pointer unavailable; disabled");
                return null;
            }
            nint overlay = 0;
            var hr = bale_sub_overlay_create(native, Math.Max(layout.Width, 1), Math.Max(layout.Height, 1), &overlay);
            if (hr < 0 || overlay == 0)
            {
                Log.Info($"Subtitle overlay: create FAILS 0x{unchecked((uint)hr):X8}");
                return null;
            }
            Log.Info($"Subtitle overlay: created {layout.Width}x{layout.Height}");
            var created = new SubtitleOverlay(overlay);
            created.SetLayout(layout);
            return created;
        }
        catch (Exception ex)
        {
            // Includes DllNotFound/EntryPointNotFoundException for an older DLL; type and HRESULT only.
            Log.Info($"Subtitle overlay: create FAILS ({ex.GetType().Name} 0x{unchecked((uint)ex.HResult):X8})");
            return null;
        }
        finally
        {
            if (native != 0)
            {
                try { Marshal.Release(native); }
                catch { }
            }
        }
    }

    internal int SetLayout(SubtitleOverlayLayout layout) => Call("layout", overlay => bale_sub_overlay_set_layout(overlay,
        Math.Max(layout.Width, 1), Math.Max(layout.Height, 1), layout.ScaleX, layout.ScaleY,
        layout.VideoX, layout.VideoY, layout.VideoWidth, layout.VideoHeight));

    /// <summary>
    /// The player's controls cover the lowest <paramref name="reach"/> epx of the panel (0: they are away): what the
    /// subtitles have there rises by <paramref name="rise"/>, or returns, within <paramref name="milliseconds"/>; the rest stays.
    /// </summary>
    internal int SetCover(float reach, float rise, uint milliseconds) =>
        Call("cover", overlay => bale_sub_overlay_set_cover(overlay, reach, rise, milliseconds));

    /// <summary>
    /// Replaces the track with UTF-8 subtitle text in a PlaybackSubtitleSource format (0 ASS/SSA, 1 SubRip,
    /// 2 WebVTT); returns the HRESULT (E_INVALIDARG = unknown format or unparseable). SubRip and WebVTT cues
    /// are drawn in <paramref name="style"/> (the subtitle appearance), or the converter's default without one;
    /// ASS/SSA keeps its own styles. Blocks for the parse; any thread.
    /// </summary>
    internal int LoadText(uint format, byte[] utf8, SubtitleTextStyle? style = null)
    {
        if (utf8 is not { Length: > 0 }) return InvalidArgument;
        byte[] font;
        try { font = Encoding.UTF8.GetBytes(style?.FontName ?? string.Empty); }
        catch (Exception ex) { return Failed("load", ex); }
        var native = style is null ? default : BaleSubTextStyle.From(style);
        var styled = style is not null;
        return Call("load", overlay =>
        {
            // A local of the lambda, so its address can be taken (a captured one cannot).
            var copy = native;
            // An empty array pins to null, which the ABI allows with a zero length.
            fixed (byte* data = utf8)
            fixed (byte* fontName = font)
                return bale_sub_overlay_load_text_styled(overlay, format, data, (nuint)utf8.Length, styled ? &copy : null, fontName, (nuint)font.Length);
        });
    }

    /// <summary>
    /// Replaces the track directly from a native <see cref="StagedSubtitle"/> handle without copying
    /// the script bytes onto the managed heap.
    /// </summary>
    internal int LoadText(uint format, StagedSubtitleText text, SubtitleTextStyle? style = null)
    {
        if (text.Length <= 0) return InvalidArgument;
        byte[] font;
        try { font = Encoding.UTF8.GetBytes(style?.FontName ?? string.Empty); }
        catch (Exception ex) { return Failed("load", ex); }
        var native = style is null ? default : BaleSubTextStyle.From(style);
        var styled = style is not null;
        return Call("load", overlay => text.WithText((data, length) =>
        {
            var copy = native;
            fixed (byte* fontName = font)
                return bale_sub_overlay_load_text_styled(overlay, format, data, length, styled ? &copy : null, fontName, (nuint)font.Length);
        }));
    }

    /// <summary>An embedded font (MKV attachment / Silo font bundle) for the next load; the name may be empty.</summary>
    internal int AddFont(string? name, byte[] font)
    {
        if (font is not { Length: > 0 }) return InvalidArgument;
        byte[] utf8;
        try { utf8 = Encoding.UTF8.GetBytes(name ?? string.Empty); }
        catch (Exception ex) { return Failed("font", ex); }
        return Call("font", overlay =>
        {
            // An empty array pins to null, which the ABI allows with a zero length.
            fixed (byte* namePointer = utf8)
            fixed (byte* data = font)
                return bale_sub_overlay_add_font(overlay, namePointer, (nuint)utf8.Length, data, (nuint)font.Length);
        });
    }

    /// <summary>
    /// Adds a decoded embedded font directly from a native <see cref="StagedSubtitle"/> handle without
    /// copying the font bytes or name onto the managed heap.
    /// </summary>
    internal int AddFont(StagedSubtitle stage, int index) =>
        Call("font", overlay => stage.WithFont(index, (name, nameLength, data, length) =>
            bale_sub_overlay_add_font(overlay, name, nameLength, data, length)));

    /// <summary>Drops the track; the overlay presents a transparent frame.</summary>
    internal int Clear() => Call("clear", overlay => bale_sub_overlay_clear(overlay));

    /// <summary>
    /// Draws the image subtitles the FFmpeg demuxer pushes for this sink token (wrapper option
    /// bale_subtitle_sink). Another token replaces the binding and drops its queue; 0 unbinds. Clear
    /// does not unbind.
    /// </summary>
    internal int BindBitmaps(ulong token) => Call("bind bitmaps", overlay => bale_sub_overlay_bind_bitmaps(overlay, token));

    /// <summary>
    /// Draws <paramref name="captions"/>' closed captions from now on (bale_cc_attach): the track becomes a live caption
    /// track in <paramref name="style"/> (the subtitle appearance; the converter's default without one), replacing a
    /// loaded track, and starts with the captions the decoder kept and the one shown now. Rows stay on the 608 grid,
    /// as on Android TV. <paramref name="plain"/> draws without 608 colours, italics, underline and backgrounds (Android
    /// TV's look); the player never passes it (owner, 2026-11-25: captions keep their own styling).
    /// LoadText, Clear, another attach or ClosedCaptions.Detach ends it. Does not wait for the render thread;
    /// any thread. Caption times are the FFmpeg source's sample timeline, so the clock must be that timeline too.
    /// </summary>
    internal int AttachCaptions(ClosedCaptions captions, SubtitleTextStyle? style, bool plain = false)
    {
        byte[] font;
        try { font = Encoding.UTF8.GetBytes(style?.FontName ?? string.Empty); }
        catch (Exception ex) { return Failed("captions", ex); }
        var native = style is null ? default : BaleSubTextStyle.From(style);
        var styled = style is not null;
        return Call("captions", overlay => captions.Call("attach", handle =>
        {
            // A local of the lambda, so its address can be taken (a captured one cannot).
            var copy = native;
            // An empty array pins to null, which the ABI allows with a zero length.
            fixed (byte* fontName = font)
                return bale_cc_attach(handle, overlay, styled ? &copy : null, fontName, (nuint)font.Length, plain ? 1u : 0u);
        }));
    }

    /// <summary>Source position in ms at the moment of the call; the render thread extrapolates while playing.</summary>
    internal int SetClock(long positionMs, double rate, bool playing) =>
        Call("clock", overlay => bale_sub_overlay_set_clock(overlay, positionMs, rate, playing ? 1u : 0u));

    internal bool TryGetStats(out BaleSubStats stats)
    {
        stats = default;
        if (!Enter(out var overlay)) return false;
        try
        {
            // Not through Call: a lambda cannot take the address of a captured local.
            BaleSubStats value = default;
            var hr = bale_sub_overlay_stats(overlay, &value);
            if (hr < 0)
            {
                Log.Info($"Subtitle overlay: stats FAILS 0x{unchecked((uint)hr):X8}");
                return false;
            }
            stats = value;
            return true;
        }
        catch (Exception ex)
        {
            Failed("stats", ex);
            return false;
        }
        finally { Exit(); }
    }

    /// <summary>Counts a native call in; false once Dispose has begun.</summary>
    private bool Enter(out nint overlay)
    {
        lock (_gate)
        {
            overlay = _overlay;
            if (overlay == 0) return false;
            _inFlight++;
            return true;
        }
    }

    private void Exit()
    {
        lock (_gate)
        {
            if (--_inFlight == 0) Monitor.PulseAll(_gate);
        }
    }

    private delegate int NativeCall(nint overlay);

    private int Call(string operation, NativeCall call)
    {
        if (!Enter(out var overlay)) return Disposed;
        try
        {
            var hr = call(overlay);
            if (hr < 0) Log.Info($"Subtitle overlay: {operation} FAILS 0x{unchecked((uint)hr):X8}");
            return hr;
        }
        catch (Exception ex) { return Failed(operation, ex); }
        finally { Exit(); }
    }

    private static int Failed(string operation, Exception ex)
    {
        Log.Info($"Subtitle overlay: {operation} FAILS ({ex.GetType().Name} 0x{unchecked((uint)ex.HResult):X8})");
        return ex.HResult < 0 ? ex.HResult : unchecked((int)0x80004005);
    }

    /// <summary>
    /// UI thread: stops and joins the render thread and releases the device and swap chain. New calls are
    /// refused from here on, and a worker still inside AddFont/LoadText is waited for first: destroy must
    /// never run under a native call. That wait is bounded by one parse.
    /// </summary>
    public void Dispose()
    {
        nint overlay;
        lock (_gate)
        {
            overlay = _overlay;
            if (overlay == 0) return;
            _overlay = 0;
            while (_inFlight > 0) Monitor.Wait(_gate);
        }
        try
        {
            bale_sub_overlay_destroy(overlay);
            Log.Info("Subtitle overlay: destroyed");
        }
        catch (Exception ex)
        {
            Log.Info($"Subtitle overlay: destroy FAILS ({ex.GetType().Name} 0x{unchecked((uint)ex.HResult):X8})");
        }
    }
}
