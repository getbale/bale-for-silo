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
