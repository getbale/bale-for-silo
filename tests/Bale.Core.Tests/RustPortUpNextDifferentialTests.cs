using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

public sealed class RustPortUpNextDifferentialTests
{
    [Fact]
    public void NextInSeasonFirstAndNextSeasonMatchReference()
    {
        var rng = new Random(0x5EED_1601);
        for (var trial = 0; trial < 500; trial++)
        {
            var epCount = trial == 0 ? 0 : trial == 1 ? 300 : rng.Next(0, 20);
            var episodes = new EpisodeCard[epCount];
            for (var i = 0; i < epCount; i++)
            {
                var epNum = rng.Next(-2, 15);
                episodes[i] = new EpisodeCard($"ep-{i}", 1, epNum, $"E{epNum}", null, null, null, null, 0, false);
            }

            Assert.Equal(PlaybackUpNextReference.First(episodes)?.ContentId, PlaybackUpNext.First(episodes)?.ContentId);
            for (var q = 0; q < 5; q++)
            {
                var target = rng.Next(-3, 16);
                Assert.Equal(
                    PlaybackUpNextReference.NextInSeason(episodes, target)?.ContentId,
                    PlaybackUpNext.NextInSeason(episodes, target)?.ContentId);
            }

            var seasonCount = trial == 0 ? 0 : trial == 1 ? 300 : rng.Next(0, 12);
            var seasons = new SeasonChoice[seasonCount];
            for (var i = 0; i < seasonCount; i++)
            {
                var num = rng.Next(-1, 10);
                var count = rng.Next(-1, 12);
                var specials = num == 0 || rng.Next(5) == 0;
                seasons[i] = new SeasonChoice(num, specials ? "Specials" : $"S{num}", count) { IsSpecials = specials };
            }

            for (var q = 0; q < 5; q++)
            {
                var current = rng.Next(-1, 10);
                Assert.Equal(
                    PlaybackUpNextReference.NextSeason(seasons, current),
                    PlaybackUpNext.NextSeason(seasons, current));
            }
        }
    }

    [Fact]
    public void PromptClampAndCrossingMatchReference()
    {
        var rng = new Random(0x5EED_1602);
        long[] edgeSeconds = [long.MinValue, -100, -1, 0, 1, 30, 120, 121, 600, long.MaxValue];
        foreach (var s in edgeSeconds)
            Assert.Equal(PlaybackUpNextReference.Clamp(s), NextUpPrompt.Clamp(s));

        double?[] durations = [null, double.NaN, double.PositiveInfinity, double.NegativeInfinity, -10, 0, 10, 600, 2892.5];
        for (var trial = 0; trial < 1000; trial++)
        {
            var dur = durations[rng.Next(durations.Length)];
            var prompt = rng.Next(-5, 130);
            var prev = rng.NextDouble() * 3000.0 - 50.0;
            var pos = prev + (rng.NextDouble() * 60.0 - 10.0);
            Assert.Equal(
                PlaybackUpNextReference.CrossesPromptPoint(prev, pos, dur, prompt),
                NextUpPrompt.CrossesPromptPoint(prev, pos, dur, prompt));
        }
    }

    [Fact]
    public void UpNextStateMatchesReferenceOnRandomSequences()
    {
        var rng = new Random(0x5EED_1603);
        for (var trial = 0; trial < 200; trial++)
        {
            var initialAutoPlay = rng.Next(2) == 0;
            var expected = new PlaybackUpNextStateReference(initialAutoPlay);
            var actual = new PlaybackUpNextState(initialAutoPlay);
            var nowMs = (long)rng.Next(0, 10_000);
            var position = 0.0;
            double? duration = rng.Next(6) == 0 ? null : rng.Next(30, 3600);
            double? credits = rng.Next(4) == 0 ? null : duration is { } d ? d - rng.Next(5, 120) : 500.0;

            for (var step = 0; step < 60; step++)
            {
                nowMs += rng.Next(0, 4000);
                var prev = position;
                position = Math.Max(0, position + rng.NextDouble() * 80.0 - 15.0);
                var op = rng.Next(8);
                switch (op)
                {
                    case 0:
                        var ap = rng.Next(2) == 0;
                        expected.SetAutoPlay(ap, nowMs, position, duration);
                        actual.SetAutoPlay(ap, nowMs, position, duration);
                        break;
                    case 1:
                        Assert.Equal(expected.ShowNow(), actual.ShowNow());
                        break;
                    case 2:
                    case 3:
                        var prompt = rng.Next(-2, 90);
                        var seeking = rng.Next(4) == 0;
                        Assert.Equal(
                            expected.OnPosition(prev, position, duration, credits, prompt, seeking),
                            actual.OnPosition(prev, position, duration, credits, prompt, seeking));
                        break;
                    case 4:
                        expected.NoteCredits(position, credits);
                        actual.NoteCredits(position, credits);
                        break;
                    case 5:
                        Assert.Equal(expected.OnEnded(nowMs), actual.OnEnded(nowMs));
                        break;
                    case 6:
                        Assert.Equal(expected.Tick(nowMs, position, duration), actual.Tick(nowMs, position, duration));
                        break;
                    default:
                        expected.Dismiss();
                        actual.Dismiss();
                        break;
                }

                Assert.Equal(expected.AutoPlay, actual.AutoPlay);
                Assert.Equal(expected.CanShowNow, actual.CanShowNow);
                Assert.Equal(expected.Visible, actual.Visible);
                Assert.Equal(expected.Finished, actual.Finished);
                Assert.Equal(expected.VideoEnded, actual.VideoEnded);
                Assert.Equal(expected.Countdown, actual.Countdown);
            }
        }
    }
}
