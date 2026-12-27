using System.Text.Json;
using System.Text.Json.Serialization;

namespace Bale.Core.Tests.Reference;

// The journal as C# kept it until Rust did (native/bale-core/src/player_session/journal.rs), unchanged. An update of the app
// reads what this wrote, and an older version reads what Rust writes.

// Wire samples from shared/src/commonMain/kotlin/org/siloserver/silo/network/apiv2/PlaybackV2Api.kt.
public sealed record PlaybackProgressV2(string InstallationId, long Sequence, double Position, bool IsPaused);
public sealed record PlaybackStopV2(string InstallationId, string StopId, long? Sequence = null, double? Position = null, bool? IsPaused = null);
public sealed record PlaybackPosition(double Position, bool IsPaused);

/// <summary>
/// No credentials. LoginId is the platform's persisted saved-login identity, not an access token.
/// repository/SequencedPlayback.kt never replays under another login, account, profile, origin or installation.
/// </summary>
public sealed record PlaybackJournalOwner(string Origin, string LoginId, string AccountId, string ProfileId, string InstallationId);

/// <summary>
/// Immutable journal state for a known session. The pending sample/stop must be saved before dispatch.
/// LastPosition survives a successful progress receipt so crash cleanup can stop at the last recorded position.
/// </summary>
public sealed record PlaybackJournalEntry(PlaybackJournalOwner Owner, string SessionId)
{
    public long Sequence { get; init; }
    public PlaybackPosition? LastPosition { get; init; }
    public PlaybackProgressV2? Progress { get; init; }
    public PlaybackStopV2? Stop { get; init; }
    public bool Terminal { get; init; }
}

/// <summary>
/// repository/SequencedPlayback.kt's PlaybackJournalStore: atomic durable writes complete before returning;
/// a failed write prevents dispatch. Give a journal one coordinator at a time.
/// </summary>
public interface IPlaybackJournal
{
    Task<IReadOnlyList<PlaybackJournalEntry>> ReadAsync(CancellationToken cancellationToken = default);
    Task WriteAsync(IReadOnlyList<PlaybackJournalEntry> entries, CancellationToken cancellationToken = default);
}

/// <summary>Tests and process-local use only; this implementation cannot survive process death.</summary>
public sealed class InMemoryPlaybackJournal : IPlaybackJournal
{
    private readonly object _sync = new();
    private PlaybackJournalEntry[] _entries = [];

    public Task<IReadOnlyList<PlaybackJournalEntry>> ReadAsync(CancellationToken cancellationToken = default)
    {
        cancellationToken.ThrowIfCancellationRequested();
        lock (_sync) return Task.FromResult<IReadOnlyList<PlaybackJournalEntry>>(_entries.ToArray());
    }

    public Task WriteAsync(IReadOnlyList<PlaybackJournalEntry> entries, CancellationToken cancellationToken = default)
    {
        cancellationToken.ThrowIfCancellationRequested();
        lock (_sync) _entries = entries.ToArray();
        return Task.CompletedTask;
    }
}

/// <summary>
/// Durable PlaybackJournalStore from shared/src/commonMain/kotlin/org/siloserver/silo/repository/SequencedPlayback.kt.
/// The platform supplies a path inside its private application data directory.
/// </summary>
public sealed class FilePlaybackJournal(string path) : IPlaybackJournal
{
    public async Task<IReadOnlyList<PlaybackJournalEntry>> ReadAsync(CancellationToken cancellationToken = default)
    {
        try
        {
            await using var stream = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
            return await JsonSerializer.DeserializeAsync(stream, PlaybackJournalReferenceJson.Default.PlaybackJournalEntryArray, cancellationToken)
                .ConfigureAwait(false) ?? throw new InvalidDataException("The playback journal is empty.");
        }
        catch (FileNotFoundException) { return []; }
        catch (DirectoryNotFoundException) { return []; }
    }

    public async Task WriteAsync(IReadOnlyList<PlaybackJournalEntry> entries, CancellationToken cancellationToken = default)
    {
        var temporary = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(path))!);
            await using (var stream = new FileStream(temporary, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            {
                await JsonSerializer.SerializeAsync(stream, entries.ToArray(), PlaybackJournalReferenceJson.Default.PlaybackJournalEntryArray,
                    cancellationToken).ConfigureAwait(false);
                // Never acknowledge a pending mutation until its complete snapshot is on disk.
                stream.Flush(flushToDisk: true);
            }
            cancellationToken.ThrowIfCancellationRequested();
            File.Move(temporary, path, overwrite: true);
        }
        finally
        {
            if (File.Exists(temporary)) File.Delete(temporary);
        }
    }
}

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower,
    DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull)]
[JsonSerializable(typeof(PlaybackJournalEntry[]))]
internal partial class PlaybackJournalReferenceJson : JsonSerializerContext;
