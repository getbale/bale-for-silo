using System.Buffers;
using System.Collections.Concurrent;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;

namespace Bale.Core.Native;

/// <summary>What the page says before every step of the player (player/host.rs's <c>HostFacts</c>; the fields' order is the C ABI).</summary>
[StructLayout(LayoutKind.Sequential)]
public struct PlayerPageFacts
{
    /// <summary>The seconds since the viewer's midnight.</summary>
    public double DaySeconds;
    public PlayerPageFlags Flags;
    private uint _reserved;
}

[Flags]
public enum PlayerPageFlags : uint
{
    None = 0,
    /// <summary>The console has no network.</summary>
    Offline = 1 << 0,
    /// <summary>The system's animations are on.</summary>
    Animations = 1 << 1,
    /// <summary>The element with the controls has the keyboard's focus.</summary>
    HostFocused = 1 << 2,
}

/// <summary>What became of the wish for a layer to draw in (native/bale-app/src/player_host.rs's <c>Layer</c>).</summary>
public enum PlayerLayer
{
    Failed = 0,
    /// <summary>The page has no size yet.</summary>
    NoRoom = 1,
    Open = 2,
}

/// <summary>The panel that the subtitles are drawn in (native/bale-core/src/player_subtitles/layout.rs's <c>Panel</c>).</summary>
[StructLayout(LayoutKind.Sequential)]
public struct SubtitlePanel(double width, double height, double scaleX, double scaleY)
{
    /// <summary>Effective pixels.</summary>
    public double Width = width, Height = height;
    /// <summary>Physical pixels to an effective one.</summary>
    public double ScaleX = scaleX, ScaleY = scaleY;
    /// <summary>The player's own.</summary>
    private readonly uint _videoWidth, _videoHeight;
}

/// <summary>What the player has nobody but its page for: the elements, HDMI's switch and what only .NET has.</summary>
public interface IPlayerPage
{
    /// <summary>
    /// Something to be done before it returns (player_host.rs's <c>Ask</c>). It may come from inside one of the page's own calls, and the
    /// page may call the player meanwhile.
    /// </summary>
    /// <param name="number">Not 0: a question, which gets one <see cref="PlayerHost.Answer"/>, whenever it is there.</param>
    int Carry(ulong number, string what, JsonElement ask);

    PlayerPageFacts Facts();

    /// <summary>What failed in the page while it did something for the player, for the log.</summary>
    void Failed(string what, Exception ex);
}

/// <summary>
/// One visit to the player, which is Rust (native/bale-app/src/player_flow, by way of native/bale-native/src/player). The page opens it
/// when it comes, tells it of its elements, its keys and the app's life, and does what it asks. It ends by itself, maybe long after
/// the page has gone. UI thread only, and only on Windows, like the pages.
/// </summary>
public sealed unsafe partial class PlayerHost
{
    private const string Library = "bale_native";
    /// <summary>An answer of Rust's that is a yes; from the opening: there is nothing to play.</summary>
    private const int Yes = 1;
    private const uint KeyDown = 1, KeyFirst = 2, KeyModifier = 4;

    /// <summary>player/host.rs's <c>HostCalls</c>.</summary>
    [StructLayout(LayoutKind.Sequential)]
    private struct HostCalls
    {
        public nint Context;
        public delegate* unmanaged<byte*, nuint, void> Log;
        public delegate* unmanaged<nint, ulong, byte*, nuint, int> Ask;
        public delegate* unmanaged<nint, PlayerPageFacts*, void> Facts;
    }

    // Rust knows the page by its number here, until the visit is over.
    private static readonly ConcurrentDictionary<nint, PlayerHost> Hosts = new();
    private static long s_hosts;

    private readonly IPlayerPage _page;
    private readonly nint _number = (nint)Interlocked.Increment(ref s_hosts);

    private PlayerHost(IPlayerPage page) => _page = page;

    /// <summary>Writes lines to the app's log, from any thread. No line holds an address, a header or a text of the server's.</summary>
    public static Action<string[]> WriteLog { get; set; } = _ => { };

    /// <summary>For the exports that take the player beside something of the page's. 0: it couldn't be opened, or it is over.</summary>
    public ulong Id { get; private set; }

    /// <summary>Opens the visit that the window made ready.</summary>
    /// <param name="panel">The page's SwapChainPanel for the subtitles, borrowed for the call.</param>
    /// <returns>Null: nothing was made ready.</returns>
    public static PlayerHost? Open(IPlayerPage page, nint panel, SubtitlePanel size)
    {
        var host = new PlayerHost(page);
        Hosts[host._number] = host;
        var isOpen = false;
        try
        {
            var calls = new HostCalls { Context = host._number, Log = &OnLog, Ask = &OnAsk, Facts = &OnFacts };
            var opening = PlayerAnswer.Opening(CultureInfo.CurrentCulture);
            ulong id = 0;
            int result;
            fixed (byte* json = opening) result = bale_player_open(json, (nuint)opening.Length, &calls, panel, &size, &id);
            Marshal.ThrowExceptionForHR(result);
            if (result == Yes) return null;
            host.Id = id;
            isOpen = true;
            return host;
        }
        finally
        {
            if (!isOpen) Hosts.TryRemove(host._number, out _);
        }
    }

    /// <summary>The page is on screen: the film starts.</summary>
    public void Loaded() => bale_player_loaded(Id);

    /// <summary>The page left the screen. The visit ends on its own from here.</summary>
    public void Left() => bale_player_left(Id);

    /// <summary>Windows suspends the app. False: there is nothing it has to wait for; else the page is asked to finish it.</summary>
    public bool Suspend() => bale_player_suspend(Id) >= 0;

    public void Resume(bool isInBackground) => bale_player_resume(Id, isInBackground ? 1 : 0);

    /// <summary>The answer to a question (<see cref="PlayerAnswer"/>).</summary>
    public void Answer(ulong number, byte[] answer)
    {
        fixed (byte* json = answer) bale_player_answer(Id, number, json, (nuint)answer.Length);
    }

    // ---- The elements

    /// <summary>The page has another size.</summary>
    public void PageResized() => bale_player_page_resized(Id);

    /// <summary>The panel for the subtitles has another size or scale.</summary>
    public void ResizeSubtitles(SubtitlePanel size) => bale_player_resize_subtitles(Id, &size);

    /// <summary>The element with the controls has another size, in effective pixels.</summary>
    public void ResizeControls(double width, double height, float scale) => bale_player_resize(Id, (float)width, (float)height, scale);

    /// <summary>That element got the keyboard's focus, or lost it.</summary>
    public void ControlsFocused(bool hasFocus) => bale_player_focus(Id, hasFocus ? 1 : 0);

    /// <param name="visual">The ContainerVisual that the film fills, borrowed for the call.</param>
    /// <param name="size">The size of the picture in pixels.</param>
    public void ShowFilm(ulong film, nint visual, (uint Width, uint Height) size) =>
        Marshal.ThrowExceptionForHR(bale_player_show_film(Id, film, visual, size.Width, size.Height));

    /// <summary>The picture has another size, in pixels.</summary>
    public static void ResizeFilm(ulong film, uint width, uint height) => bale_film_resize(film, width, height);

    /// <param name="compositor">The window's, and <paramref name="visual"/> a ContainerVisual of the page's, both borrowed for the call.</param>
    /// <param name="assets">The folder with the app's files.</param>
    public void OpenError(nint compositor, nint visual, string assets)
    {
        var path = Encoding.UTF8.GetBytes(assets);
        fixed (byte* text = path) Marshal.ThrowExceptionForHR(bale_player_open_error(Id, compositor, visual, text, (nuint)path.Length));
    }

    /// <summary>The element with the error has a size, in effective pixels, or another one.</summary>
    public void ResizeError(double width, double height, float scale) => bale_player_resize_error(Id, (float)width, (float)height, scale);

    // ---- The keys

    /// <summary>A key, by the number that Windows has for it, before whatever has the focus gets it.</summary>
    /// <param name="hasModifier">Control, Alt or the Windows key is held.</param>
    /// <returns>It goes no further.</returns>
    public bool Key(int key, bool isDown, bool isFirst, bool hasModifier) =>
        bale_player_key(Id, key, Flags(isDown, isFirst) | (hasModifier ? KeyModifier : 0)) == Yes;

    /// <summary>A key that came to the element with the controls.</summary>
    /// <param name="sent">The key that the device sent, which Windows may have changed into <paramref name="key"/>.</param>
    public bool KeyInLayer(int key, int sent, bool isDown, bool isFirst) =>
        bale_player_key_in_layer(Id, key, sent, Flags(isDown, isFirst)) == Yes;

    private static uint Flags(bool isDown, bool isFirst) => (isDown ? KeyDown : 0) | (isFirst ? KeyFirst : 0);

    // Nothing may be thrown back into Rust.

    [UnmanagedCallersOnly]
    private static void OnLog(byte* text, nuint length)
    {
        try { WriteLog(Encoding.UTF8.GetString(text, checked((int)length)).Split('\n', StringSplitOptions.RemoveEmptyEntries)); }
        catch (Exception) { }
    }

    [UnmanagedCallersOnly]
    private static int OnAsk(nint context, ulong number, byte* text, nuint length)
    {
        if (!Hosts.TryGetValue(context, out var host)) return 0;
        var what = "ask";
        try
        {
            using var json = JsonDocument.Parse(new ReadOnlySpan<byte>(text, checked((int)length)).ToArray());
            what = json.RootElement.GetProperty("ask").GetString()!;
            var answer = host._page.Carry(number, what, json.RootElement);
            if (what == "over") host.Over();
            return answer;
        }
        catch (Exception ex)
        {
            host.Failed(what, ex);
            // A question waits for its answer whatever happens.
            if (number != 0) host.Answer(number, PlayerAnswer.Failed(ex.HResult));
            return 0;
        }
    }

    private void Over()
    {
        Hosts.TryRemove(_number, out _);
        Id = 0;
#if DEBUG_SERVER
        DebugOver();
#endif
    }

    [UnmanagedCallersOnly]
    private static void OnFacts(nint context, PlayerPageFacts* facts)
    {
        if (!Hosts.TryGetValue(context, out var host)) return;
        try { *facts = host._page.Facts(); }
        catch (Exception ex) { host.Failed("facts", ex); }
    }

    private void Failed(string what, Exception ex)
    {
        try { _page.Failed(what, ex); }
        catch (Exception) { }
    }

    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_open(byte* json, nuint length, HostCalls* calls, nint panel, SubtitlePanel* size, ulong* player);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_loaded(ulong player);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_left(ulong player);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_suspend(ulong player);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_resume(ulong player, int isInBackground);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_answer(ulong player, ulong number, byte* json, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_page_resized(ulong player);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_resize_subtitles(ulong player, SubtitlePanel* size);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_resize(ulong player, float width, float height, float scale);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_focus(ulong player, int hasFocus);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_show_film(ulong player, ulong film, nint visual, uint width, uint height);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_open_error(ulong player, nint compositor, nint container, byte* assets, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_resize_error(ulong player, float width, float height, float scale);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_key(ulong player, int key, uint flags);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_key_in_layer(ulong player, int key, int sent, uint flags);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_film_resize(ulong film, uint width, uint height);
}

/// <summary>What the page says to the player (native/bale-app/src/player_host.rs). The same samples hold both sides to it (PlayerHostTests).</summary>
public static class PlayerAnswer
{
    public static byte[] Done { get; } = "\"done\""u8.ToArray();

    public static byte[] Is(bool isSo) => Json(json => json.WriteBoolean("is", isSo));

    public static byte[] Failed(int hresult) => Json(json => json.WriteNumber("failed", hresult));

    /// <summary>What only the page knows of a visit as it opens.</summary>
    /// <param name="region">How the viewer's region writes the time.</param>
    public static byte[] Opening(CultureInfo region) => Json(json =>
    {
        var clock = region.DateTimeFormat;
        json.WriteStartObject("clock");
        json.WriteString("pattern", clock.ShortTimePattern);
        json.WriteString("separator", clock.TimeSeparator);
        json.WriteString("am", clock.AMDesignator);
        json.WriteString("pm", clock.PMDesignator);
        json.WriteEndObject();
    });

    internal static byte[] Json(Action<Utf8JsonWriter> write)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            write(json);
            json.WriteEndObject();
        }
        return buffer.WrittenSpan.ToArray();
    }
}
