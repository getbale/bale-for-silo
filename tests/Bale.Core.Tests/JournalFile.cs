using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>A place for a play's journal, and the journal as the app's C# read it before Rust did.</summary>
internal sealed class JournalFile : IDisposable
{
    private readonly string _folder = System.IO.Path.Combine(System.IO.Path.GetTempPath(), "bale-journal-" + Guid.NewGuid().ToString("N"));

    /// <summary>Its folder isn't there yet.</summary>
    public string Path => System.IO.Path.Combine(_folder, "playback.v1.json");

    public FilePlaybackJournal Journal => new(Path);

    public async Task<PlaybackJournalEntry> EntryAsync() => Assert.Single(await Journal.ReadAsync());

    public void Dispose()
    {
        if (Directory.Exists(_folder)) Directory.Delete(_folder, recursive: true);
    }
}
