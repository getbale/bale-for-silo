using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.Json.Serialization.Metadata;
using Bale.Core.Detail;
using Microsoft.Win32.SafeHandles;

namespace Bale.Core.Native;

/// <summary>
/// A title's page as Rust holds it (native/bale-core/src/title_page.rs, abi_title_page.rs): it takes one event at a time and
/// answers with the steps that follow, which <see cref="TitlePage"/> carries out.
/// </summary>
internal sealed unsafe class BaleCoreTitlePage : SafeHandleZeroOrMinusOneIsInvalid
{
    private const string Library = "bale_core";
    private const int CallOk = 0;
    private const int CallFailed = 1;

    private BaleCoreTitlePage(nint page) : base(true) => SetHandle(page);

    public static BaleCoreTitlePage Open()
    {
        BaleCoreNative.EnsureLoaded();
        return new BaleCoreTitlePage(bale_core_title_page_open());
    }

    /// <param name="answer">The page a read brought; the title's page takes what it needs of it.</param>
    public TitlePageStep[] Step(TitlePageEvent happened, BaleCorePage? answer = null)
    {
        var input = JsonSerializer.SerializeToUtf8Bytes(happened, TitlePageJson.Default.TitlePageEvent);
        byte* output = null;
        nuint outputLength = 0;
        int status;
        // The marshaller takes no null SafeHandle.
        var answerHeld = false;
        try
        {
            answer?.DangerousAddRef(ref answerHeld);
            fixed (byte* inputPointer = input)
            {
                status = bale_core_title_page_step(this, answer?.DangerousGetHandle() ?? 0, inputPointer, (nuint)input.Length,
                    &output, &outputLength);
            }
        }
        finally
        {
            if (answerHeld) answer!.DangerousRelease();
        }
        using var steps = Answer($"event {happened.GetType().Name}", status, output, outputLength);
        return JsonSerializer.Deserialize(steps.Span, TitlePageJson.Default.TitlePageStepArray)!;
    }

    /// <summary>What bale_ui_detail_set reads, in Rust's own buffer: dispose it after handing it on.</summary>
    public BaleCoreBuffer Draw(TitlePageDrawOptions options) =>
        Ask("draw", JsonSerializer.SerializeToUtf8Bytes(options, TitlePageJson.Default.TitlePageDrawOptions));

    /// <summary>What bale_ui_detail_set_top reads, likewise.</summary>
    public BaleCoreBuffer DrawTop(TitlePageDrawOptions options) =>
        Ask("top", JsonSerializer.SerializeToUtf8Bytes(options, TitlePageJson.Default.TitlePageDrawOptions));

    /// <summary>Whose tracks the details line names; null before the page has its title.</summary>
    public TitlePageLineIds? Line() => Ask("line", "{}"u8, TitlePageJson.Default.TitlePageLineIds);

    public TitlePagePlay? Play() => Ask("play", "{}"u8, TitlePageJson.Default.TitlePagePlay);

    public TitlePageCard? Card(string row, string item) => Ask("card",
        JsonSerializer.SerializeToUtf8Bytes(new TitlePageCardName(row, item), TitlePageJson.Default.TitlePageCardName),
        TitlePageJson.Default.TitlePageCard);

    /// <summary>The address behind each picture key of a drawing, null for a key the page no longer has.</summary>
    public Uri?[] Pictures(string[] keys) => Ask("pictures",
        JsonSerializer.SerializeToUtf8Bytes(new PagePictureKeys(keys), TitlePageJson.Default.PagePictureKeys), TitlePageJson.Default.UriArray)!;

    /// <summary>The cards' original languages, whose names <see cref="TitlePageDrawOptions.LanguageNames"/> takes.</summary>
    public string[] Languages() => Ask("languages", "{}"u8, TitlePageJson.Default.StringArray)!;

    public TitlePageMoreRow[] More() => Ask("more", "{}"u8, TitlePageJson.Default.TitlePageMoreRowArray)!;

    /// <summary>The whole text behind the synopsis the hero shows; null without one.</summary>
    public SynopsisReaderContent? Reader() => Ask("reader", "{}"u8, TitlePageJson.Default.SynopsisReaderContent);

    /// <summary>What the Trailer button plays; null without that button.</summary>
    public TrailerCard? Trailer() => Ask("trailer", "{}"u8, TitlePageJson.Default.TrailerCard);

    public TitlePageProgress Progress() => Ask("debug", "{}"u8, TitlePageJson.Default.TitlePageProgress)!;

    protected override bool ReleaseHandle()
    {
        bale_core_title_page_free(handle);
        return true;
    }

    private T? Ask<T>(string question, ReadOnlySpan<byte> input, JsonTypeInfo<T> resultType)
    {
        using var answer = Ask(question, input);
        return JsonSerializer.Deserialize(answer.Span, resultType);
    }

    /// <summary>The answer in Rust's own buffer, which the caller disposes.</summary>
    private BaleCoreBuffer Ask(string question, ReadOnlySpan<byte> input)
    {
        var name = Encoding.UTF8.GetBytes(question);
        byte* output = null;
        nuint outputLength = 0;
        int status;
        fixed (byte* namePointer = name, inputPointer = input)
        {
            status = bale_core_title_page_call(this, namePointer, (nuint)name.Length, inputPointer, (nuint)input.Length,
                &output, &outputLength);
        }
        return Answer($"question {question}", status, output, outputLength);
    }

    private static BaleCoreBuffer Answer(string asked, int status, byte* output, nuint outputLength)
    {
        if (status is not (CallOk or CallFailed)) throw new InvalidOperationException($"bale_core rejected the title page's {asked} ({status}).");
        var answer = new BaleCoreBuffer(output, outputLength);
        if (status == CallOk) return answer;
        using (answer) throw new BaleCoreException(JsonSerializer.Deserialize(answer.Span, TitlePageJson.Default.String) ?? asked);
    }

    [DllImport(Library, ExactSpelling = true)]
    private static extern nint bale_core_title_page_open();

    [DllImport(Library, ExactSpelling = true)]
    private static extern int bale_core_title_page_step(BaleCoreTitlePage page, nint answer, byte* happened, nuint happenedLength,
        byte** output, nuint* outputLength);

    [DllImport(Library, ExactSpelling = true)]
    private static extern int bale_core_title_page_call(BaleCoreTitlePage page, byte* name, nuint nameLength, byte* input, nuint inputLength,
        byte** output, nuint* outputLength);

    [DllImport(Library, ExactSpelling = true)]
    private static extern void bale_core_title_page_free(nint page);
}

/// <summary>
/// What happened on a title's page (title_page/events.rs). Cards, buttons and seasons go by what they are, never by a place:
/// a place would be one in the drawing on screen, which may be older than the page.
/// </summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "event")]
[JsonDerivedType(typeof(Open), "open")]
[JsonDerivedType(typeof(Answer), "answer")]
[JsonDerivedType(typeof(Failed), "failed")]
[JsonDerivedType(typeof(Focus), "focus")]
[JsonDerivedType(typeof(Key), "key")]
[JsonDerivedType(typeof(Rested), "rested")]
[JsonDerivedType(typeof(Chosen), "chosen")]
[JsonDerivedType(typeof(Edge), "edge")]
[JsonDerivedType(typeof(Info), "info")]
[JsonDerivedType(typeof(Toggle), "toggle")]
[JsonDerivedType(typeof(ToggleSeason), "toggle_season")]
[JsonDerivedType(typeof(CardFlags), "card_flags")]
[JsonDerivedType(typeof(CardRestore), "card_restore")]
[JsonDerivedType(typeof(CardWatched), "card_watched")]
[JsonDerivedType(typeof(Alert), "alert")]
[JsonDerivedType(typeof(Left), "left")]
[JsonDerivedType(typeof(Back), "back")]
public abstract record TitlePageEvent
{
    private TitlePageEvent() { }

    /// <param name="Kind">The type of the card that opens the page.</param>
    /// <param name="Season">The season a series opens on, whichever its play target is in.</param>
    /// <param name="Episode">The episode of that season.</param>
    internal sealed record Open(string Id, string? Kind, long? Season, string? Episode) : TitlePageEvent;

    /// <param name="Facts">What a read brings besides its page.</param>
    internal sealed record Answer(uint Ask, JsonElement? Facts = null) : TitlePageEvent;

    /// <param name="Message">What the page can say about it.</param>
    internal sealed record Failed(uint Ask, bool NotFound, string Message) : TitlePageEvent;

    /// <summary>
    /// Focus is now on a card (<paramref name="Row"/> to <paramref name="Slot"/>), a button, a season's tab or the synopsis; on
    /// none of them while the page shows its error.
    /// </summary>
    /// <param name="Row">The <c>kind</c> of the card's section in the drawing.</param>
    /// <param name="Item">The card's id there.</param>
    /// <param name="Column">Its place in the row, for when the card is gone, like <paramref name="Slot"/>, the visible slot it is in.</param>
    /// <param name="Action">The button's kind.</param>
    /// <param name="Tab">The number of the tab's season.</param>
    public sealed record Focus(string? Row = null, string? Item = null, int Column = 0, int Slot = 0, string? Action = null,
        long? Tab = null, bool Synopsis = false) : TitlePageEvent;

    /// <summary>The viewer pressed a direction.</summary>
    public sealed record Key : TitlePageEvent;

    /// <summary>Focus has rested on a season's tab for as long as <see cref="SeasonTabDwell"/> says.</summary>
    /// <param name="Tab">The season's number.</param>
    public sealed record Rested(long Tab) : TitlePageEvent;

    /// <summary>Select on a season's tab.</summary>
    public sealed record Chosen(long Tab) : TitlePageEvent;

    /// <summary>A press at an end of the loaded episodes.</summary>
    /// <param name="Side">"left" or "right".</param>
    public sealed record Edge(string Side) : TitlePageEvent;

    /// <summary>"Show Series Info".</summary>
    public sealed record Info : TitlePageEvent;

    /// <summary>A button or a "…" row of the title's.</summary>
    /// <param name="Flag">"watchlist", "favorite" or "watched".</param>
    public sealed record Toggle(string Flag) : TitlePageEvent;

    /// <summary>"Mark Season 2 Watched", for the shown season.</summary>
    public sealed record ToggleSeason : TitlePageEvent;

    /// <summary>The card menu on an episode or another title: these are its flags now, before the server has answered.</summary>
    /// <param name="ClearProgress">It was marked watched or unwatched: either clears where it would resume.</param>
    public sealed record CardFlags(string Id, bool Watchlist, bool Favorite, bool Played, bool ClearProgress) : TitlePageEvent;

    /// <summary>The server refused the last change of this card.</summary>
    public sealed record CardRestore(string Id) : TitlePageEvent;

    /// <summary>This card was marked watched or unwatched, and the server took it.</summary>
    public sealed record CardWatched(string Id) : TitlePageEvent;

    /// <summary>What an action of the app's own says about its failure; empty: the next one has started.</summary>
    public sealed record Alert(string Text) : TitlePageEvent;

    internal sealed record Left : TitlePageEvent;

    internal sealed record Back(bool Changed, PlayerReturn? Played) : TitlePageEvent;

    /// <summary>What the player left when it closed (<see cref="Playback.SeriesPlaybackReturn"/>).</summary>
    /// <param name="Finished">The finished episode's number, when the player didn't know yet which one is next.</param>
    /// <param name="Started">The episode the page started the player with.</param>
    internal sealed record PlayerReturn(string EpisodeId, long? Season, long? Finished, string? Started);
}

/// <summary>What <see cref="TitlePage"/> does after an event.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "step")]
[JsonDerivedType(typeof(Read), "read")]
[JsonDerivedType(typeof(Write), "write")]
[JsonDerivedType(typeof(Keep), "keep")]
[JsonDerivedType(typeof(State), "state")]
[JsonDerivedType(typeof(Draw), "draw")]
internal abstract record TitlePageStep
{
    private TitlePageStep() { }

    /// <summary>A part of the page to read. Its answer goes back with <paramref name="Ask"/>.</summary>
    /// <param name="What">Which one; the members it has none of are null.</param>
    internal sealed record Read(uint Ask, string What, string? Id = null, long? Season = null, string? Type = null,
        string? Series = null, string? Playing = null, long[]? Seasons = null) : TitlePageStep;

    internal sealed record Write(uint Ask, string Id, string Flag, bool On) : TitlePageStep;

    /// <summary>The answer is in use, and the page's titles are these now.</summary>
    internal sealed record Keep(string[] Titles) : TitlePageStep;

    /// <summary>The page's shape while it loads, or why it can't be shown.</summary>
    internal sealed record State(string? Loading = null, string? Error = null) : TitlePageStep;

    /// <param name="What">"all", or "top" for the hero and the buttons.</param>
    internal sealed record Draw(string What) : TitlePageStep;
}

/// <param name="Preferences">Null: no badges.</param>
/// <param name="LanguageNames">As in <see cref="PageLandingOptions"/>.</param>
/// <param name="Playback">See <see cref="TitlePageLook"/>, like <paramref name="SameClock"/>.</param>
internal sealed record TitlePageDrawOptions(CardOverlayPreferencesDto? Preferences, double PosterWidth, double RasterScale,
    IReadOnlyDictionary<string, string> LanguageNames, string Playback, bool SameClock);

/// <summary><see cref="TitlePageLine"/> with the ids of its titles.</summary>
internal sealed record TitlePageLineIds(string Title, string? Play, bool Transitioning);

internal sealed record TitlePageCardName(string Row, string Item);

/// <summary>The facts of the read <c>art</c>.</summary>
internal sealed record TitlePageArt(bool TitleArt, string EpisodeImages);

/// <summary>What Play plays.</summary>
/// <param name="EpisodeNumberEnd">The last episode of its file, which its own title doesn't say.</param>
public sealed record TitlePagePlay(string Id, long? EpisodeNumberEnd);

/// <summary>What opening a card and its menu need: by its row an episode, a person, a trailer or another title.</summary>
/// <param name="Card">In the collections row it may be a collection.</param>
/// <param name="LibraryType">The type of the library that collection opens in, when the server says it.</param>
public sealed record TitlePageCard(EpisodeCard? Episode = null, CastMember? Person = null, TrailerCard? Trailer = null,
    PageCard? Card = null, string? LibraryType = null);

/// <summary>A row the page adds to "…".</summary>
/// <param name="Action">
/// "show_series_info", "toggle_favorite", "toggle_watched", "toggle_season_watched", "go_to_season" or "go_to_series".
/// </param>
/// <param name="SeriesId">What the last two open, "go_to_season" with <paramref name="Season"/>.</param>
public sealed record TitlePageMoreRow(string Action, string Label, string? SeriesId = null, long? Season = null);

/// <summary>How far the page is, for the debug server.</summary>
/// <param name="State">"loading", "loaded", "not-found" or "failed".</param>
/// <param name="PlayLoading">The own title of the episode Play plays is still to come.</param>
public sealed record TitlePageProgress(string State, bool SeasonsRead, bool PlayLoading);

// As BaleCoreJson, but what an event doesn't have is left out.
[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower,
    UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow, RespectRequiredConstructorParameters = true,
    DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull)]
[JsonSerializable(typeof(TitlePageEvent))]
[JsonSerializable(typeof(TitlePageStep[]))]
[JsonSerializable(typeof(TitlePageDrawOptions))]
[JsonSerializable(typeof(TitlePageLineIds))]
[JsonSerializable(typeof(TitlePageCardName))]
[JsonSerializable(typeof(TitlePageArt))]
[JsonSerializable(typeof(TitlePagePlay))]
[JsonSerializable(typeof(TitlePageCard))]
[JsonSerializable(typeof(TitlePageMoreRow[]))]
[JsonSerializable(typeof(TitlePageProgress))]
[JsonSerializable(typeof(SynopsisReaderContent))]
[JsonSerializable(typeof(PagePictureKeys))]
[JsonSerializable(typeof(Uri[]))]
[JsonSerializable(typeof(string[]))]
internal sealed partial class TitlePageJson : JsonSerializerContext;
