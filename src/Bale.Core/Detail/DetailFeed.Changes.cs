namespace Bale.Core.Detail;

/// <summary>What the viewer changes while a page of theirs is off the screen. Rust counts it (native/bale-core/src/title_calls/memory.rs).</summary>
public sealed partial class DetailFeed
{
    /// <summary>
    /// Another number than before: what a page shows may be old. It moves when a flag's or a track choice's write starts and
    /// when it ends, and when the player closes.
    /// </summary>
    public ulong Changes => _native.TitleChanges();

    /// <summary>Something has played.</summary>
    public void NoteChange() => _native.TitleChanges(note: true);

    /// <summary>
    /// Waits for the flags and track choices already on their way to the server, so that a read after it has them in its
    /// answer; at most 1.5 s for all of them together. One that fails is its caller's to tell.
    /// </summary>
    public Task WhenWritesSettledAsync() => _native.RunAtOnceAsync("title.settle");

    /// <summary>
    /// <see cref="WhenWritesSettledAsync"/> for the track choices alone (tvOS SiloAPI.watchDetail settlePendingWrites; Android's
    /// 1.5 s flush before a load, SeriesTrackChoiceWriter.kt reconcile): all that a start of the player depends on.
    /// </summary>
    public Task WhenTrackChoicesSavedAsync() => _native.RunAtOnceAsync("title.settle_tracks");

    /// <summary>A title as the server has it now: read anew, and once more when something is written meanwhile.</summary>
    public Task<ItemDetail> ReadAgainAsync(string contentId, string? library = null) => ReadAsync("title.now", contentId, library);
}
