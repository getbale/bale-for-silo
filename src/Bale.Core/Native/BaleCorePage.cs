using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization.Metadata;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Settings;
using Microsoft.Win32.SafeHandles;

namespace Bale.Core.Native;

/// <summary>
/// The data of a page of cards, of a title or of a Calendar month (BaleCorePage.Calendar.cs), held by Rust
/// (native/bale-core/src/catalog.rs, abi_page.rs): opened from the server's answer and asked for what a press needs. It
/// never changes, so any thread may use it.
/// </summary>
internal sealed unsafe partial class BaleCorePage : SafeHandleZeroOrMinusOneIsInvalid
{
    private const string Library = "bale_core";
    private const int CallOk = 0;
    private const int CallFailed = 1;

    private BaleCorePage(nint page) : base(true) => SetHandle(page);

    /// <summary>The page a call of <see cref="BaleCoreApi"/> handed out; null for none.</summary>
    internal static BaleCorePage? Own(nint page) => page == 0 ? null : new BaleCorePage(page);

    /// <summary>The rows of Home or of a library's landing (GET /home/sections, /library/{id}/sections).</summary>
    public static BaleCorePage OpenSections(ReadOnlySpan<byte> answer, PageSectionsOptions options) =>
        Open("landing.sections", JsonSerializer.SerializeToUtf8Bytes(options, BaleCoreJson.Default.PageSectionsOptions), answer);

    /// <summary>For You's rows (GET /recommendations/discover).</summary>
    public static BaleCorePage OpenDiscover(ReadOnlySpan<byte> answer, PageDiscoverOptions options) =>
        Open("landing.discover", JsonSerializer.SerializeToUtf8Bytes(options, BaleCoreJson.Default.PageDiscoverOptions), answer);

    public PageRow[] Rows() => Ask("rows", "null"u8, BaleCoreJson.Default.PageRowArray)!;

    /// <summary>The facts of one card, or null where there is none.</summary>
    public PageCard? Card(int row, int column) => Ask("card",
        JsonSerializer.SerializeToUtf8Bytes(new PagePosition(row, column), BaleCoreJson.Default.PagePosition), BaleCoreJson.Default.PageCard);

    /// <summary>What bale_ui_landing_set_rows reads, in Rust's own buffer: dispose it after handing it on.</summary>
    public BaleCoreBuffer Landing(PageLandingOptions options) =>
        Ask("landing", JsonSerializer.SerializeToUtf8Bytes(options, BaleCoreJson.Default.PageLandingOptions));

    /// <summary>What bale_ui_grid_set_items reads, in Rust's own buffer: dispose it after handing it on.</summary>
    public BaleCoreBuffer Grid(PageGridOptions options) =>
        Ask("grid", JsonSerializer.SerializeToUtf8Bytes(options, BaleCoreJson.Default.PageGridOptions));

    /// <summary>A title's place among all cards, counted through the rows; null when it isn't there.</summary>
    public int? Index(string contentId) =>
        Ask("index", JsonSerializer.SerializeToUtf8Bytes(contentId, BaleCoreJson.Default.String), BaleCoreJson.Default.NullableInt32);

    /// <summary>What Narrator calls the cards from this place on.</summary>
    public string[] Names(int from) =>
        Ask("names", JsonSerializer.SerializeToUtf8Bytes(from, BaleCoreJson.Default.Int32), BaleCoreJson.Default.StringArray)!;

    /// <summary>The cards' original languages, whose names <see cref="PageLandingOptions.LanguageNames"/> takes.</summary>
    public string[] Languages() => Ask("languages", "null"u8, BaleCoreJson.Default.StringArray)!;

    /// <summary>The names of <see cref="Languages"/> on screen.</summary>
    public IReadOnlyDictionary<string, string> LanguageNames() =>
        Languages().ToDictionary(code => code, code => CardOverlayValues.LanguageName(code) ?? code);

    /// <summary>The first AV1 title, from the top row on; null when there is none.</summary>
    public Av1Title? Av1Title() => Ask("av1_title", "null"u8, BaleCoreJson.Default.Av1Title);

    /// <summary>The titles whose details the hero may need around this place: the card's and its neighbours', with an episode's series.</summary>
    public string[] Around(int row, int column) => Ask("around",
        JsonSerializer.SerializeToUtf8Bytes(new PagePosition(row, column), BaleCoreJson.Default.PagePosition), BaleCoreJson.Default.StringArray)!;

    /// <summary>What the Home rows editor shows of each row.</summary>
    public LandingRowPreview[] Previews() => Ask("previews", "null"u8, BaleCoreJson.Default.LandingRowPreviewArray)!;

    /// <summary>The address behind each of the landing's picture keys, null for a key it doesn't have.</summary>
    public Uri?[] Pictures(string[] keys) => Ask("pictures",
        JsonSerializer.SerializeToUtf8Bytes(new PagePictureKeys(keys), BaleCoreJson.Default.PagePictureKeys), BaleCoreJson.Default.UriArray)!;

    /// <summary>Where focus goes for a remembered card: the card itself, else the nearest; null for the first one.</summary>
    public PagePosition? Focus(BrowseReturnTarget? remembered) => Ask("focus",
        JsonSerializer.SerializeToUtf8Bytes(remembered, BaleCoreJson.Default.BrowseReturnTarget), BaleCoreJson.Default.NullablePagePosition);

    /// <summary>What to remember about the card at this place, or null where there is none.</summary>
    public BrowseReturnTarget? Target(int row, int column) => Ask("target",
        JsonSerializer.SerializeToUtf8Bytes(new PagePosition(row, column), BaleCoreJson.Default.PagePosition), BaleCoreJson.Default.BrowseReturnTarget);

    /// <summary>A title's versions and playback variants, and nothing else of it; null when the server's lists can't be read.</summary>
    public CatalogItemDetail? Playback()
    {
        using var lists = Ask("playback", "null"u8);
        return BaleCoreArgs.Read(lists.Span, CatalogItemDetail.CreateFromDiscriminatorValue);
    }

    /// <summary>A new page with a title's flags set on every card it has.</summary>
    public BaleCorePage WithFlags(PageFlags flags) =>
        Edit("flags", null, JsonSerializer.SerializeToUtf8Bytes(flags, BaleCoreJson.Default.PageFlags));

    /// <summary>A new page with a title's cards as <paramref name="other"/> has them: the rollback of a failed edit.</summary>
    public BaleCorePage WithCardsFrom(BaleCorePage other, string contentId) =>
        Edit("restore", other, JsonSerializer.SerializeToUtf8Bytes(new PageRestore(contentId), BaleCoreJson.Default.PageRestore));

    /// <summary>
    /// A new page without a dismissed card in its progress rows (<see cref="HomeCardDismissal"/>): the one at this place
    /// in <paramref name="pressed"/>.
    /// </summary>
    public BaleCorePage WithoutDismissed(BaleCorePage pressed, int row, int column) =>
        Edit("dismiss", pressed, JsonSerializer.SerializeToUtf8Bytes(new PagePosition(row, column), BaleCoreJson.Default.PagePosition));

    /// <summary>The title in what the call title.state read, as a page of its own.</summary>
    public BaleCorePage StateTitle() => Edit("title", null, "null"u8);

    /// <summary>Likewise the episode it was asked to read with it.</summary>
    public BaleCorePage StatePlaying() => Edit("playing", null, "null"u8);

    protected override bool ReleaseHandle()
    {
        bale_core_page_free(handle);
        return true;
    }

    private static BaleCorePage Open(string name, ReadOnlySpan<byte> options, ReadOnlySpan<byte> answer)
    {
        BaleCoreNative.EnsureLoaded();
        var nameBytes = Encoding.UTF8.GetBytes(name);
        nint page = 0;
        byte* error = null;
        nuint errorLength = 0;
        int status;
        fixed (byte* namePointer = nameBytes, optionsPointer = options, answerPointer = answer)
        {
            status = bale_core_page_open(namePointer, (nuint)nameBytes.Length, optionsPointer, (nuint)options.Length,
                answerPointer, (nuint)answer.Length, &page, &error, &errorLength);
        }
        return Opened(name, status, page, error, errorLength);
    }

    private BaleCorePage Edit(string name, BaleCorePage? other, ReadOnlySpan<byte> input)
    {
        var nameBytes = Encoding.UTF8.GetBytes(name);
        nint page = 0;
        byte* error = null;
        nuint errorLength = 0;
        // The marshaller takes no null SafeHandle.
        var otherHeld = false;
        try
        {
            other?.DangerousAddRef(ref otherHeld);
            int status;
            fixed (byte* namePointer = nameBytes, inputPointer = input)
            {
                status = bale_core_page_edit(this, other?.handle ?? 0, namePointer, (nuint)nameBytes.Length, inputPointer, (nuint)input.Length,
                    &page, &error, &errorLength);
            }
            return Opened(name, status, page, error, errorLength);
        }
        finally
        {
            if (otherHeld) other!.DangerousRelease();
        }
    }

    private static BaleCorePage Opened(string name, int status, nint page, byte* error, nuint errorLength)
    {
        if (status == CallOk) return new BaleCorePage(page);
        ThrowUnlessFailed(name, status);
        using var message = new BaleCoreBuffer(error, errorLength);
        throw Failure(name, message);
    }

    private TResult? Ask<TResult>(string name, ReadOnlySpan<byte> input, JsonTypeInfo<TResult> resultType)
    {
        using var answer = Ask(name, input);
        return JsonSerializer.Deserialize(answer.Span, resultType);
    }

    /// <summary>The answer in Rust's own buffer, which the caller disposes.</summary>
    private BaleCoreBuffer Ask(string name, ReadOnlySpan<byte> input)
    {
        var nameBytes = Encoding.UTF8.GetBytes(name);
        byte* output = null;
        nuint outputLength = 0;
        int status;
        fixed (byte* namePointer = nameBytes, inputPointer = input)
        {
            status = bale_core_page_call(this, namePointer, (nuint)nameBytes.Length, inputPointer, (nuint)input.Length,
                &output, &outputLength);
        }
        if (status == CallOk) return new BaleCoreBuffer(output, outputLength);
        ThrowUnlessFailed(name, status);
        using var message = new BaleCoreBuffer(output, outputLength);
        throw Failure(name, message);
    }

    private static void ThrowUnlessFailed(string name, int status)
    {
        if (status != CallFailed) throw new InvalidOperationException($"bale_core rejected the page call {name} ({status}).");
    }

    private static BaleCoreException Failure(string name, BaleCoreBuffer message) =>
        new(JsonSerializer.Deserialize(message.Span, BaleCoreJson.Default.String) ?? name);

    [DllImport(Library, ExactSpelling = true)]
    private static extern int bale_core_page_open(byte* name, nuint nameLength, byte* options, nuint optionsLength,
        byte* answer, nuint answerLength, nint* page, byte** error, nuint* errorLength);

    [DllImport(Library, ExactSpelling = true)]
    private static extern int bale_core_page_call(BaleCorePage page, byte* name, nuint nameLength, byte* input,
        nuint inputLength, byte** output, nuint* outputLength);

    [DllImport(Library, ExactSpelling = true)]
    private static extern int bale_core_page_edit(BaleCorePage page, nint other, byte* name, nuint nameLength, byte* input,
        nuint inputLength, nint* edited, byte** error, nuint* errorLength);

    [DllImport(Library, ExactSpelling = true)]
    private static extern void bale_core_page_free(nint page);
}

/// <summary>A buffer Rust handed out, released on dispose. Its bytes are never copied into managed memory.</summary>
public sealed unsafe class BaleCoreBuffer : SafeHandleZeroOrMinusOneIsInvalid
{
    internal BaleCoreBuffer(byte* pointer, nuint length) : base(true)
    {
        SetHandle((nint)pointer);
        Length = checked((int)length);
    }

    internal byte* Pointer => (byte*)handle;
    public int Length { get; }

    /// <summary>Valid until dispose.</summary>
    public ReadOnlySpan<byte> Span => new(Pointer, Length);

    protected override bool ReleaseHandle()
    {
        BaleCoreNative.Free((byte*)handle, (nuint)Length);
        return true;
    }
}

/// <param name="LibraryId">Null on Home.</param>
/// <param name="EpisodeImages">See <see cref="EpisodeImagesName"/>.</param>
/// <param name="ShownLibraryIds">The libraries TV shows the profile; null while unknown, which holds server collections back on Home.</param>
internal sealed record PageSectionsOptions(string Server, string? LibraryId, bool ShowTitleArt, string EpisodeImages,
    IReadOnlyCollection<string>? ShownLibraryIds)
{
    public static string EpisodeImagesName(EpisodeImagePreference preference) => preference switch
    {
        EpisodeImagePreference.Unsupported => "unsupported",
        EpisodeImagePreference.Show => "show",
        EpisodeImagePreference.HideUnwatched => "hide_unwatched",
        _ => "unknown",
    };
}

internal sealed record PageDiscoverOptions(string Server);

/// <param name="Preferences">Null: no badges.</param>
/// <param name="Remembered">Row id to the card focus was last on.</param>
/// <param name="LanguageNames">Language code to its name on screen, for the original-language badge; a code that isn't here shows itself.</param>
internal sealed record PageLandingOptions(CardOverlayPreferencesDto? Preferences, double PosterWidth, double WideWidth, double RasterScale,
    IReadOnlyDictionary<string, PageRowFocus> Remembered, IReadOnlyDictionary<string, string> LanguageNames);

/// <param name="From">The cards before this one are on screen already.</param>
/// <param name="Preferences">Null: no badges.</param>
/// <param name="LanguageNames">As in <see cref="PageLandingOptions"/>.</param>
internal sealed record PageGridOptions(int From, int? Count, CardOverlayPreferencesDto? Preferences, double PosterWidth, double RasterScale,
    IReadOnlyDictionary<string, string> LanguageNames);

/// <param name="Key">The card's identity (<see cref="BrowseReturnTarget.ItemId"/>); null for the first card.</param>
public sealed record PageRowFocus(string? Key, int Slot);

internal sealed record PagePictureKeys(string[] Keys);

/// <param name="ClearProgress">The title was marked watched or unwatched: either clears its resume progress.</param>
public sealed record PageFlags(string ContentId, bool InWatchlist, bool Favorite, bool Played, bool ClearProgress);

internal sealed record PageRestore(string ContentId);

/// <summary>A card's place; Explore all is the column after the last card.</summary>
public readonly record struct PagePosition(int Row, int Column);

/// <summary>What C# needs to know about one row.</summary>
/// <param name="Wide">16:9 cards: Continue Watching and Next Up.</param>
/// <param name="Cards">How many cards it has.</param>
/// <param name="ExploreAll">It ends in Explore all.</param>
/// <param name="Collections">Its cards are collections.</param>
public sealed record PageRow(string Id, string Title, string SectionType, bool Featured, bool Wide, int Cards,
    bool ExploreAll, bool Collections)
{
    /// <summary>The library whose section Explore all opens; null for Home's.</summary>
    public string? LibraryId { get; init; }

    /// <summary>"movie" or "series" when Explore all shows only those of its section.</summary>
    public string? MediaScope { get; init; }
}

/// <summary>What C# needs to know about one card (<see cref="MediaCard"/>'s fields that are still read).</summary>
/// <param name="ProgressUpdatedAt">The server's own text, to send back unchanged.</param>
/// <param name="Metadata">Null on a collection's card.</param>
/// <param name="Collection">What a collection's card opens; its content id names no title.</param>
public sealed record PageCard(string ContentId, string Type, string Title, string? EpisodeTitle, string? Overview,
    Uri? ImageUrl, Uri? BackdropUrl, Uri? LogoUrl, PageArt? Art, double? Progress, double? PositionSeconds, int? EpisodesLeft,
    string? ProgressUpdatedAt, string? PlayContentId, string? SeriesId, bool InWatchlist, bool Favorite, bool Played,
    string? Resolution, string? AudioChannels, string? VideoCodec, PageMetadata? Metadata, CollectionTarget? Collection);

/// <summary>What the Home rows editor shows of a row.</summary>
/// <param name="Count">The section's own count, else that of its cards.</param>
/// <param name="Pictures">Of its first cards, up to three.</param>
public sealed record LandingRowPreview(string Id, string Title, long Count, Uri[] Pictures);

/// <summary>An AV1 title as the badges of its best file name it ("4K", "HDR10"; <paramref name="Hdr"/> null for SDR).</summary>
public sealed record Av1Title(string? Resolution, string? Hdr);

/// <param name="Kind">"still", "wide", "logo" or "poster".</param>
/// <param name="PosterUrl">The poster behind a logo.</param>
public sealed record PageArt(string Kind, Uri Url, Uri? PosterUrl);

/// <param name="Trailing">The type, then up to two genres.</param>
public sealed record PageMetadata(string? ContentRating, string[] Leading, Detail.DisplayRating[] Ratings, string[] Trailing);
