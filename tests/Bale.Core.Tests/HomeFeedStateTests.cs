using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Native;

namespace Bale.Core.Tests;

public class HomeFeedStateTests
{
    /// <summary>Home's rows with these ids, each with one title.</summary>
    private static LandingRows Rows(params string[] ids) => LandingRowsOf(ids.Select(id => (id, 1)).ToArray());

    internal static LandingRows LandingRowsOf(params (string Id, int Cards)[] rows) => new(BaleCorePage.OpenSections(
        JsonSerializer.SerializeToUtf8Bytes(new
        {
            sections = rows.Select(row => new { id = row.Id, items = Enumerable.Range(0, row.Cards).Select(card => new { content_id = $"{row.Id}-{card}" }) }),
        }), new("https://silo.example", null, true, "show", new Dictionary<string, string>(), null)), incomplete: false, digest: "read");

    private static HomeFeedState Loaded(params string[] rows)
    {
        var state = new HomeFeedState();
        Assert.Null(state.OnShown());
        Assert.True(state.Apply(state.BeginLoad()!, Rows(rows)));
        return state;
    }

    private static bool IsDisposed(LandingRows rows) => rows.Page.IsClosed;

    [Fact]
    public void FirstShownDoesNotDuplicateAnInitialRead()
    {
        var state = new HomeFeedState();
        var initial = state.BeginLoad()!;
        Assert.Equal(HomeFeedStatus.Loading, state.Status);
        Assert.Null(state.OnShown());
        Assert.Null(state.BeginLoad());
        Assert.True(state.Apply(initial, Rows("recent")));
        Assert.Null(state.OnShown());
        Assert.Null(state.TakePendingRefresh());
        Assert.False(state.IsBusy);
        Assert.Equal(HomeFeedStatus.Content, state.Status);
    }

    [Fact]
    public void InitialResultBeforeLoadedDoesNotCauseASecondRead()
    {
        var state = new HomeFeedState();
        Assert.True(state.Apply(state.BeginLoad()!, Rows("recent")));
        Assert.Null(state.OnShown());
        Assert.Null(state.TakePendingRefresh());
    }

    [Fact]
    public void DetailReturnWaitsForFocusBeforeStartingItsQuietRead()
    {
        var state = Loaded("recent");
        var rows = state.Rows;
        state.OnHidden();
        Assert.Null(state.OnShown(deferUntilFocusRestored: true));
        Assert.Null(state.OnShown());
        Assert.Null(state.RequestRefresh());
        Assert.False(state.IsBusy);
        var refresh = Assert.IsType<HomeLoadRequest>(state.OnFocusRestored());
        Assert.True(refresh.Quiet);
        Assert.Same(rows, state.Rows);
        Assert.Equal(HomeFeedStatus.Content, state.Status);
        Assert.Null(state.OnFocusRestored());
    }

    [Fact]
    public void ReturningFromBackgroundRefreshesOnlyOnceWithoutAContentFocusMove()
    {
        var state = Loaded("recent");
        state.OnHidden();
        var refresh = Assert.IsType<HomeLoadRequest>(state.OnShown());
        Assert.True(refresh.Quiet);
        Assert.Null(state.OnShown());
        Assert.False(state.IsLoading);
        Assert.Equal(HomeFeedStatus.Content, state.Status);
    }

    [Fact]
    public void AResumeDuringTheFirstLoadDoesNotRefetchIt()
    {
        var state = new HomeFeedState();
        var initial = state.BeginLoad()!;
        state.OnShown();
        state.OnHidden();
        Assert.Null(state.OnShown());
        Assert.True(state.Apply(initial, Rows("recent")));
        Assert.Null(state.TakePendingRefresh());
    }

    [Fact]
    public void FreshnessSignalsCoalesceIntoOneFollowupRead()
    {
        var state = Loaded("recent");
        var refresh = state.RequestRefresh()!;
        Assert.Null(state.RequestRefresh());
        Assert.Null(state.RequestRefresh());
        Assert.Null(state.BeginLoad());
        Assert.True(state.Apply(refresh, Rows("new")));
        var followup = Assert.IsType<HomeLoadRequest>(state.TakePendingRefresh());
        Assert.True(followup.Quiet);
        Assert.True(followup.Generation > refresh.Generation);
        Assert.True(state.Apply(followup, Rows("latest")));
        Assert.Null(state.TakePendingRefresh());
    }

    [Fact]
    public void HiddenRefreshCannotPublishOverItsSuccessor()
    {
        var state = Loaded("recent");
        var old = state.RequestRefresh()!;
        state.OnHidden();
        Assert.False(state.IsCurrent(old));
        Assert.False(state.IsBusy);
        var current = state.OnShown()!;
        Assert.True(state.IsCurrent(current));
        using var late = Rows();
        Assert.False(state.Apply(old, late));
        Assert.False(state.Fail(old, new HttpRequestException()));
        Assert.True(state.Apply(current, Rows("new")));
        Assert.Equal("new", Assert.Single(state.Rows!.Rows).Id);
        Assert.Null(state.Error);
    }

    [Fact]
    public void HiddenSignalsWaitUntilHomeIsShown()
    {
        var state = Loaded("recent");
        state.OnHidden();
        Assert.Null(state.RequestRefresh());
        Assert.Null(state.OnFocusRestored());
        Assert.Null(state.TakePendingRefresh());
        Assert.False(state.IsBusy);
        Assert.True(state.OnShown()!.Quiet);
    }

    [Fact]
    public void QuietFailureKeepsRowsAndDoesNotBecomeABlockingError()
    {
        var state = Loaded("recent");
        var rows = state.Rows;
        Assert.True(state.Fail(state.RequestRefresh()!, new HttpRequestException()));
        Assert.Same(rows, state.Rows);
        Assert.Equal(HomeFeedStatus.Content, state.Status);
        Assert.Null(state.Error);
        Assert.False(state.IsLoading);
    }

    [Fact]
    public void EmptyRefreshStaysEmptyWithoutASpinnerAndCanThenShowAnError()
    {
        var state = Loaded();
        Assert.Equal(HomeFeedStatus.Empty, state.Status);
        var refresh = state.RequestRefresh()!;
        Assert.False(state.IsLoading);
        Assert.Equal(HomeFeedStatus.Empty, state.Status);
        Assert.True(state.Fail(refresh, new HttpRequestException()));
        Assert.Equal(HomeFeedStatus.Error, state.Status);
        Assert.Equal("Network error. Check your connection.", state.Error);
        var retry = state.BeginLoad()!;
        Assert.False(retry.Quiet);
        Assert.Equal(HomeFeedStatus.Loading, state.Status);
        Assert.Null(state.Error);
        Assert.True(state.Apply(retry, Rows("recent")));
        Assert.Equal(HomeFeedStatus.Content, state.Status);
    }

    [Fact]
    public void EmptyRowsAreRemovedAndOptimisticDismissalUpdatesTheEmptyState()
    {
        var state = new HomeFeedState();
        Assert.Equal(0, state.RowCount);
        Assert.True(state.Apply(state.BeginLoad()!, LandingRowsOf(("recent", 1), ("empty", 0))));
        Assert.Equal(1, state.RowCount);
        state.SetRows(LandingRows.Empty());
        Assert.Equal(HomeFeedStatus.Empty, state.Status);
    }

    [Fact]
    public void ReplacedRowsAreDisposedAndAnUnchangedAnswerKeepsThem()
    {
        var state = Loaded("recent");
        var shown = state.Rows!;
        // The feed's answer when nothing changed: the same rows, held once more.
        Assert.True(state.Apply(state.RequestRefresh()!, shown.Hold()));
        Assert.Same(shown, state.Rows);
        Assert.Equal("recent", shown.Rows[0].Id);
        Assert.False(IsDisposed(shown));

        // An edit while a read runs: the read's answer still wins, and it may be the rows from before the edit.
        var read = state.RequestRefresh()!;
        using (var held = shown.Hold())
        {
            var edited = shown.WithFlags(new("recent-0", InWatchlist: true, Favorite: false, Played: false, ClearProgress: false));
            state.SetRows(edited);
            Assert.False(IsDisposed(shown));
            Assert.True(state.Apply(read, held.Hold()));
            Assert.True(IsDisposed(edited));
        }
        Assert.False(state.Rows!.Card(0, 0)!.InWatchlist);

        state.SetRows(Rows("new"));
        Assert.True(IsDisposed(shown));
        Assert.Throws<ObjectDisposedException>(() => shown.Hold());
    }

    [Fact]
    public void AQuietReadThatFailsTransientlyIsReadAgainAfterOneTwoAndFourSeconds()
    {
        var state = Loaded("recent");
        var rows = state.Rows;
        var read = state.RequestRefresh()!;
        var delays = new List<TimeSpan>();
        for (var retry = 0; retry < HomeFeedState.MaxRetries; retry++)
        {
            Assert.Equal(retry, read.Retry);
            Assert.True(state.Fail(read, new HttpRequestException()));
            var waiting = Assert.IsType<HomeRetry>(state.PendingRetry);
            delays.Add(waiting.Delay);
            // HomeViewModel.kt: "The retry will cover any events that arrived while it waited."
            Assert.Null(state.RequestRefresh());
            Assert.Null(state.TakePendingRefresh());
            Assert.False(state.IsBusy);
            read = Assert.IsType<HomeLoadRequest>(state.StartRetry(waiting));
            Assert.True(read.Quiet);
            Assert.Null(state.PendingRetry);
            Assert.Null(state.StartRetry(waiting));
        }
        Assert.Equal([TimeSpan.FromSeconds(1), TimeSpan.FromSeconds(2), TimeSpan.FromSeconds(4)], delays);
        Assert.Equal(3, read.Retry);
        Assert.True(state.Fail(read, new Microsoft.Kiota.Abstractions.ApiException { ResponseStatusCode = 503 }));
        Assert.Null(state.PendingRetry);
        Assert.Null(state.TakePendingRefresh());
        // The rows stayed throughout, with no blocking error.
        Assert.Same(rows, state.Rows);
        Assert.Equal(HomeFeedStatus.Content, state.Status);
    }

    [Fact]
    public void ASuccessfulRetryEndsTheChainAndALaterFailureStartsANewOne()
    {
        var state = Loaded("recent");
        var read = state.RequestRefresh()!;
        Assert.True(state.Fail(read, new TimeoutException()));
        var retry = state.StartRetry(state.PendingRetry!)!;
        Assert.True(state.Apply(retry, Rows("new")));
        Assert.Null(state.PendingRetry);
        var next = state.RequestRefresh()!;
        Assert.Equal(0, next.Retry);
        Assert.True(state.Fail(next, new HttpRequestException()));
        Assert.Equal(TimeSpan.FromSeconds(1), state.PendingRetry!.Delay);
    }

    public static TheoryData<Exception> LastingFailures => new()
    {
        new Microsoft.Kiota.Abstractions.ApiException { ResponseStatusCode = 401 },
        new Microsoft.Kiota.Abstractions.ApiException { ResponseStatusCode = 404 },
        new Bale.Core.Api.Models.Problem { ResponseStatusCode = 403, Detail = "Profile verification required" },
        new InvalidOperationException(),
    };

    [Theory]
    [MemberData(nameof(LastingFailures))]
    public void OnlyATransientFailureIsRetried(Exception error)
    {
        var state = Loaded("recent");
        Assert.True(state.Fail(state.RequestRefresh()!, error));
        Assert.Null(state.PendingRetry);
    }

    [Fact]
    public void TheInitialLoadAndAnExplicitRetryAreNotRetried()
    {
        var state = new HomeFeedState();
        Assert.Null(state.OnShown());
        Assert.True(state.Fail(state.BeginLoad()!, new HttpRequestException()));
        Assert.Null(state.PendingRetry);
        Assert.Equal(HomeFeedStatus.Error, state.Status);
        Assert.True(state.Fail(state.BeginLoad()!, new HttpRequestException()));
        Assert.Null(state.PendingRetry);
    }

    [Fact]
    public void HidingDropsAWaitingRetryAndTheReturnReadsAgain()
    {
        var state = Loaded("recent");
        Assert.True(state.Fail(state.RequestRefresh()!, new HttpRequestException()));
        var waiting = state.PendingRetry!;
        state.OnHidden();
        Assert.Null(state.PendingRetry);
        Assert.Null(state.StartRetry(waiting));
        var back = Assert.IsType<HomeLoadRequest>(state.OnShown());
        Assert.True(back.Quiet);
        Assert.Equal(0, back.Retry);
        // The old wait ending after the return starts nothing.
        Assert.Null(state.StartRetry(waiting));
    }

    [Fact]
    public void AnExplicitLoadReplacesAWaitingRetry()
    {
        var state = Loaded();
        Assert.True(state.Fail(state.RequestRefresh()!, new HttpRequestException()));
        Assert.Equal(HomeFeedStatus.Error, state.Status);
        var waiting = state.PendingRetry!;
        var load = Assert.IsType<HomeLoadRequest>(state.BeginLoad());
        Assert.False(load.Quiet);
        Assert.Null(state.PendingRetry);
        Assert.Null(state.StartRetry(waiting));
        Assert.True(state.Apply(load, Rows("recent")));
        Assert.Null(state.TakePendingRefresh());
    }

    [Fact]
    public void FirstLoadMayFinishWhileHiddenWithoutStartingAnotherRead()
    {
        var state = new HomeFeedState();
        var initial = state.BeginLoad()!;
        state.OnShown();
        state.OnHidden();
        Assert.True(state.Apply(initial, Rows("recent")));
        Assert.Null(state.TakePendingRefresh());
        Assert.False(state.IsShown);
        Assert.True(state.OnShown()!.Quiet);
    }
}
