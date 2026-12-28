using System.Buffers;
using System.Collections.Concurrent;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Native;

/// <summary>
/// One film from its reader's opening to its close, which is Rust (native/bale-native/src/film, by way of film_abi.rs): the reader,
/// FFmpegInteropX, the media engine, the system's media controls and the order in which they open and close. Every call is the UI
/// thread's and returns at once; what becomes of the film comes as <see cref="FilmNews"/>, on that thread and in the order in which
/// it happened, until <see cref="Close"/>. Only on Windows, like the pages.
/// </summary>
public sealed unsafe partial class Film
{
    private const string Library = "bale_native";
    /// <summary>Rust's answer that something didn't change, or isn't so.</summary>
    private const int No = 1;
    private const int InvalidArgument = unchecked((int)0x80070057);

    /// <summary>film/shared.rs's <c>HostCalls</c>.</summary>
    [StructLayout(LayoutKind.Sequential)]
    private struct HostCalls
    {
        public delegate* unmanaged<byte*, nuint, void> Log;
        public delegate* unmanaged<Notice*, void> Notice;
        public delegate* unmanaged<ulong, int, int, void> Closed;
    }

    /// <summary>film_abi.rs's <c>Reading</c>.</summary>
    [StructLayout(LayoutKind.Sequential)]
    private struct Reading(FilmStart start)
    {
        public double Place = start.Place;
        public double LookAhead = start.LookAhead;
        public nint Packets = start.Packets;
        public double Tolerance = start.Tolerance;
        public int Older = start.OlderReader ?? -1;
        public int Reserved;
    }

    private static readonly ConcurrentDictionary<ulong, Film> Films = new();

    /// <summary>Writes lines to the app's log, from any thread. No line holds an address, a header or a text of the server's.</summary>
    public static Action<string[]> WriteLog { get; set; } = _ => { };

    private readonly Action<FilmNews> _hear;
    private readonly TaskCompletionSource<bool> _closed = new(TaskCreationOptions.RunContinuationsAsynchronously);
    private FilmMoment _last;

    /// <summary>A film that has nothing yet.</summary>
    /// <param name="hear">Hears of it on the UI thread.</param>
    public Film(Action<FilmNews> hear)
    {
        _hear = hear;
        var calls = new HostCalls { Log = &OnLog, Notice = &OnNotice, Closed = &OnClosed };
        ulong number = 0;
        Marshal.ThrowExceptionForHR(bale_film_create(&calls, &number));
        Number = number;
        Films[number] = this;
    }

    /// <summary>Never 0, and never the same twice: the subtitles know their film by it as well.</summary>
    public ulong Number { get; }

    /// <summary>The film's picture and sound have ended, on a thread of its own. Only after <see cref="Close"/>.</summary>
    public Action? EngineClosed { get; set; }

    /// <summary>Everything of the film has closed, whatever came of it. Whether the renderer's device was held until then.</summary>
    public Task<bool> Closed => _closed.Task;

    /// <summary>Opens the reader of what this play plays now.</summary>
    public void Read(PlaybackAttempt play, FilmStart start)
    {
        var result = play.InRust(viewer =>
        {
            var reading = new Reading(start);
            return bale_film_read(Number, viewer.Session, viewer.Attempt, &reading);
        });
        if (result == InvalidArgument) throw new InvalidDataException("The playback plan has no playable stream.");
        Marshal.ThrowExceptionForHR(result);
    }

    /// <summary>What the film will be opened with.</summary>
    public FilmOpening Ask(FilmOpeningQuestion question, TitleFiles files)
    {
        byte* answer = null;
        nuint length = 0;
        var json = Json(question.Write);
        fixed (byte* text = json)
            Marshal.ThrowExceptionForHR(bale_film_ask(Number, files.Title, text, (nuint)json.Length, &answer, &length));
        return Take(answer, length, BaleCoreJson.Default.FilmOpening);
    }

    /// <summary>Opens everything but the reader, up to the first picture, as the last answer to <see cref="Ask"/> said.</summary>
    /// <param name="place">The ContainerVisual that the film fills, borrowed for the call.</param>
    /// <param name="size">The size of its place in pixels.</param>
    /// <param name="meter">The visit's, for every film of it.</param>
    public void Open(FilmRequest request, nint place, (uint Width, uint Height) size, PlaybackSmoothnessMeter meter)
    {
        var json = JsonSerializer.SerializeToUtf8Bytes(request, BaleCoreJson.Default.FilmRequest);
        fixed (byte* text = json)
            Marshal.ThrowExceptionForHR(bale_film_open(Number, place, size.Width, size.Height, meter.Handle, text, (nuint)json.Length));
    }

    /// <summary>The film's place has another size, in pixels.</summary>
    public void Resize(uint width, uint height) => bale_film_resize(Number, width, height);

    /// <summary>The film counts as playing or paused from here on. False: it did before.</summary>
    public bool Play(bool plays) => bale_film_play(Number, plays ? 1 : 0) == 0;

    /// <summary>To a place in player seconds. <see cref="FilmNewsKind.SeekLanded"/> or <see cref="FilmNewsKind.SeekRefused"/> follows.</summary>
    public void Seek(double seconds) => Marshal.ThrowExceptionForHR(bale_film_seek(Number, seconds));

    /// <summary>Plays the file's audio track with this place in the catalog. One of the three kinds of news about audio follows.</summary>
    public void ChooseAudio(long track) => Marshal.ThrowExceptionForHR(bale_film_choose_audio(Number, track));

    /// <summary>Ends an opening that takes too long. The film still has to be closed.</summary>
    public void Interrupt() => bale_film_interrupt(Number);

    /// <summary>Ends the film, whatever it is doing. No news follows.</summary>
    /// <returns>The next mount of the same play has to go without the library that hands over packets.</returns>
    public bool Close() => bale_film_close(Number) == No;

    /// <summary>Where the film is or, once it is closed, was.</summary>
    public FilmMoment Now()
    {
        FilmMoment moment;
        if (bale_film_now(Number, &moment) >= 0) _last = moment;
        return _last;
    }

    /// <summary>What the film's reader has counted. Neither is there before the reader is, nor once the film is closed.</summary>
    public (FileReads? File, ForwardReads? Forward) Reads()
    {
        const int isFile = 1, isForward = 2, hasFailed = 4, givesParts = 8;
        NativeFileReads file;
        NativeForwardReads forward;
        var answer = bale_film_reading(Number, &file, &forward);
        if (answer <= 0) return default;
        if ((answer & isForward) != 0) return (null, ForwardReads.From(forward));
        return (answer & isFile) != 0 ? (FileReads.From(file, (answer & hasFailed) != 0, (answer & givesParts) != 0), null) : default;
    }

    /// <summary>The streams that play and who decodes them. Asks for them to be read again, which the next call has.</summary>
    public FilmFigures? Figures()
    {
        byte* json = null;
        nuint length = 0;
        return bale_film_figures(Number, &json, &length) == 0 && json != null ? Take(json, length, BaleCoreJson.Default.FilmFigures) : null;
    }

#if DEBUG_SERVER
    /// <summary>Opens the reader of a file that belongs to nobody. <paramref name="plan"/> was made up for it.</summary>
    public void ReadFile(string address, PlaybackPlan plan, FilmStart start)
    {
        var reading = new Reading(start);
        var url = Encoding.UTF8.GetBytes(address);
        var json = JsonSerializer.SerializeToUtf8Bytes(plan, PlaybackPlanJson.Default.PlaybackPlan);
        fixed (byte* text = url)
        fixed (byte* planText = json)
            Marshal.ThrowExceptionForHR(bale_film_read_file(Number, text, (nuint)url.Length, planText, (nuint)json.Length, &reading));
    }

    /// <summary>The bytes of the file, for a look into it from any thread but the UI's.</summary>
    public Stream OpenFile() => new FilmFile(Number);
#endif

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

    private static T Take<T>(byte* text, nuint length, System.Text.Json.Serialization.Metadata.JsonTypeInfo<T> type)
    {
        try { return JsonSerializer.Deserialize(new ReadOnlySpan<byte>(text, checked((int)length)), type)!; }
        finally { bale_ui_free(text, length); }
    }

    // Nothing may be thrown back into Rust.

    [UnmanagedCallersOnly]
    private static void OnLog(byte* text, nuint length)
    {
        try { WriteLog(Encoding.UTF8.GetString(text, checked((int)length)).Split('\n', StringSplitOptions.RemoveEmptyEntries)); }
        catch (Exception) { }
    }

    [UnmanagedCallersOnly]
    private static void OnNotice(Notice* notice)
    {
        if (!Films.TryGetValue(notice->Film, out var film)) return;
        try { film._hear(FilmNews.From(in *notice)); }
        catch (Exception ex) { Failed(((FilmNewsKind)notice->Kind).ToString(), ex); }
    }

    [UnmanagedCallersOnly]
    private static void OnClosed(ulong number, int phase, int heldDevice)
    {
        const int engine = 1;
        if (!Films.TryGetValue(number, out var film)) return;
        if (phase == engine)
        {
            try { film.EngineClosed?.Invoke(); }
            catch (Exception ex) { Failed("close", ex); }
            return;
        }
        Films.TryRemove(number, out _);
        film._closed.TrySetResult(heldDevice != 0);
    }

    private static void Failed(string what, Exception ex)
    {
        try { WriteLog([$"player: film {what} type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}"]); }
        catch (Exception) { }
    }

    [DllImport(Library, ExactSpelling = true)] private static extern int bale_film_create(HostCalls* calls, ulong* film);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_film_read(ulong film, nint viewer, ulong attempt, Reading* reading);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_film_ask(ulong film, BaleCorePage title, byte* json, nuint length, byte** answer, nuint* answerLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_film_open(ulong film, nint place, uint width, uint height, SmoothnessHandle meter, byte* json, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_film_resize(ulong film, uint width, uint height);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_film_play(ulong film, int plays);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_film_seek(ulong film, double seconds);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_film_choose_audio(ulong film, long track);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_film_interrupt(ulong film);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_film_close(ulong film);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_film_now(ulong film, FilmMoment* moment);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_film_reading(ulong film, NativeFileReads* file, NativeForwardReads* forward);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_film_figures(ulong film, byte** json, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_ui_free(byte* text, nuint length);
#if DEBUG_SERVER
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_film_read_file(ulong film, byte* address, nuint addressLength, byte* plan, nuint planLength, Reading* reading);
#endif
}
