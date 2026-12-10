using Bale.Core.Browse;

namespace Bale.Core.Tests;

public class ContainerCensusTests
{
    [Theory]
    [InlineData("MATROSKA,WEBM", ContainerCensus.Mkv)]
    [InlineData("mkv", ContainerCensus.Mkv)]
    [InlineData("MOV,MP4,M4A,3GP,3G2,MJ2", ContainerCensus.Mp4)]
    [InlineData(".m4v", ContainerCensus.Mp4)]
    [InlineData("MPEGTS", ContainerCensus.Ts)]
    [InlineData("m2ts", ContainerCensus.Ts)]
    [InlineData("AVI", ContainerCensus.Avi)]
    [InlineData("", ContainerCensus.Unknown)]
    [InlineData(null, ContainerCensus.Unknown)]
    [InlineData("MPEG", "other: mpeg")]
    public void BucketsContainers(string? container, string bucket) => Assert.Equal(bucket, ContainerCensus.Bucket(container));

    [Fact]
    public void CountsPerKindAndBucket()
    {
        var census = new ContainerCensus();
        census.Add("movie", "MATROSKA,WEBM");
        census.Add("movie", "mkv");
        census.Add("episode", "MPEGTS");
        census.Add("episode", null);
        census.Add("episode", "ASF");
        Assert.Equal(2, census.Count("movie", ContainerCensus.Mkv));
        Assert.Equal(1, census.Count("episode", ContainerCensus.Ts));
        Assert.Equal(1, census.Count("episode", ContainerCensus.Unknown));
        Assert.Equal([ContainerCensus.Mkv, ContainerCensus.Mp4, ContainerCensus.Ts, ContainerCensus.Avi, "other: asf", ContainerCensus.Unknown], census.Buckets());
    }
}
