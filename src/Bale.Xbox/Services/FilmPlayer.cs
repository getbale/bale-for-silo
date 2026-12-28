using System.Runtime.InteropServices;
using Bale.Core.Native;
using Bale.Core.Playback;
using Windows.Media.Playback;

namespace Bale.Xbox.Services;

/// <summary>
/// One mount's film (<see cref="Bale.Core.Native.Film"/>, which is Rust) as the page's transport and seeks know a player. It exists
/// before the film has a picture, so that the reader can open first. UI thread only.
/// </summary>
internal sealed class FilmPlayer : PlaybackBackend
{
    private readonly Action<FilmPlayer, FilmNews> _hear;
    private readonly Action<Action> _later;
    private readonly Session _session;
    private readonly TaskCompletionSource<double> _reader = new(TaskCreationOptions.RunContinuationsAsynchronously);
    private readonly TaskCompletionSource _opened = new(TaskCreationOptions.RunContinuationsAsynchronously);
    private TaskCompletionSource<FilmNews>? _audio;
    private bool _isOpen;

    static FilmPlayer() => Film.WriteLog = WriteLines;

    /// <param name="hear">Hears of the film from its picture on. What came before that is in the two tasks.</param>
    /// <param name="later">Has the UI thread do something once it is free.</param>
    internal FilmPlayer(Action<FilmPlayer, FilmNews> hear, Action<Action> later)
    {
        (_hear, _later) = (hear, later);
        Film = new(Hear);
        _session = new(this);
        // Nobody waits for a film that was closed before it had opened.
        Observe(_reader.Task);
        Observe(_opened.Task);
    }

    internal Film Film { get; }

    /// <summary>The player second at which the film's clock begins, or why its reader didn't open.</summary>
    internal Task<double> ReaderOpened => _reader.Task;

    /// <summary>The page has heard that the film has its picture, or why it has none.</summary>
    internal Task Opened => _opened.Task;

    /// <summary>A remux or an HLS film: the source can't go back.</summary>
    internal bool IsForwardOnly { get; set; }

    public override PlaybackBackendSession PlaybackSession => _session;

    public override string Name => "IMFMediaEngine";

    public override void Play() => Run(plays: true);

    public override void Pause() => Run(plays: false);

    private void Run(bool plays)
    {
        // The film opens paused, and the page says what follows once it has.
        if (!_isOpen || !Film.Play(plays)) return;
        _session.Changed();
        // The caller finishes first what it is doing.
        _later(() => _hear(this, new(FilmNewsKind.Runs)));
    }

    /// <summary>
    /// Plays the file's audio track with this place in the catalog. Answers <see cref="FilmNewsKind.AudioPlays"/>,
    /// <see cref="FilmNewsKind.AudioReopens"/> or <see cref="FilmNewsKind.AudioFailed"/>.
    /// </summary>
    internal async Task<FilmNews> ChooseAudioAsync(long track, CancellationToken token)
    {
        var chosen = _audio = new(TaskCreationOptions.RunContinuationsAsynchronously);
        Film.ChooseAudio(track);
        return await chosen.Task.WaitAsync(token);
    }

    private void Hear(FilmNews news)
    {
        switch (news.Kind)
        {
            case FilmNewsKind.ReaderOpened:
                _reader.TrySetResult(news.Value);
                break;
            case FilmNewsKind.NotOpened when _reader.TrySetException(news.Failure!) || _opened.TrySetException(news.Failure!):
                break;
            case FilmNewsKind.Opened:
                _isOpen = true;
                try { _hear(this, news); }
                finally { _opened.TrySetResult(); }
                break;
            // Before that it was the film's own way to its start.
            case FilmNewsKind.SeekLanded when _isOpen:
                _session.Landed();
                break;
            case FilmNewsKind.SeekRefused when _isOpen:
                _session.Refused(news.HResult);
                break;
            case FilmNewsKind.SeekLanded or FilmNewsKind.SeekRefused:
                break;
            case FilmNewsKind.AudioPlays or FilmNewsKind.AudioReopens or FilmNewsKind.AudioFailed:
                _audio?.TrySetResult(news);
                break;
            case FilmNewsKind.Runs:
                _session.Changed();
                _hear(this, news);
                break;
            default:
                _hear(this, news);
                break;
        }
    }

    private static void Observe(Task task) => _ = task.ContinueWith(static failed => _ = failed.Exception,
        CancellationToken.None, TaskContinuationOptions.OnlyOnFaulted | TaskContinuationOptions.ExecuteSynchronously, TaskScheduler.Default);

    private static void WriteLines(string[] lines)
    {
#if DEBUG_SERVER
        Log.Lines(lines);
#else
        foreach (var line in lines) Log.Info(line);
#endif
    }

    /// <summary>The film's clock and state.</summary>
    private sealed class Session(FilmPlayer player) : PlaybackBackendSession
    {
        public override TimeSpan Position
        {
            get => TimeSpan.FromSeconds(player.Film.Now().Position);
            set => player.Film.Seek(value.TotalSeconds);
        }

        public override MediaPlaybackState PlaybackState => (MediaPlaybackState)player.Film.Now().Runs;

        public override bool CanSeek => !player.IsForwardOnly && player.Film.Now().Duration is > 0 and < double.PositiveInfinity;

        public override double PlaybackRate => 1;

        public override uint NaturalVideoWidth => player.Film.Now().Width;

        public override uint NaturalVideoHeight => player.Film.Now().Height;

        public override IReadOnlyList<(double Start, double End)> SeekableRanges() =>
            CanSeek ? ((double Start, double End)[])[(0, player.Film.Now().Duration)] : [];

        internal void Changed() => RaiseStateChanged();

        internal void Landed() => RaiseSeekCompleted();

        internal void Refused(int hresult) => RaiseSeekRefused(Marshal.GetExceptionForHR(hresult) ?? new InvalidOperationException());
    }
}
