namespace Bale.Core.Detail;

/// <summary>What the viewer changes while a page of theirs is off the screen.</summary>
public sealed partial class DetailFeed
{
    private int _changes;
    // Those of tracks have a line of their own.
    private readonly List<Task> _flagWrites = [];

    /// <summary>
    /// Another number than before: what a page shows may be old. It moves when a flag's or a track choice's write starts and
    /// when it ends, and when the player closes.
    /// </summary>
    public int Changes => Volatile.Read(ref _changes);

    /// <summary>Something has played, or is being written.</summary>
    public void NoteChange() => Interlocked.Increment(ref _changes);

    /// <summary>
    /// Waits for the flags and track choices already on their way to the server, so that a read after it has them in its
    /// answer; at most <see cref="TrackChoiceSettleTimeout"/> for all of them together. One that fails is its caller's to tell.
    /// </summary>
    public async Task WhenWritesSettledAsync()
    {
        var tracks = WhenTrackChoicesSavedAsync(TrackChoiceSettleTimeout);
        var deadline = Task.Delay(TrackChoiceSettleTimeout);
        Task[] flags;
        lock (_flagWrites) flags = _flagWrites.ToArray();
        foreach (var flag in flags) await Task.WhenAny(flag, deadline).ConfigureAwait(false);
        await tracks.ConfigureAwait(false);
    }

    /// <summary>A title as the server has it now: read anew, and once more when something is written meanwhile.</summary>
    public async Task<ItemDetail> ReadAgainAsync(string contentId, string? library = null)
    {
        while (true)
        {
            var changes = Changes;
            Forget(contentId);
            var title = await GetAsync(contentId, library).ConfigureAwait(false);
            if (changes == Changes) return title;
        }
    }

    private void KeepFlagWrite(Task write)
    {
        lock (_flagWrites)
        {
            _flagWrites.RemoveAll(sent => sent.IsCompleted);
            _flagWrites.Add(write);
        }
    }
}
