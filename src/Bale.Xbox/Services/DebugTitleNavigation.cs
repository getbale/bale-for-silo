#if DEBUG_SERVER
using System.Globalization;
using System.Text.Json;
using Bale.Core;
using Bale.Core.Detail;

namespace Bale.Xbox.Services;

/// <summary>What a title's page says of itself (native/bale-app/src/title_page/show.rs's <c>describe</c>).</summary>
/// <param name="State">
/// loading, loaded, not-found or failed; "loaded" once the title, a series' seasons and Play's own title are in and it is known
/// what Auto goes by.
/// </param>
/// <param name="Content">The title that the page is about; null while nothing is known of the page.</param>
/// <param name="Episode">The one Play plays, or the one the page was opened with.</param>
/// <param name="Play">What Play plays; null without a Play.</param>
/// <param name="File">Null: Auto.</param>
/// <param name="Picks">How often the viewer picked tracks.</param>
internal sealed record DebugTitleState(string State, string? Content = null, string? Episode = null, string? Library = null,
    string? Play = null, string? File = null, bool HasCast = false, int Picks = 0, bool IsOpening = false)
{
    internal static DebugTitleState Read(string description)
    {
        var values = description.Split(' ').Select(part => part.Split('=', 2)).Where(part => part.Length == 2)
            .ToDictionary(part => part[0], part => part[1]);
        if (!values.TryGetValue("state", out var state)) return new("loading");
        string? Known(string name) => values.GetValueOrDefault(name) is { } value and not ("none" or "auto") ? value : null;
        return new(state, Known("content"), Known("episode"), Known("library"), Known("play"), Known("file"),
            values.GetValueOrDefault("cast") == "true",
            int.TryParse(values.GetValueOrDefault("picks"), NumberStyles.None, CultureInfo.InvariantCulture, out var picks) ? picks : 0,
            values.GetValueOrDefault("opening") == "true");
    }
}

/// <summary>
/// The debug server's `open` and `play` on a title's page (DebugServer.Navigation.cs): pick an exact file when asked, focus Play,
/// and start the player on Play's target.
/// </summary>
/// <param name="library">The library the page was opened from.</param>
/// <param name="describe">The page's description; empty once it was left, or its viewer has gone.</param>
/// <param name="tell">Tells the page an event.</param>
/// <param name="focusPlay">Puts focus on the page's first button, which is Play where there is one.</param>
internal sealed class DebugTitleNavigation(SiloClient client, string? library, Func<string> describe,
    Action<string, Action<Utf8JsonWriter>> tell, Action focusPlay)
{
    private const string Ok = "200 OK";
    private const string Conflict = "409 Conflict";
    private const string Changed = "Detail target, playback choices or profile changed during file refresh\n";
    private static readonly TimeSpan Poll = TimeSpan.FromMilliseconds(50);

    internal DebugTitleState State => DebugTitleState.Read(describe());

    internal string Selection
    {
        get
        {
            var state = State;
            return $"Selection: content={state.Play ?? "none"} file={state.File ?? "auto"}\n";
        }
    }

    internal async Task<(string Status, string Body)> SelectPlaybackAsync(DebugNavigationRequest request, CancellationToken cancellation)
    {
        var before = State;
        if (before.State != "loaded") return (Conflict, "Detail is not ready\n");
        if (!request.MatchesTarget(before.Content, before.Play)) return (Conflict, "requested content is not the Detail Play target\n");
        if (request.FileId is { } file)
        {
            if (before.Play is not { } target) return (Conflict, "Detail Play target is not ready\n");
            if (await PickFileAsync(target, file, before.Picks, cancellation) is { } refusal) return refusal;
        }
        if (State.Play is null) return (Conflict, "Detail has no Play\n");
        focusPlay();
        return (Ok, "");
    }

    /// <summary>Null once the page has the file.</summary>
    private async Task<(string Status, string Body)?> PickFileAsync(string target, string file, int picks, CancellationToken cancellation)
    {
        bool Current() => State is { State: "loaded" } now && now.Play == target && now.Picks == picks;

        ItemDetail refreshed;
        try
        {
            // The kept title may be five minutes old: an exact pick must see the server's files of now, as the CLI's detail does,
            // before it declares one unknown. The page then finds this answer in the memory.
            client.Detail.Forget(target);
            refreshed = await client.Detail.GetAsync(target, library).WaitAsync(cancellation);
        }
        catch (ApiException ex) when (ex.ResponseStatusCode == 404)
        {
            cancellation.ThrowIfCancellationRequested();
            return Current() ? ("404 Not Found", "Detail Play target no longer exists on the server\n") : (Conflict, Changed);
        }
        cancellation.ThrowIfCancellationRequested();
        if (!Current()) return (Conflict, Changed);
        if (refreshed.ContentId != target || refreshed.PlaysEpisodes)
            return (Conflict, "server detail does not describe the Detail Play target\n");
        if (refreshed.Files.Played(file) is null)
            return ("404 Not Found", "unknown file id for the Detail Play target (checked fresh server detail)\n");
        tell("pick_file", json => json.WriteString("file", file));
        while (State.File != file)
        {
            if (!Current()) return (Conflict, Changed);
            await Task.Delay(Poll, cancellation);
        }
        return null;
    }

    /// <summary>Presses Play, and waits until the page has opened the player or given up.</summary>
    internal async Task OpenPlayerAsync(DebugNavigationRequest request, CancellationToken cancellation)
    {
        tell("play", json =>
        {
            if (request.StartSeconds is { } start) json.WriteNumber("start", start);
            else json.WriteNull("start");
        });
        while (State.IsOpening) await Task.Delay(Poll, cancellation);
    }
}
#endif
