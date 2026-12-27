using System.Buffers;
using System.Collections.Concurrent;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Native;

/// <summary>How things stand with the film (player_face/facts.rs's <c>Facts</c>; the fields' order is the C ABI).</summary>
[StructLayout(LayoutKind.Sequential)]
public struct PlayerFacts
{
    public long NowMs;
    /// <summary>The film's own second.</summary>
    public double Position;
    /// <summary>NaN: not known.</summary>
    public double Duration;
    /// <summary>Where a seek that is on its way goes; NaN for none.</summary>
    public double SkipTarget;
    public double Rate;
    /// <summary>The seconds since the viewer's midnight.</summary>
    public double DaySeconds;
    /// <summary>What the player does: Windows' MediaPlaybackState.</summary>
    public uint Media;
    public PlayerFlags Flags;
}

/// <summary>player_face/facts.rs says what each means.</summary>
[Flags]
public enum PlayerFlags : uint
{
    None = 0,
    Active = 1 << 0,
    Leaving = 1 << 1,
    Suspended = 1 << 2,
    HasAttempt = 1 << 3,
    CanSeek = 1 << 4,
    Started = 1 << 5,
    IsShown = 1 << 6,
    Seeking = 1 << 7,
    Skipping = 1 << 8,
    Error = 1 << 9,
    Loading = 1 << 10,
    Running = 1 << 11,
    Ended = 1 << 12,
    Animations = 1 << 13,
    NoticeShows = 1 << 14,
    Waits = 1 << 15,
    Starting = 1 << 16,
    Failed = 1 << 17,
    HostFocused = 1 << 18,
}

/// <summary>What the page is to do for the face, and what comes with it (player_abi/steps.rs's <c>Kind</c>).</summary>
public enum PlayerRequestKind
{
    /// <summary>The text.</summary>
    Log = 0,
    /// <summary>The value: a second of the film.</summary>
    SeekTo = 1,
    /// <summary>The value, likewise: playback ends there.</summary>
    EndAt = 2,
    /// <summary>Play or pause. The text: the way it came, for the log.</summary>
    Toggle = 3,
    /// <summary>The number: the track.</summary>
    PickAudio = 4,
    PickSubtitle = 5,
    /// <summary>The number: 0 the buffering pill's main button, 1 the one that keeps the quality, 2 Back.</summary>
    AnswerPill = 6,
    Retry = 7,
    Leave = 8,
    /// <summary>The text: where the page of the series goes on (<see cref="AppPage.ReadPlayed"/>), or empty.</summary>
    RecordReturn = 9,
    /// <summary>The next episode follows: the server can begin with what every start waits for.</summary>
    BeginStart = 10,
    /// <summary>The playback's figures, for the Options shelf (<see cref="PlayerFace.GiveFigures"/>).</summary>
    ReadFigures = 11,
    /// <summary>The text: how the next episode starts (<see cref="PlayerFace.TakeNext"/>).</summary>
    PlayNext = 12,
    /// <summary>The next episode can't be had: back to the page before.</summary>
    GiveUp = 13,
    /// <summary>The number: whether the subtitles make room. The value: within how many milliseconds.</summary>
    CoverSubtitles = 14,
    /// <summary>The number: whether.</summary>
    HideSubtitles = 15,
    ShowHost = 16,
    LetHostFocus = 17,
    FocusHost = 18,
    FocusPage = 19,
    /// <summary>The text: what has the focus in the drawing now, for a screen reader.</summary>
    Announce = 20,
    /// <summary>The text.</summary>
    Toast = 21,
    ShowVersionNotice = 22,
    HideVersionNotice = 23,
}

/// <summary>What can happen to the film or the page (player_abi/mod.rs's <c>Told</c>).</summary>
public enum PlayerNews : uint
{
    /// <summary>The page began or ended to wait for the film.</summary>
    WaitChanged = 1,
    /// <summary>The first picture is there.</summary>
    FilmBegan = 2,
    FilmEnds = 3,
    HideSkipFeedback = 4,
    /// <summary>A track that the face asked for was tried, whatever became of it.</summary>
    PickEnded = 5,
    /// <summary>The viewer leaves the player or the app.</summary>
    RecordReturn = 6,
    HostFocusCame = 7,
    HostFocusLeft = 8,
    /// <summary>From the system's own controls.</summary>
    SystemSkipBack = 9,
    SystemSkipForward = 10,
}

/// <summary>What became of the wish for a layer to draw in (player_abi/drawing.rs).</summary>
public enum PlayerLayer
{
    Failed = 0,
    /// <summary>The page has no size yet.</summary>
    NoRoom = 1,
    Open = 2,
}

/// <summary>The page with the film, as its face sees it.</summary>
public interface IPlayerFaceHost
{
    /// <summary>Asked at the beginning of every call into the face.</summary>
    PlayerFacts ReadFacts();

    /// <summary>To be done before it returns. The page may call the face meanwhile.</summary>
    void Carry(PlayerRequestKind kind, long number, double value, string text);

    /// <summary>
    /// Makes the element for the drawing and opens the layer in it. It comes in the middle of a call: nothing else of the face may be
    /// called from here, and the focus stays where it is.
    /// </summary>
    PlayerLayer OpenLayer();

    void CloseLayer();
}

/// <summary>What the player was opened with, as far as it is about the film.</summary>
/// <param name="FileId">The file that the viewer picked, or null.</param>
/// <param name="KeepsPlace">It goes on exactly at <paramref name="OverridePosition"/>, without a step back.</param>
/// <param name="IsDebugUrl">A film of the debug server's, of which no server knows anything.</param>
public sealed record PlayerOpening(ItemDetail Title, string? FileId, double? OverridePosition, bool KeepsPlace, bool IsDebugUrl);

/// <summary>
/// Everything over the film that the viewer sees and presses, which is Rust (native/bale-app/src/player_face, by way of
/// native/bale-native/src/player_abi). The page opens one for each visit to the player, tells it what happens to the film, and closes it
/// when it goes. UI thread only. Only on Windows, like the pages.
/// </summary>
public sealed unsafe partial class PlayerFace : IDisposable
{
    private const string Library = "bale_native";
    /// <summary>An answer of Rust's that is a yes.</summary>
    private const int Yes = 1;

    /// <summary>The page's callbacks (player_abi/mod.rs's <c>HostCalls</c>).</summary>
    [StructLayout(LayoutKind.Sequential)]
    internal struct HostCalls
    {
        public nint Context;
        public delegate* unmanaged<nint, int, long, double, byte*, nuint, void> Ask;
        public delegate* unmanaged<nint, PlayerFacts*, void> Facts;
        public delegate* unmanaged<nint, int, int> Layer;
    }

    // Rust knows the page by its number here.
    private static readonly ConcurrentDictionary<nint, PlayerFace> Faces = new();
    private static long s_faces;

    private readonly nint _number = (nint)Interlocked.Increment(ref s_faces);
    private readonly IPlayerFaceHost _host;
    private readonly Action<string, Exception> _fail;
    private ulong _id;

    /// <summary>Opens the face. It draws nothing before it is told something.</summary>
    /// <param name="client">Null: nobody is signed in.</param>
    /// <param name="fail">Logs what an operation of the page's ended with.</param>
    /// <returns>Null, and logged, when it can't be opened: the film plays without controls.</returns>
    public static PlayerFace? Open(SiloClient? client, PlayerOpening opening, ClientAudioCapabilities audio, IPlayerFaceHost host,
        Action<string, Exception> fail)
    {
        var face = new PlayerFace(host, fail);
        Faces[face._number] = face;
        try
        {
            var calls = new HostCalls { Context = face._number, Ask = &OnAsk, Facts = &OnFacts, Layer = &OnLayer };
            var json = Json(json => Write(json, opening, client?.Server, audio));
            var title = opening.Title.Files.Title;
            ulong id = 0;
            var result = client is null ? BaleCoreApi.OpenPlayerFaceOfNobody(title, json, &calls, &id) : client.OpenPlayerFace(title, json, &calls, &id);
            Marshal.ThrowExceptionForHR(result);
            face._id = id;
            return face;
        }
        catch (Exception ex)
        {
            Faces.TryRemove(face._number, out _);
            fail("controls", ex);
            return null;
        }
    }

    private PlayerFace(IPlayerFaceHost host, Action<string, Exception> fail) => (_host, _fail) = (host, fail);

    /// <summary>For opening the layer. 0: it is closed.</summary>
    public ulong Id => _id;

    /// <summary>Another attempt at the film begins.</summary>
    /// <param name="number">The page's own, which never comes again.</param>
    public void BeginAttempt(ulong number) => Check("attempt", bale_player_begin_attempt(_id, number));

    /// <summary>The film goes on with the plan that this play has now.</summary>
    public void TakePlan(PlaybackAttempt play) =>
        play.InRust(viewer => viewer.Session == 0 ? 0 : Check("plan", bale_player_take_plan(_id, viewer.Session, viewer.Attempt)));

    /// <summary>Ten times a second.</summary>
    /// <returns>Something stands before the buffering pill, which hides then.</returns>
    public bool Tick() => Check("tick", bale_player_tick(_id)) == Yes;

    /// <returns>False: the face is gone.</returns>
    public bool Tell(PlayerNews news) => Check("news", bale_player_tell(_id, (uint)news)) >= 0;

    /// <summary>A key, by the number that Windows has for it, before whatever has the focus gets it.</summary>
    /// <param name="hasModifier">Control, Alt or the Windows key is held.</param>
    /// <returns>It goes no further.</returns>
    public bool Key(int key, bool isDown, bool isFirst, bool hasModifier) =>
        Check("key", bale_player_key(_id, key, (isDown ? KeyDown : 0) | (isFirst ? KeyFirst : 0) | (hasModifier ? KeyModifier : 0))) == Yes;

    /// <summary>A key that came to the element with the drawing.</summary>
    /// <param name="sent">The key that the device sent, which Windows may have changed into <paramref name="key"/>.</param>
    public bool KeyInLayer(int key, int sent, bool isDown, bool isFirst) =>
        Check("key", bale_player_key_in_layer(_id, key, sent, (isDown ? KeyDown : 0) | (isFirst ? KeyFirst : 0))) == Yes;

    private const uint KeyDown = 1, KeyFirst = 2, KeyModifier = 4;

    /// <returns>False: the face is gone, and the page leaves by itself.</returns>
    public bool Back() => Check("back", bale_player_back(_id)) >= 0;

    /// <summary>The system's Play or Pause. False: the key of the same press was here already.</summary>
    public bool AcceptsSystemToggle(long nowMs) => bale_player_accepts_system_toggle(_id, nowMs) == Yes;

    /// <summary>How the buffering controller's pill stands.</summary>
    /// <param name="hasCome">It has just come up.</param>
    public void ShowQualityPill(BufferingQualityController controller, bool hasCome) =>
        Check("quality pill", bale_player_quality_pill(_id, controller.Handle, hasCome ? 1 : 0));

    public void ShowQualityNotice(BufferingQualityNotice notice) =>
        Check("quality notice", bale_player_quality_notice(_id, notice == BufferingQualityNotice.Lowered ? 1 : 0));

    /// <summary>Another track plays, or closed captions were found or switched.</summary>
    /// <param name="subtitles">The page's subtitles, by their number in Rust.</param>
    public void ShowTracks(ulong subtitles) => Check("tracks", bale_player_tracks(_id, subtitles));

    /// <summary>The console's outputs as they are now: the next episode's tracks are chosen for them.</summary>
    public void SetOutputs(ClientAudioCapabilities audio)
    {
        var json = Json(json => WriteOutputs(json, audio));
        fixed (byte* text = json) Check("outputs", bale_player_outputs(_id, text, (nuint)json.Length));
    }

    /// <summary>The Options shelf is open and shows the playback's figures: it wants them every second.</summary>
    public bool WantsFigures => (bale_player_shows(_id) & 1) != 0;

    /// <summary>The sign of a wait is up, which an error waits for.</summary>
    public bool ShowsWait => (bale_player_shows(_id) & 2) != 0;

    /// <summary>They can't be read: the shelf shows itself without them.</summary>
    public void GiveNoFigures() => Check("figures", bale_player_figures(_id, null, 0));

    public void GiveFigures(PlaybackStats stats, PlaybackStatsDisplay display)
    {
        var json = BaleCorePlaybackStats.ShelfFigures(stats, display);
        fixed (byte* text = json) Check("figures", bale_player_figures(_id, text, (nuint)json.Length));
    }

    /// <summary>What the figures say of the subtitles, or null.</summary>
    public string? SubtitlesName
    {
        get
        {
            byte* name = null;
            nuint length = 0;
            return Check("subtitles", bale_player_subtitles_name(_id, &name, &length)) == 0 ? Take(name, length) : null;
        }
    }

    /// <summary>The next episode's title and tracks, once.</summary>
    /// <param name="start">What came with <see cref="PlayerRequestKind.PlayNext"/>.</param>
    public (ItemDetail Title, PlaybackSelection Tracks) TakeNext(string start, string? library)
    {
        using var json = JsonDocument.Parse(start);
        var page = BaleCorePage.Own(bale_player_next_title(_id)) ?? throw new InvalidOperationException("There is no next episode.");
        var title = page.Detail() with { LibraryId = library };
        if (json.RootElement.GetProperty("episode_number_end") is { ValueKind: JsonValueKind.Number } end)
            title = title with { EpisodeNumberEnd = end.GetInt64() };
        return (title, AppPage.ReadTracks(json.RootElement.GetProperty("launch")));
    }

    /// <summary>The element with the drawing has another size, in effective pixels.</summary>
    public void Resize(double width, double height, float scale) =>
        Check("resize", bale_player_resize(_id, (float)width, (float)height, scale));

    /// <summary>The viewer has left: the drawing goes, and so do the calls to the server.</summary>
    public void Dispose()
    {
        if (_id == 0) return;
        // What it asks as it closes still finds it here.
        Check("close", bale_player_close(_id));
        _id = 0;
        Faces.TryRemove(_number, out _);
    }

    private static void Write(Utf8JsonWriter json, PlayerOpening opening, Uri? server, ClientAudioCapabilities audio)
    {
        json.WriteString("library", opening.Title.LibraryId);
        json.WriteString("file", opening.FileId);
        if (opening.OverridePosition is { } position && double.IsFinite(position)) json.WriteNumber("override_position", position);
        json.WriteBoolean("keeps_place", opening.KeepsPlace);
        json.Number("episode_number_end", opening.Title.EpisodeNumberEnd);
        json.WriteBoolean("is_debug_url", opening.IsDebugUrl);
        json.WriteString("server", server?.AbsoluteUri ?? string.Empty);
        var clock = CultureInfo.CurrentCulture.DateTimeFormat;
        json.WriteStartObject("clock");
        json.WriteString("pattern", clock.ShortTimePattern);
        json.WriteString("separator", clock.TimeSeparator);
        json.WriteString("am", clock.AMDesignator);
        json.WriteString("pm", clock.PMDesignator);
        json.WriteEndObject();
        WriteOutputs(json, audio);
    }

    private static void WriteOutputs(Utf8JsonWriter json, ClientAudioCapabilities audio)
    {
        json.Record("audio", audio, AutoTracksJson.Default.ClientAudioCapabilities);
        AppPage.WriteDisplay(json, DisplayVersionMatch.Current);
    }

    private static byte[] Json(Action<Utf8JsonWriter> write)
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

    private static string Take(byte* text, nuint length)
    {
        try { return Encoding.UTF8.GetString(text, checked((int)length)); }
        finally { bale_ui_free(text, length); }
    }

    /// <summary>A face that is closed hears nothing more; everything else that fails is logged.</summary>
    private int Check(string what, int result)
    {
        if (result < 0 && _id != 0) _fail("controls " + what, Marshal.GetExceptionForHR(result)!);
        return result;
    }

    // Nothing may be thrown back into Rust.

    [UnmanagedCallersOnly]
    private static void OnAsk(nint context, int kind, long number, double value, byte* text, nuint length)
    {
        if (!Faces.TryGetValue(context, out var face)) return;
        try
        {
            face._host.Carry((PlayerRequestKind)kind, number, value, length == 0 ? string.Empty : Encoding.UTF8.GetString(text, checked((int)length)));
        }
        catch (Exception ex) { face._fail("request " + (PlayerRequestKind)kind, ex); }
    }

    [UnmanagedCallersOnly]
    private static void OnFacts(nint context, PlayerFacts* facts)
    {
        if (!Faces.TryGetValue(context, out var face)) return;
        try { *facts = face._host.ReadFacts(); }
        catch (Exception ex) { face._fail("facts", ex); }
    }

    [UnmanagedCallersOnly]
    private static int OnLayer(nint context, int opens)
    {
        if (!Faces.TryGetValue(context, out var face)) return (int)PlayerLayer.Failed;
        try
        {
            if (opens != 0) return (int)face._host.OpenLayer();
            face._host.CloseLayer();
        }
        catch (Exception ex) { face._fail("player layer", ex); }
        return (int)PlayerLayer.Failed;
    }

    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_close(ulong player);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_begin_attempt(ulong player, ulong number);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_take_plan(ulong player, nint viewer, ulong attempt);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_tick(ulong player);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_tell(ulong player, uint news);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_key(ulong player, int key, uint flags);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_key_in_layer(ulong player, int key, int sent, uint flags);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_back(ulong player);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_accepts_system_toggle(ulong player, long nowMs);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_quality_pill(ulong player, BufferingHandle controller, int hasCome);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_quality_notice(ulong player, int isLowered);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_tracks(ulong player, ulong subtitles);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_outputs(ulong player, byte* json, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_figures(ulong player, byte* json, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_shows(ulong player);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_subtitles_name(ulong player, byte** name, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern nint bale_player_next_title(ulong player);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_resize(ulong player, float width, float height, float scale);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_ui_free(byte* text, nuint length);
}
