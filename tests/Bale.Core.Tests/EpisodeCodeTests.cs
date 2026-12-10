using Bale.Core.Detail;

namespace Bale.Core.Tests;

public sealed class EpisodeCodeTests
{
    [Theory]
    [InlineData(1L, 1L, "S01E01")]
    [InlineData(0L, 3L, "S00E03")]
    [InlineData(12L, 104L, "S12E104")]
    [InlineData(null, 2L, "E02")]
    public void OneSpellingEverywhere(long? season, long episode, string expected) =>
        Assert.Equal(expected, EpisodeCode.Format(season, episode));
}

public sealed class EpisodeRangeTests
{
    [Theory]
    [InlineData(12L, 15L, 16L, "S12E15–E16")]
    [InlineData(1L, 1L, 1L, "S01E01")]
    [InlineData(1L, 5L, 3L, "S01E05")]
    [InlineData(null, 9L, 10L, "E09–E10")]
    [InlineData(2L, 99L, 101L, "S02E99–E101")]
    public void RangeKeepsTheSpelling(long? season, long episode, long? end, string expected) =>
        Assert.Equal(expected, EpisodeCode.Format(season, episode, end));
}
