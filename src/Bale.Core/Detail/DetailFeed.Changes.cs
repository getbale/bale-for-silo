namespace Bale.Core.Detail;

/// <summary>What the viewer changes while a page of theirs is off the screen. Rust counts it (native/bale-core/src/title_calls/memory.rs).</summary>
public sealed partial class DetailFeed
{
    /// <summary>Something has played: what a page shows may be old.</summary>
    public void NoteChange() => _native.NoteTitleChange();
}
