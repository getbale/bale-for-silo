using Bale.Core.Browse;

namespace Bale.Core.Tests;

public class FeedReadsTests
{
    private readonly FeedReads _reads = new();

    [Fact]
    public void ReadsRunOneAtATimeAndASecondFollowsTheFirst()
    {
        var first = _reads.Begin()!.Value;
        Assert.Null(_reads.Begin());
        Assert.Null(_reads.Begin());
        Assert.True(_reads.Takes(first));
        Assert.True(_reads.End(first));
        var second = _reads.Begin()!.Value;
        Assert.True(_reads.Takes(second));
        Assert.False(_reads.End(second));
    }

    [Fact]
    public void AnAnswerFromBeforeAChangeIsDroppedAndReadAgain()
    {
        var before = _reads.Begin()!.Value;
        _reads.BeginChange();
        Assert.False(_reads.Takes(before));
        // The server doesn't have the change yet: a read now would bring the old card back.
        Assert.False(_reads.End(before));
        Assert.Null(_reads.Begin());
        Assert.True(_reads.EndChange(refresh: false));
        var after = _reads.Begin()!.Value;
        Assert.True(_reads.Takes(after));
    }

    [Fact]
    public void AnAnswerThatOutlivesTheChangeIsStillFromBeforeIt()
    {
        var before = _reads.Begin()!.Value;
        _reads.BeginChange();
        Assert.False(_reads.EndChange(refresh: true));
        Assert.False(_reads.Takes(before));
        Assert.True(_reads.End(before));
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void OnlyAChangeThatCanMoveOtherCardsReadsAgain(bool moves)
    {
        _reads.BeginChange();
        Assert.Equal(moves, _reads.EndChange(moves));
    }

    [Fact]
    public void ARefreshWaitsForEveryChange()
    {
        _reads.BeginChange();
        _reads.BeginChange();
        Assert.False(_reads.EndChange(refresh: true));
        Assert.True(_reads.EndChange(refresh: false));
    }
}
