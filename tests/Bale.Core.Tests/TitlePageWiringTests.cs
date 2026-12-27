namespace Bale.Core.Tests;

/// <summary>
/// The app's side of a title's page, which only the console can run: these read its source. The rules are tested in
/// native/bale-core/src/title_page/tests, the page in native/bale-app/src/title_page/tests.
/// </summary>
public sealed class TitlePageWiringTests
{
    [Fact]
    public void TheFrameEndsTheEntriesNothingBringsBack()
    {
        var frame = Read("Services/PageFrame.xaml.cs");
        InOrder(frame, "Navigated += OnNavigated;", "Navigated += EndEntries;");
        Assert.Contains("PageEntries.Ended(_entries, e.Parameter, backStack, Session.ProfileSwitchEntries)", frame);
        // PageEntriesTests plays through what happens to the journal a profile switch keeps.
        var session = Read("Services/Session.cs");
        Assert.Contains("_profileSwitchReturn is { } saved ? Array.ConvertAll(saved.Journal, page => page.Parameter) : [];", session);
        InOrder(session, "if (!frame.Navigate(typeof(ProfilesPage),", "_profileSwitchReturn = new(closed, frame.BackStack.ToArray(), name, avatar);",
            "frame.BackStack.Clear();");
        InOrder(session, "|| frame.Content is not ProfilesPage", "foreach (var entry in saved.Journal) frame.BackStack.Add(entry);", "frame.GoBack();");
    }

    [Fact]
    public void ThePlayersEndCountsAfterItsLastReport() =>
        InOrder(Read("PlayerPage.xaml.cs"), "private async Task StopAttemptAsync()", "await StopSessionAsync(attempt, position);", "finally",
            "attempt.Client.Detail.NoteChange();", "public bool OnBack()");

    /// <summary>bale_ui still asks and answers while the page fades out, and a title to play may only be here by then.</summary>
    [Fact]
    public void APageThatWasLeftOpensNothing()
    {
        var page = Read("RustAppPage.xaml.cs");
        InOrder(page, "protected override void OnNavigatedFrom(", "_wasLeft = true;", "private void OnLoaded(", "if (_entry.Title is not null && (_wasLeft ||");
        Assert.Contains("private bool CanOpen(RustAppEntry entry) => !_wasLeft && entry.IsCurrent(Session.Client);", page);
        foreach (var opens in new[] { "title", "person", "episode", "grid", "request_title", "prepare_player", "open_player", "link" })
            Assert.Contains($"case \"{opens}\" when CanOpen(entry):", page);
        Assert.Contains("case \"similar_title\" when CanOpen(entry) && entry.Title is { } title:", page);
    }

    /// <summary>PM-Movie-4: RustTitleEntryTests has the rule; which cards are similar ones is native/bale-app/src/title_page/opens.rs's.</summary>
    [Fact]
    public void ASimilarTitleOpensAsItsChainWants()
    {
        InOrder(Read("RustAppPage.xaml.cs"), "case \"title\" when CanOpen(entry):", "DetailRoute.Navigate(OuterFrame, entry.Client,",
            "case \"similar_title\" when", "DetailRoute.NavigateSimilar(OuterFrame, entry.Client, title,");
        InOrder(Read("Services/DetailRoute.cs"), "internal static void NavigateSimilar(",
            "from.Choose(contentId, (frame.BackStack.LastOrDefault()?.Parameter as RustAppEntry)?.Title);",
            "if (way == SimilarTitle.IsBelow)", "frame.GoBack();", "RustAppEntry.OfTitle(contentId, client, kind, isSimilar: true)",
            "if (opened && way == SimilarTitle.TakesThePlace) frame.BackStack.RemoveAt(frame.BackStack.Count - 1);");
    }

    /// <summary>A title opens, and is read ahead, in the library its list is of; so do its seasons, its series and what plays next.</summary>
    [Fact]
    public void ATitleOpensInTheLibraryOfItsList()
    {
        var landing = Read("RustLandingPage.xaml.cs");
        InOrder(landing, "EnrichAsync(rust, card, shown.TitlesAround(first, second), shown.Rows[first].OpensIn, life.Token);",
            "GridSource.Section(section.Id, section.Title, section.LibraryId, section.MediaScope, section.OpensIn);",
            "shell.OpenDetail(card.ContentId, card.Type, section.OpensIn);", "client.Detail.PreloadPage(title, library);");
        InOrder(Read("RustLandingPage.Menu.cs"), "var library = target.Rows.Rows[target.Row].OpensIn;", "await ReadDetailsAsync(client, card, library, reader);",
            "await PlayAsync(client, card, library);");
        InOrder(Read("RustAppPage.xaml.cs"),
            "DetailRoute.Navigate(OuterFrame, entry.Client, Text(request, \"content_id\")!, Text(request, \"kind\"), Text(request, \"library\"));",
            "request.GetProperty(\"season\").GetInt64(), Text(request, \"episode_id\")), Text(request, \"library\"));");
        Assert.Contains("Detail.GetAsync(next.ContentId, attempt.Request.Detail.LibraryId);", Read("PlayerPage.UpNext.cs"));
    }

    /// <summary>ST-5: a page that Back returns to fades in with the pictures it has on the disk.</summary>
    [Fact]
    public void BackWaitsForThePicturesOnTheDisk() =>
        InOrder(Read("Services/PageFrame.xaml.cs"), "private async Task PrepareFadeAsync(", "await FocusRetry.WhenSettledAsync(page, cancellation);",
            "var drawn = page is ShellPage { ContentPage: var content } ? content : page;",
            "if (restoreFocus && drawn is IRustSurface && RustUi.Current is { } returning)", "pending = returning.ArtworkPending;", "StartFade();");

    /// <summary>What the player left and what the console can do come with each visit; the page reads the viewer's settings itself.</summary>
    [Fact]
    public void AVisitBringsWhatThePlayerLeftAndTheConsolesFacts()
    {
        InOrder(Read("RustAppPage.Titles.cs"), "private static AppPlayback Playback(", "XboxAudioCapabilities.Current", "DisplayVersionMatch.Current,",
            "title.Played, title.SavedTracks);");
        Assert.Contains("entry.Title is { } title ? Playback(entry.Client, title) : null,", Read("RustAppPage.xaml.cs"));
    }

    private static string Read(string file) =>
        File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", file)).ReplaceLineEndings("\n");

    private static void InOrder(string text, params string[] parts)
    {
        var at = 0;
        foreach (var part in parts)
        {
            var next = text.IndexOf(part, at, StringComparison.Ordinal);
            Assert.True(next >= 0, $"missing, or too early: {part}");
            at = next + part.Length;
        }
    }
}
