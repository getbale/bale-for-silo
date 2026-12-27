using System.Text.Json;
using Bale.Core.Native;
using Bale.Core.Requests;
using Bale.Core.Tests.Reference;
using Bale.Xbox.Services;
using static Bale.Core.Tests.GridFeedTests;
using Original = Bale.Core.Tests.Reference.Requests;

namespace Bale.Core.Tests;

/// <param name="Kind">"create", "cancel" or "follow", which also ends one.</param>
/// <param name="Request">The id of the request it is about.</param>
internal sealed record RequestsButton(string Kind, string Type, long TmdbId, string? Request = null);

/// <summary>
/// Today's Requests (Reference/Request*.cs) and Rust's, side by side: the feed and a title's page, each signed in to the same
/// server. Every step is taken by both, and what they ask, show, say and offer must be the same.
/// </summary>
internal sealed class RequestsTwin : IDisposable
{
    private readonly LoopbackApiServer _server;
    private readonly SiloClient _old, _new;
    private readonly Original.RequestsFeedReference _today;

    /// <summary>The addresses behind each picture key of today's last drawing.</summary>
    private readonly Dictionary<string, HashSet<string>> _pictures = [];

    private Original.RequestDetailState? _state;
    private RequestDetail? _title;
    private readonly Dictionary<string, int> _presses;

    /// <param name="presses">Counts what became of each kind of press, such as "create: done".</param>
    public RequestsTwin(RequestsAnswers answers, Dictionary<string, int>? presses = null)
    {
        _presses = presses ?? [];
        _server = answers.Serve();
        _old = SignedIn(_server);
        _new = SignedIn(_server);
        _today = new(GeneratedClient.Of(_old));
    }

    public RequestsFeed Now => _new.Requests;

    public LoopbackApiRequest[] Requests => _server.Requests;

    /// <summary>What can be pressed now.</summary>
    public RequestsButton[] Buttons
    {
        get
        {
            var buttons = new List<RequestsButton>();
            if (_title is { } title)
            {
                var drawn = title.Draw()!;
                if (title.NewRequest() is not null) buttons.Add(new("create", title.MediaType, title.TmdbId));
                if (drawn.Cancel is { } request && Now.Capability.Enabled) buttons.Add(new("cancel", title.MediaType, title.TmdbId, request));
                if (drawn.Actions.Any(action => action.Kind == "follow")) buttons.Add(new("follow", title.MediaType, title.TmdbId));
            }
            return [.. buttons];
        }
    }

    public Task<RequestMutationResult?> PressAsync(RequestsButton button) => button switch
    {
        { Kind: "create" } => CreateAsync(),
        { Kind: "cancel" } => CancelAsync(),
        _ => FollowAsync(),
    };

    /// <summary>The title's page as today's feed has it now; null before a title was opened.</summary>
    public Original.RequestDetailState? Title => _state = _state is { } state ? _today.StateFor(state.Detail) : null;

    public async Task<RequestsCapability> StatusAsync()
    {
        var (today, now, _) = await BothAsync(() => _today.RefreshCapabilityAsync(), () => Now.RefreshCapabilityAsync());
        Assert.Equal(today, now);
        Assert.Equal((_today.Capability, _today.LastProbeSummary), (Now.Capability, Now.LastProbeSummary));
        AssertSameError(_today.LastProbeError, Now.LastProbeError);
        return now!;
    }

    /// <summary>Reads a title's page.</summary>
    public async Task<Exception?> OpenAsync(string type, long id, bool force = true)
    {
        var (today, now, error) = await BothAsync(() => _today.LoadDetailAsync(type, id, force), () => Now.LoadDetailAsync(type, id, force));
        if (today is null || now is null) return error;
        _state = today;
        _title?.Dispose();
        _title = now;
        AssertSameTitle();
        return null;
    }

    /// <summary>The button Request; null while it isn't there.</summary>
    public async Task<RequestMutationResult?> CreateAsync()
    {
        var title = _title!.NewRequest();
        Assert.Equal(_today.Capability.Enabled && Title!.PrimaryAction == Original.RequestPrimaryAction.Request, title is not null);
        return title is null ? null : await ChangeAsync("create", () => _today.CreateAsync(_state!.Detail), () => Now.CreateAsync(title));
    }

    /// <summary>The button Cancel request; null while it isn't there, or may not be used.</summary>
    public async Task<RequestMutationResult?> CancelAsync()
    {
        if (_title!.Draw()!.Cancel is not { } request) return null;
        return await ChangeAsync("cancel", () => _today.CancelAsync(Title!.Record!), () => Now.CancelAsync(request));
    }

    /// <summary>The button Notify me, or Stop notifying me; null while neither is there.</summary>
    public async Task<RequestMutationResult?> FollowAsync()
    {
        if (_title!.Draw()!.Actions.FirstOrDefault(action => action.Kind == "follow") is not { } follow) return null;
        return await ChangeAsync(follow.On ? "unfollow" : "follow", () => _today.ToggleFollowAsync(Title!), () => Now.FollowAsync(_title, !follow.On));
    }

    /// <summary>Another profile: its pages are read anew.</summary>
    public void Reset()
    {
        _today.Reset();
        Now.Reset();
        _title?.Dispose();
        (_title, _state) = (null, null);
    }

    public void Dispose()
    {
        _title?.Dispose();
        _old.Dispose();
        _new.Dispose();
        _server.Dispose();
    }

    /// <summary>The title's page, also while an action is on its way and after one failed.</summary>
    public void AssertSameTitle()
    {
        if (_title is not { } title || Title is not { } state) return;
        AssertSameTitle(title, state, null);
        AssertSameTitle(title, state with { IsSubmitting = true }, null);
        AssertSameTitle(title, state with { IsCancelling = true }, "Couldn't \"cancel\"");
        Assert.Equal(Original.RequestDrawingReference.Reader(state.Detail), title.Reader());
    }

    private void AssertSameTitle(RequestDetail title, Original.RequestDetailState shown, string? alert)
    {
        _pictures.Clear();
        var expected = Original.RequestDrawingReference.Detail(shown, alert, PictureKey);
        var drawn = title.Draw(shown.IsSubmitting, shown.IsCancelling, alert)!;
        AssertSameDrawing(expected, drawn.Drawing, "title");
        AssertSamePictures(title.Pictures);
        Assert.Equal((shown.LibraryItemToOpen, shown.CanCancel ? shown.Record!.Id : null), (drawn.Library, drawn.Cancel));
        Assert.Equal(shown.Actions.Select(action => new RequestDetailAction(Original.RequestDrawingReference.Kind(action.Kind), action.Label,
            action.Icon, action.On, action.Focusable)), drawn.Actions);
        Assert.Equal(shown.Recommendations.Select(item => new RequestDetailCard(item.Key, item.LibraryItemToOpen, item.MediaType, item.TmdbId)),
            drawn.Cards);
    }

    private async Task<RequestMutationResult> ChangeAsync(string press, Func<Task<RequestMutationResult>> today, Func<Task<RequestMutationResult>> now)
    {
        var (expected, actual, error) = await BothAsync(today, now);
        Assert.Null(error);
        Assert.Equal(expected, actual);
        var became = $"{press}: {(actual!.Succeeded ? "done" : actual.Unconfirmed ? "unconfirmed" : "refused")}";
        _presses[became] = _presses.GetValueOrDefault(became) + 1;
        AssertSameTitle();
        return actual!;
    }

    private async Task<(TToday? Today, TNow? Now, Exception? Error)> BothAsync<TToday, TNow>(Func<Task<TToday>> today, Func<Task<TNow>> now)
    {
        TToday? expected = default;
        TNow? actual = default;
        var start = _server.Requests.Length;
        var expectedError = await Record.ExceptionAsync(async () => expected = await today());
        var middle = _server.Requests.Length;
        var error = await Record.ExceptionAsync(async () => actual = await now());
        var asked = _server.Requests;
        Assert.Equal(Asked(asked[start..middle]).Order(StringComparer.Ordinal), Asked(asked[middle..]).Order(StringComparer.Ordinal));
        AssertSameError(expectedError, error);
        return (expected, actual, error);
    }

    private string PictureKey(string address)
    {
        var uri = new Uri(address);
        var key = ArtworkIdentity.Of(uri);
        if (!_pictures.TryGetValue(key, out var addresses)) _pictures[key] = addresses = [];
        addresses.Add(uri.AbsoluteUri);
        return key;
    }

    private void AssertSamePictures(Func<string[], Uri?[]> pictures)
    {
        var keys = _pictures.Keys.ToArray();
        var addresses = pictures([.. keys, "nowhere/x.png"]);
        Assert.Null(addresses[^1]);
        Assert.All(keys.Zip(addresses), pair => Assert.Contains(pair.Second!.AbsoluteUri, _pictures[pair.First]));
    }

    private static JsonElement Parse(BaleCoreBuffer json)
    {
        var reader = new Utf8JsonReader(json.Span);
        return JsonElement.ParseValue(ref reader);
    }

    private static void AssertSameDrawing(string expected, JsonElement actual, string path)
    {
        using var today = JsonDocument.Parse(expected);
        // Only to say where they differ: it takes ten times as long.
        if (!JsonElement.DeepEquals(today.RootElement, actual)) RustPortCatalogDifferentialTests.AssertSameJson(today.RootElement, actual, path);
    }
}
