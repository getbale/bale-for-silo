namespace Bale.Core.Tests;

/// <summary>
/// The app's side of a title's page, which only the console can run: these read its source. The rules are tested in
/// native/bale-core/src/title_page/tests, their runner in <see cref="TitlePageTests"/>.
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

    [Fact]
    public void AListReadAgainOnAReturnHasTheFlagsWrittenMeanwhile() =>
        InOrder(Read("RustGridPage.xaml.cs"), "private async Task RefreshReturnAsync(", "await entry.Client.Detail.WhenWritesSettledAsync();",
            "fresh.ReadOn(entry.ReturnItemId)");

    /// <summary>bale_ui still asks and answers while the page fades out, and a title to play may only be here by then.</summary>
    [Fact]
    public void APageThatWasLeftTellsAndOpensNothing()
    {
        var page = Read("RustDetailPage.xaml.cs");
        InOrder(page, "protected override void OnNavigatedFrom(", "_wasLeft = true;", "Leave();", "private void OnLoaded(", "|| _wasLeft) return;");
        InOrder(page, "private void Leave()", "_page?.Detach();", "_page = null;", "StopDwell();", "private void Close()", "Leave();");
        InOrder(page, "private void OnDetailEvent(", "if (_page is not { } page) return;", "switch (kind)");
        var open = Read("RustDetailPage.Open.cs");
        InOrder(open, "private async Task PlayAsync(", "var playable = await page.ReadToPlayAsync(id);",
            "if (!ReferenceEquals(page, _page) || playable.PlaysEpisodes) return;", "_entry.Starts(id);", "Frame.Navigate(typeof(PlayerPage), request);");
        InOrder(open, "private async Task PlayTrailerAsync(", "var playable = await client.Detail.GetAsync(extra.ContentId);",
            "if (!ReferenceEquals(page, _page)) return;", "Frame.Navigate(typeof(PlayerPage),");
        InOrder(open, "private async Task OpenPersonAsync(", "await client.Grids.ResolvePersonAsync(member);",
            "if (!ReferenceEquals(page, _page) ", "Frame.Navigate(typeof(RustPersonPage),");
    }

    [Fact]
    public void TheTitlesPageHearsOfDirectionsTabsAndEnds()
    {
        var page = Read("RustDetailPage.xaml.cs");
        InOrder(page, "private void OnHostKey(", "if (XamlFocusRouter.Direction(e.OriginalKey) is not null) _page?.Tell(new TitlePageEvent.Key());",
            "switch (_rust?.Key(e.OriginalKey,");
        InOrder(page, "case RustUi.DetailEventKind.Tab:", "StopDwell();", "page.Tell(new TitlePageEvent.Chosen(season));",
            "case RustUi.DetailEventKind.Edge:", "page.Tell(new TitlePageEvent.Edge(first < 0 ? \"left\" : \"right\"));");
        // PM-Series-2, TM-10: a tab counts once focus has rested on it (SeasonTabDwellTests).
        InOrder(page, "private void OnFocusMoved(", "StopDwell();", "_dwell.Begin(season, Environment.TickCount64);", "_dwellTimer.Start();",
            "private void OnSeasonDwell(", "if (_dwell.Take(season, now) is not null)", "page.Tell(new TitlePageEvent.Rested(season));");
    }

    /// <summary>PM-Movie-4: RustDetailEntryTests has the rule for the similar ones.</summary>
    [Fact]
    public void AnotherTitleOpensOnTopUnlessItBelongsToAChainOfSimilarOnes()
    {
        InOrder(Read("RustDetailPage.Open.cs"), "case { Card: { } title } when title.ContentId != page.Line()?.Title.ContentId:",
            "if (row == \"related\") DetailRoute.NavigateSimilar(Frame, _entry, title.ContentId, title.Type);",
            "else DetailRoute.Navigate(Frame, title.ContentId, title.Type);");
        InOrder(Read("Services/DetailRoute.cs"), "internal static void NavigateSimilar(",
            "from.Choose(contentId, frame.BackStack.LastOrDefault()?.Parameter as RustDetailEntry);",
            "if (way == SimilarTitle.IsBelow)", "frame.GoBack();", "new RustDetailEntry(contentId, kind) { IsSimilar = true }",
            "if (opened && way == SimilarTitle.TakesThePlace) frame.BackStack.RemoveAt(frame.BackStack.Count - 1);");
    }

    /// <summary>PM-Grid-4, for the rows of other titles.</summary>
    [Fact]
    public void TheTitleOfACardThatFocusRestsOnIsReadAhead()
    {
        var page = Read("RustDetailPage.xaml.cs");
        InOrder(page, "private void Leave()", "_ahead.Focus(-1);", "private void Close()");
        InOrder(page, "private void OnFocusMoved(", "_ahead.Focus(subject.Item is null ? -1 : subject.Column ?? 0);", "private void OnSeasonDwell(");
        InOrder(Read("RustDetailPage.Open.cs"), "private void ReadAhead()", "is { Card: { Collection: null } title }", "client.Detail.PreloadPage(title.ContentId);");
    }

    /// <summary>ST-5: a page that Back returns to fades in with the pictures it has on the disk.</summary>
    [Fact]
    public void BackWaitsForThePicturesOnTheDisk() =>
        InOrder(Read("Services/PageFrame.xaml.cs"), "private async Task PrepareFadeAsync(", "await FocusRetry.WhenSettledAsync(page, cancellation);",
            "var drawn = page is ShellPage { ContentPage: var content } ? content : page;",
            "if (restoreFocus && drawn is IRustSurface && RustUi.Current is { } returning)", "pending = returning.ArtworkPending;", "StartFade();");

    /// <summary>What a pick of a track changes at the server is read after its write, and only for the newest pick.</summary>
    [Fact]
    public void ASavedTrackIsReadBackForItsOwnPickOnly() =>
        InOrder(Read("RustDetailPage.More.cs"), "private async void OnOptionChosen(", "var pick = ++entry.TrackPicks;",
            "await client.Detail.SaveTrackChoiceAsync(playable, version, kind, option.TrackIndex);", "if (pick != entry.TrackPicks) return;",
            "var read = await client.Detail.ReadAgainAsync(playable.ContentId);", "if (pick == entry.TrackPicks) page.TakeTracks(read);");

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
