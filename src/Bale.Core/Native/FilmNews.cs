using System.Runtime.InteropServices;
using System.Text;

namespace Bale.Core.Native;

/// <summary>What happened to a film (native/bale-native/src/film/notice.rs says what comes with each).</summary>
public enum FilmNewsKind
{
    /// <summary>Its bytes can be read. The value: the player second at which its clock begins.</summary>
    ReaderOpened = 1,
    /// <summary>It has a picture and is paused.</summary>
    Opened = 2,
    NotOpened = 3,
    /// <summary>The engine can't go on with an open film.</summary>
    Broke = 4,
    /// <summary>The decoded pictures aren't what the plan promised, and none of them was shown.</summary>
    WrongPicture = 5,
    /// <summary>It plays, is paused or waits, other than before.</summary>
    Runs = 6,
    PictureSize = 7,
    /// <summary>The value of both: the performance counter in seconds.</summary>
    WaitBegan = 8,
    WaitEnded = 9,
    SeekLanded = 10,
    SeekRefused = 11,
    Ended = 12,
    /// <summary>One of the system's media controls: <see cref="FilmNews.Button"/>.</summary>
    Button = 13,
    AudioPlays = 14,
    /// <summary>The film has to be opened once more for the track that was picked.</summary>
    AudioReopens = 15,
    AudioFailed = 16,
    /// <summary>Debug builds: the observer of the film's frames, which the host has to destroy before it closes the film.</summary>
    Observes = 17,
}

public enum FilmButton { Play = 1, Pause = 2, Forward = 3, Back = 4 }

/// <summary>Why a film didn't open, or an audio track.</summary>
public enum FilmFailure
{
    None = 0,
    /// <summary>By the page: <see cref="Film.Interrupt"/> or <see cref="Film.Close"/>.</summary>
    Cancelled = 1,
    /// <summary>The server has let go of the one response that a progressive film is (409).</summary>
    RangeRefused = 2,
    /// <summary>The playlist's segments from here to its end hold no media: the film ends here.</summary>
    EmptyTail = 3,
    /// <summary>The library that hands over packets can't open it.</summary>
    PacketsRefused = 4,
    /// <summary>These settings can't play it.</summary>
    Unplayable = 5,
    /// <summary>The planned audio track isn't there, or can't be decoded.</summary>
    Audio = 6,
    /// <summary>The server or FFmpeg.</summary>
    Refused = 7,
    /// <summary>The media engine.</summary>
    Engine = 8,
    /// <summary>A mistake in Bale's own code.</summary>
    Panicked = 9,
}

/// <summary>notice.rs's <c>Notice</c>.</summary>
[StructLayout(LayoutKind.Sequential)]
internal unsafe struct Notice
{
    public ulong Film;
    public int Kind;
    public int Detail;
    public int Code;
    public uint Flags;
    public double Value;
    public void* Data;
    public nuint Count;
    public nint Handle;
}

public sealed record FilmNews(FilmNewsKind Kind)
{
    private const uint First = 1, Second = 2, Third = 4;

    public double Value { get; private init; }
    /// <summary>A number of Windows' <c>MediaPlaybackState</c>.</summary>
    public int State { get; private init; }
    public FilmButton Button { get; private init; }
    /// <summary>The streams of subtitles in the film whose decoder opened.</summary>
    public int[] SubtitleStreams { get; private init; } = [];
    /// <summary>The track came into the stream that played already, so Media Foundation doesn't know of it.</summary>
    public bool IsFed { get; private init; }
    /// <summary>The track that plays until the film opens again, by its place in the film.</summary>
    public int PlayedBefore { get; private init; }
    public nint Observer { get; private init; }
    /// <summary>Of the three that tell of one.</summary>
    public FilmFailedException? Failure { get; private init; }
    /// <summary>Why the engine refused a seek.</summary>
    public int HResult { get; private init; }

    internal static unsafe FilmNews From(in Notice notice) => new((FilmNewsKind)notice.Kind)
    {
        Value = notice.Value,
        State = notice.Detail,
        Button = (FilmButton)notice.Detail,
        SubtitleStreams = notice.Kind == (int)FilmNewsKind.Opened ? new ReadOnlySpan<int>(notice.Data, checked((int)notice.Count)).ToArray() : [],
        IsFed = (notice.Flags & First) != 0,
        PlayedBefore = notice.Kind == (int)FilmNewsKind.AudioReopens ? checked((int)notice.Count) : 0,
        Observer = notice.Handle,
        HResult = notice.Code,
        Failure = (FilmNewsKind)notice.Kind is FilmNewsKind.NotOpened or FilmNewsKind.Broke or FilmNewsKind.AudioFailed
            ? new((FilmFailure)notice.Detail, notice.Code, Reason(notice))
            {
                IsNetwork = (notice.Flags & First) != 0,
                IsDecoder = (notice.Flags & Second) != 0,
                WasEngine = (notice.Flags & Third) != 0,
            }
            : null,
    };

    private static unsafe string? Reason(in Notice notice) => notice.Detail == (int)FilmFailure.Unplayable && notice.Data != null
        ? Encoding.UTF8.GetString((byte*)notice.Data, checked((int)notice.Count)) : null;
}

/// <param name="hresult">Whatever failed gives it. A cancelled opening has none.</param>
/// <param name="reason">A sentence of Bale's own, with nothing of the server's in it.</param>
public sealed class FilmFailedException : Exception
{
    private const int Cancelled = unchecked((int)0x8013153B);

    public FilmFailedException(FilmFailure kind, int hresult, string? reason = null) : base(reason ?? $"The film failed ({kind}).")
    {
        Kind = kind;
        HResult = hresult == 0 && kind == FilmFailure.Cancelled ? Cancelled : hresult;
    }

    public FilmFailure Kind { get; }
    public bool IsNetwork { get; init; }
    public bool IsDecoder { get; init; }
    /// <summary>Everything up to the engine had opened.</summary>
    public bool WasEngine { get; init; }
}
