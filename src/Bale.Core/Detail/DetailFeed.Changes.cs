namespace Bale.Core.Detail;

/// <summary>What the viewer changes while a page of theirs is off the screen. Rust counts it (native/bale-core/src/title_calls/memory.rs).</summary>
public sealed partial class DetailFeed
{
    /// <summary>Something has played: what a page shows may be old.</summary>
    public void NoteChange() => _native.NoteTitleChange();

    /// <summary>
    /// Waits for the track choices already on their way to the server, so that a start of the player after it finds them there;
    /// at most 1.5 s for all of them together (tvOS SiloAPI.watchDetail settlePendingWrites; Android's 1.5 s flush before a load,
    /// SeriesTrackChoiceWriter.kt reconcile). One that fails is its caller's to tell.
    /// </summary>
    public Task WhenTrackChoicesSavedAsync() => _native.RunAsync("title.settle_tracks", CancellationToken.None);
}
