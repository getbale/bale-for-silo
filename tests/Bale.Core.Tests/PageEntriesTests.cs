using Bale.Core.Browse;

namespace Bale.Core.Tests;

/// <summary>Which of a frame's entries end after a navigation. PageFrame.EndEntries asks as <see cref="Journal"/> does.</summary>
public sealed class PageEntriesTests
{
    [Fact]
    public void BackEndsThePageItLeaves()
    {
        var journal = new Journal();
        var (film, related) = (new Entry("film"), new Entry("related"));
        journal.Open("home");
        journal.Open(film);
        journal.Open(related);
        Assert.Equal((0, 0), (film.Ends, related.Ends));
        journal.Back();
        Assert.Equal((0, 1), (film.Ends, related.Ends));
        journal.Back();
        Assert.Equal((1, 1), (film.Ends, related.Ends));
    }

    /// <summary>The pages that clear the journal do it right after they navigate.</summary>
    [Fact]
    public void AClearedJournalEndsItsPagesWithTheNextNavigation()
    {
        var journal = new Journal();
        var film = new Entry("film");
        journal.Open(film);
        journal.Open("player");
        journal.Open("home");
        journal.BackStack.Clear();
        Assert.Equal(0, film.Ends);
        journal.Open("search");
        Assert.Equal(1, film.Ends);
    }

    [Fact]
    public void ACancelledProfileSwitchBringsItsPagesBack()
    {
        var journal = new Journal();
        var film = new Entry("film");
        journal.Open(film);
        journal.Open("settings");
        journal.SwitchProfile();
        // From Who's watching to Change Account and back.
        journal.Open("accounts");
        journal.Back();
        Assert.Equal(0, film.Ends);

        journal.CancelSwitch();
        journal.Back();
        Assert.Equal(0, film.Ends);
        journal.Back();
        Assert.Equal(0, film.Ends);
        journal.Back();
        Assert.Equal(1, film.Ends);
    }

    [Fact]
    public void AFinishedProfileSwitchEndsThePagesOfTheOldProfile()
    {
        var journal = new Journal();
        var film = new Entry("film");
        journal.Open(film);
        journal.Open("settings");
        journal.SwitchProfile();
        journal.Kept = [];
        journal.Open("home");
        Assert.Equal(1, film.Ends);
    }

    /// <summary>A title can be opened from a page that was opened from it.</summary>
    [Fact]
    public void TwoPagesOfOneTitleEndOnTheirOwn()
    {
        var journal = new Journal();
        var (first, second) = (new Entry("film"), new Entry("film"));
        Assert.Equal(first, second);
        journal.Open("home");
        journal.Open(first);
        journal.Open("person");
        journal.Open(second);
        journal.Back();
        Assert.Equal((0, 1), (first.Ends, second.Ends));
        journal.Back();
        journal.Back();
        Assert.Equal((1, 1), (first.Ends, second.Ends));
    }

    /// <summary>Entries of one title are equal, and still two pages.</summary>
    private sealed class Entry(string title) : IDisposable
    {
        private readonly string _title = title;

        public int Ends { get; private set; }

        public void Dispose() => Ends++;

        public override bool Equals(object? other) => other is Entry entry && entry._title == _title;

        public override int GetHashCode() => _title.GetHashCode(StringComparison.Ordinal);
    }

    /// <summary>A frame, whose pages are named by what they were opened with.</summary>
    private sealed class Journal
    {
        private readonly List<IDisposable> _held = [];
        private object? _shown;

        public List<object?> BackStack { get; } = [];

        /// <summary>What a cancelled profile switch puts back.</summary>
        public object?[] Kept { get; set; } = [];

        public void Open(object entry)
        {
            BackStack.Add(_shown);
            Show(entry);
        }

        public void Back()
        {
            var entry = BackStack[^1];
            BackStack.RemoveAt(BackStack.Count - 1);
            Show(entry);
        }

        /// <summary>Session.ShowProfilePicker.</summary>
        public void SwitchProfile()
        {
            Open("who's watching");
            Kept = [.. BackStack];
            BackStack.Clear();
        }

        /// <summary>Session.ReopenProfileAsync, before its Back.</summary>
        public void CancelSwitch()
        {
            BackStack.AddRange(Kept);
            Kept = [];
        }

        private void Show(object? entry)
        {
            _shown = entry;
            if (entry is IDisposable shown && !_held.Exists(held => ReferenceEquals(held, shown))) _held.Add(shown);
            foreach (var ended in PageEntries.Ended(_held, _shown, BackStack, Kept))
            {
                _held.RemoveAll(held => ReferenceEquals(held, ended));
                ended.Dispose();
            }
        }
    }
}
