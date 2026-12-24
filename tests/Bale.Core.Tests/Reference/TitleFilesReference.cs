// What C# read of a title's files until they stayed in Rust (docs/rust-port.md, step 4c), for the C# originals of the rules that
// choose among them. For differential tests only.
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Microsoft.Kiota.Serialization.Json;

namespace Bale.Core.Tests.Reference;

/// <summary>
/// The generated client's lists, the viewer's history and the server's subtitle settings, which <see cref="ItemDetail"/> had as
/// fields. It has only the handle that asks Rust now. They are kept here by that handle, and the originals read them on the title
/// as they always did (<see cref="TitleFilesOfTheOriginals"/>).
/// </summary>
internal sealed record TitleFilesReference(IReadOnlyList<FileVersion> Versions, IReadOnlyList<PlaybackVariant> PlaybackVariants)
{
    private static readonly ConditionalWeakTable<TitleFiles, TitleFilesReference> ByHandle = [];
    private static readonly TitleFilesReference None = new([], []);

    public string? LastFileId { get; init; }
    public string? LastEditionKey { get; init; }
    public string? EffectiveSubtitleLanguage { get; init; }
    public string? EffectiveSubtitleMode { get; init; }
    public bool? EffectiveShowForcedSubtitles { get; init; }
    public WatchSubtitleSignature? EffectiveSubtitleTrackSignature { get; init; }

    /// <summary>What the generated client read of this title. One that only Rust has read is a mistake of the test, not a title without files.</summary>
    public static TitleFilesReference Of(ItemDetail title) => ByHandle.TryGetValue(title.Files, out var files) ? files
        : ReferenceEquals(title.Files, TitleFiles.None) ? None : throw new InvalidOperationException("Only Rust has read this title.");

    public static TitleFilesReference Of(CatalogItemDetail item) => new(item.Versions ?? [], item.PlaybackVariants ?? [])
    {
        LastFileId = item.UserData?.LastFileId,
        LastEditionKey = item.UserData?.LastEditionKey,
        EffectiveSubtitleLanguage = item.EffectiveSubtitleLanguage,
        EffectiveSubtitleMode = item.EffectiveSubtitleMode,
        EffectiveShowForcedSubtitles = item.EffectiveShowForcedSubtitles,
        EffectiveSubtitleTrackSignature = item.EffectiveSubtitleTrackSignature,
    };

    /// <summary>The title with these, under a handle of its own.</summary>
    public ItemDetail On(ItemDetail title)
    {
        var handle = new TitleFiles(title.Files.Title);
        ByHandle.Add(handle, this);
        return title with { Files = handle };
    }

    /// <summary>A title from an answer that both have read: Rust, and the generated client for the originals.</summary>
    public static ItemDetail Read(string answer, string server)
    {
        using var document = JsonDocument.Parse(answer);
        var item = new JsonParseNode(document.RootElement).GetObjectValue(CatalogItemDetail.CreateFromDiscriminatorValue)!;
        return Of(item).On(ItemDetail.Read(Encoding.UTF8.GetBytes(answer), server));
    }
}

internal static class TitleFilesOfTheOriginals
{
    extension(ItemDetail title)
    {
        public IReadOnlyList<FileVersion> Versions => TitleFilesReference.Of(title).Versions;
        public IReadOnlyList<PlaybackVariant> PlaybackVariants => TitleFilesReference.Of(title).PlaybackVariants;
        public string? LastFileId => TitleFilesReference.Of(title).LastFileId;
        public string? LastEditionKey => TitleFilesReference.Of(title).LastEditionKey;
        public string? EffectiveSubtitleLanguage => TitleFilesReference.Of(title).EffectiveSubtitleLanguage;
        public string? EffectiveSubtitleMode => TitleFilesReference.Of(title).EffectiveSubtitleMode;
        public bool? EffectiveShowForcedSubtitles => TitleFilesReference.Of(title).EffectiveShowForcedSubtitles;
        public WatchSubtitleSignature? EffectiveSubtitleTrackSignature => TitleFilesReference.Of(title).EffectiveSubtitleTrackSignature;
    }
}
