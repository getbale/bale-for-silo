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
        InOrder(Read("RustGridPage.xaml.cs"), "case \"wait_for_writes\":", "TellWritesSettledAsync(entry, request.GetProperty(\"ticket\").GetUInt64());",
            "private static async Task TellWritesSettledAsync(", "await entry.Client.Detail.WhenWritesSettledAsync();",
            "entry.Page.Tell(\"writes_settled\", json => json.WriteNumber(\"ticket\", ticket));");

    /// <summary>bale_ui still asks and answers while the page fades out, and a title to play may only be here by then.</summary>
    [Fact]
    public void APageThatWasLeftTellsAndOpensNothing()
    {
        var page = Read("RustDetailPage.xaml.cs");
        InOrder(page, "protected override void OnNavigatedFrom(", "_wasLeft = true;", "Leave();", "private void OnLoaded(", "|| _wasLeft) return;");
        InOrder(page, "private void Leave()", "_page?.Detach();", "_page = null;", "StopDwell();", "private void Close()", "Leave();");
        InOrder(page, "private void OnDetailEvent(", "if (_page is not { } page) return;", "switch (kind)");
        var open = Read("RustDetailPage.Open.cs");
        InOrder(open, "private async Task PlayAsync(", "var launch = await page.LaunchAsync(id);",
            "if (!ReferenceEquals(page, _page) || launch is null || launch.Title.PlaysEpisodes) return;", "_entry.Starts(id);",
            "Frame.Navigate(typeof(PlayerPage), request);");
        InOrder(open, "private async Task PlayTrailerAsync(", "var playable = await client.Detail.GetAsync(extra.ContentId);",
            "if (!ReferenceEquals(page, _page)) return;", "if (playable.PlaysEpisodes) Toasts.Show(CardPlayback.LoadFailed);", "else",
            "Frame.Navigate(typeof(PlayerPage),");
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
        InOrder(Read("RustDetailPage.Open.cs"), "case { Card: { } title } when title.ContentId != page.Ids()?.Title:",
            "if (row == \"related\") DetailRoute.NavigateSimilar(Frame, _entry, title.ContentId, title.Type);",
            "else DetailRoute.Navigate(Frame, title.ContentId, title.Type);");
        InOrder(Read("Services/DetailRoute.cs"), "internal static void NavigateSimilar(",
            "from.Choose(contentId, frame.BackStack.LastOrDefault()?.Parameter as RustDetailEntry);",
            "if (way == SimilarTitle.IsBelow)", "frame.GoBack();", "new RustDetailEntry(contentId, kind) { IsSimilar = true }",
            "if (opened && way == SimilarTitle.TakesThePlace) frame.BackStack.RemoveAt(frame.BackStack.Count - 1);");
    }

    /// <summary>PM-Series-11. Select on a single one does nothing: its card has nothing in it.</summary>
    [Fact]
    public void ARunOfMissingEpisodesUnfoldsInsteadOfPlaying() => InOrder(Read("RustDetailPage.Open.cs"), "private void OpenCard(",
        "case { MissingRun: { } run }:", "page.Tell(new TitlePageEvent.Unfold(run));");

    /// <summary>A title opens, and is read ahead, in the library its list is of; so do its seasons, its series and what plays next.</summary>
    [Fact]
    public void ATitleOpensInTheLibraryOfItsList()
    {
        var landing = Read("RustLandingPage.xaml.cs");
        InOrder(landing, "EnrichAsync(rust, card, shown.TitlesAround(first, second), shown.Rows[first].OpensIn, life.Token);",
            "GridSource.Section(section.Id, section.Title, section.LibraryId, section.MediaScope, section.OpensIn);",
            "shell.OpenDetail(card.ContentId, card.Type, section.OpensIn);", "client.Detail.Preload(title, library);");
        InOrder(Read("RustLandingPage.Menu.cs"), "var library = target.Rows.Rows[target.Row].OpensIn;", "await ReadDetailsAsync(client, card, library, reader);",
            "await PlayAsync(client, card, library);");
        InOrder(Read("RustGridPage.xaml.cs"), "DetailRoute.Navigate(OuterFrame, Text(request, \"content_id\")!, Text(request, \"kind\"), Text(request, \"library\"));",
            "entry.Client.Detail.PreloadPage(Text(request, \"content_id\")!, Text(request, \"library\"));");
        InOrder(Read("RustDetailPage.More.cs"), "DetailRoute.Target(new SeriesDetailEntry(series, season, null), _entry.LibraryId);",
            "DetailRoute.Navigate(Frame, series, \"series\", _entry.LibraryId);");
        Assert.Contains("Detail.GetAsync(next.ContentId, attempt.Request.Detail.LibraryId);", Read("PlayerPage.UpNext.cs"));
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

    /// <summary>What a pick does is tested in <see cref="TitlePageTests"/>.</summary>
    [Fact]
    public void ARowOfASelectorIsPickedOnThePageThatOpenedIt()
    {
        var more = Read("RustDetailPage.More.cs");
        InOrder(more, "private void OpenSelector(", "if (page.Menu(kind) is not { } options)", "ShowMoreMenu(kind);",
            "() => OnOptionChosen(page, kind, option), option.Detail,", "Selected: option.IsSelected, Enabled: option.IsEnabled",
            "PlaybackSelectorNavigation.InitialIndex(options)");
        InOrder(more, "private void OnOptionChosen(", "CloseSelector();", "GiveFocusBack();", "page.Pick(kind, option);");
    }

    /// <summary>What Auto goes by is read on each visit, and the player gets what the page shows by it.</summary>
    [Fact]
    public void APageGoesByTheViewersSettingsAndPassesTheStartOn()
    {
        InOrder(Read("RustDetailPage.xaml.cs"), "private void OnLoaded(", "_page = _entry.Show(client, this);",
            "_ = LoadAudioPolicyAsync(_page, client, _life.Token);");
        InOrder(Read("RustDetailPage.View.cs"), "private static async Task LoadAudioPolicyAsync(", "auto = await AutoTrackPolicy.ReadAsync(client, Failed, token);",
            "auto = (page.Auto ?? AutoTrackPolicy.Unread) with { Audio = XboxAudioCapabilities.Current };",
            "if (!token.IsCancellationRequested) page.GoBy(auto);");
        var open = Read("RustDetailPage.Open.cs");
        InOrder(open, "private async Task PlayAsync(", "new PlayerRequest(playable, launch.Selection, start ?? (launch.StartsOver ? 0.0 : null),");
        InOrder(open, "private async Task PlayTrailerAsync(", "new PlayerRequest(playable, playable.Files.Launch(page.Auto, extra.FileId),", "TrailerLaunch.StartPosition)");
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
