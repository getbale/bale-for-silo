using Bale.Core.Browse;
using Bale.Core.Layout;
using Reference = Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// The rail model slice of the Rust port (docs/rust-port.md, "Rail model (phase 1)"): the Rust-backed slot layout,
/// artwork windows and the focus-memory store against their C# originals in Reference/, fed the same random inputs.
/// </summary>
public class RustPortRailDifferentialTests
{
    private const int Runs = 400;

    [Fact]
    public void MeasureMatches()
    {
        var random = new Random(31);
        for (var run = 0; run < 4_000; run++)
        {
            var slots = random.Next(-1, 14);
            var gap = Pick(random, [0, 8, 16, 20, 24.5, -1, double.NaN]);
            var breathing = Pick(random, [0, 6, 10, 12.25, -0.5]);
            var aspect = Pick(random, [1.5, 200d / 360d, 1, 9d / 16d, 0, -1]);
            var canvas = Pick(random, [960, 1920, 1280, 0, 100 + random.NextDouble() * 2000]);
            var safe = Pick(random, [48, 0, 27, 96, 480, -1, random.NextDouble() * 200]);
            var expected = Outcome(() => Map(Reference.RailSlotLayout.Measure(slots, gap, breathing, aspect, canvas, safe)));
            var actual = Outcome(() => RailSlotLayout.Measure(slots, gap, breathing, aspect, canvas, safe));
            Assert.Equal(expected, actual);
        }
    }

    [Fact]
    public void LayoutMathMatches()
    {
        var random = new Random(32);
        foreach (var layout in Layouts(random))
        {
            var reference = Map(layout);
            Assert.Equal(reference.SafeWidth, layout.SafeWidth);
            Assert.Equal(reference.FrameWidth, layout.FrameWidth);
            Assert.Equal(reference.SideInset, layout.SideInset);
            Assert.Equal(reference.TrailingInset, layout.TrailingInset);
            Assert.Equal(reference.FrameStart, layout.FrameStart);
            Assert.Equal(reference.FrameEnd, layout.FrameEnd);
            Assert.Equal(reference.Pitch, layout.Pitch);
            Assert.Equal(reference.PosterPixelWidth, layout.PosterPixelWidth);
            Assert.Equal(reference.PosterPixelHeight, layout.PosterPixelHeight);
            for (var i = 0; i < 40; i++)
            {
                var scale = Pick(random, [1, 1.05, 1.1, random.NextDouble() * 2]);
                var ring = Pick(random, [0, 2, 3.5, random.NextDouble() * 10]);
                Assert.Equal(reference.FocusedStart(scale, ring), layout.FocusedStart(scale, ring));
                Assert.Equal(reference.FocusedEnd(scale, ring), layout.FocusedEnd(scale, ring));
                Assert.Equal(reference.FitsWithinSafeLines(scale, ring), layout.FitsWithinSafeLines(scale, ring));

                var count = random.Next(-1, 45);
                var index = random.Next(-2, 48);
                var offset = Offset(random, layout);
                var scrollable = Pick(random, [double.PositiveInfinity, 0, layout.MaxOffset(Math.Max(0, count)),
                    layout.MaxOffset(Math.Max(0, count)) - layout.TrailingInset, random.NextDouble() * 4000]);
                var force = random.Next(2) == 0;
                Assert.Equal(reference.SnapOffset(count, offset), layout.SnapOffset(count, offset));
                Assert.Equal(reference.MaxOffset(count), layout.MaxOffset(count));
                Assert.Equal(reference.ExtentWidth(count), layout.ExtentWidth(count));
                Assert.Equal(reference.ScrollOffset(index, count, offset), layout.ScrollOffset(index, count, offset));
                Assert.Equal(reference.RestoreOffset(offset, index, count, scrollable, force),
                    layout.RestoreOffset(offset, index, count, scrollable, force));
                var viewport = Pick(random, [960, 0, -1, 1920, random.NextDouble() * 1200]);
                Assert.Equal(Map(Reference.ArtworkWindow.ForRail(reference, count, offset, viewport)),
                    ArtworkWindow.ForRail(layout, count, offset, viewport));
            }
        }

        for (var i = 0; i < 2_000; i++)
        {
            var value = Pick(random, [random.NextDouble() * 1000 - 500, random.Next(-100, 100) / 4.0, double.NaN, -0.25, 0.25, 0.75]);
            Assert.Equal(Reference.RailSlotLayout.FloorToHalf(value), RailSlotLayout.FloorToHalf(value));
            Assert.Equal(Reference.RailSlotLayout.RoundToHalf(value), RailSlotLayout.RoundToHalf(value));
        }
    }

    [Fact]
    public void FocusMemoryMatches()
    {
        var random = new Random(35);
        for (var run = 0; run < Runs; run++)
        {
            var layout = Pick(random, [RailSlotLayout.HomePoster, RailSlotLayout.HomeLandscape, RailSlotLayout.Calendar,
                RailSlotLayout.FromTokens(LayoutTokens.Xbox, LayoutTokens.Xbox.Poster)]);
            var referenceLayout = Map(layout);
            var expected = new Reference.FocusMemory();
            var actual = new FocusMemory();
            for (var step = 0; step < 60; step++)
            {
                var rails = RandomRails(random);
                switch (random.Next(4))
                {
                    case 0:
                        expected.NoteInput();
                        actual.NoteInput();
                        break;
                    case 1:
                        var rail = random.Next(rails.Count);
                        if (rails[rail].Cards.Count == 0) break;
                        var item = random.Next(rails[rail].Cards.Count);
                        var slot = random.Next(-2, 12);
                        expected.Remember(rails, rail, item, slot, referenceLayout);
                        actual.RememberRail(rails[rail].Id, rails[rail].Cards[item].ContentId, item, slot, layout, focused: true);
                        break;
                    default:
                        foreach (var row in rails)
                        {
                            var e = expected.ResolveItem(row, referenceLayout);
                            // A rail without cards, or that nothing is remembered of, has no place.
                            FocusMemoryPosition? place = expected.Zones.ContainsKey(row.Id) && row.Cards.Count > 0
                                ? new(e.Index, e.Slot, e.Offset) : null;
                            Assert.Equal(place, actual.ResolveRail(row.Id, row.Cards.Select(card => card.ContentId).ToArray(), layout));
                        }
                        break;
                }
                Assert.Equal(expected.FocusedZone, actual.FocusedZone);
                Assert.Equal(expected.HasInput, actual.HasInput);
                Assert.Equal(
                    expected.Zones.OrderBy(z => z.Key, StringComparer.Ordinal).Select(z => (z.Key, z.Value.ItemId, z.Value.IndexHint, z.Value.SlotHint)),
                    actual.Zones.OrderBy(z => z.Key, StringComparer.Ordinal).Select(z => (z.Key, z.Value.ItemId, z.Value.IndexHint, z.Value.SlotHint)));
            }
        }
    }

    /// <summary>The same rails, each with other cards every time; no card is in a rail twice.</summary>
    private static List<Reference.MediaRow> RandomRails(Random random) => new[] { "recent", "cw", "next_up_1", "\0x", "" }.Select(id =>
        new Reference.MediaRow(id, "Row", "genre", false, Reference.CardShape.Poster, Enumerable.Range(0, random.Next(0, 24))
            .Select(_ => $"m{random.Next(0, 40)}").Distinct()
            .Select(card => new MediaCard(card, "movie", card, null, null, null, null, null, null, null, null, null, null, [], null, null, null))
            .ToList())).ToList();

    private static IEnumerable<RailSlotLayout> Layouts(Random random)
    {
        yield return RailSlotLayout.HomePoster;
        yield return RailSlotLayout.HomeLandscape;
        yield return RailSlotLayout.Calendar;
        yield return RailSlotLayout.FromTokens(LayoutTokens.Xbox, LayoutTokens.Xbox.Poster);
        for (var i = 0; i < Runs; i++)
        {
            yield return random.Next(3) == 0
                ? new RailSlotLayout(Pick(random, [960, 1920]), Pick(random, [48, 0, 27.5]), random.Next(1, 12),
                    random.Next(0, 40) / 2.0, random.Next(0, 30) / 2.0, random.Next(1, 600) / 2.0, random.Next(1, 600) / 2.0,
                    random.Next(-20, 40) / 4.0)
                : RailSlotLayout.Measure(random.Next(1, 10), random.Next(0, 40) / 2.0, random.Next(0, 30) / 2.0,
                    Pick(random, [1.5, 200d / 360d, 1]), Pick(random, [960, 1920]), Pick(random, [48, 0, 27.5]));
        }
    }

    private static double Offset(Random random, RailSlotLayout layout) => random.Next(10) switch
    {
        0 => double.NaN,
        1 => -random.NextDouble() * 500,
        2 => random.NextDouble() * 5000,
        3 => (random.Next(0, 40) + 0.5) * layout.Pitch,
        4 => Pick(random, [double.PositiveInfinity, double.NegativeInfinity, 1e300, -0.0]),
        _ => random.Next(0, 40) * layout.Pitch + Pick(random, [0, 0.4, -0.4, 0.9, -0.9]),
    };

    private static T Pick<T>(Random random, T[] values) => values[random.Next(values.Length)];

    private static Reference.RailSlotLayout Map(RailSlotLayout layout) => new(layout.CanvasWidth, layout.SafeInset,
        layout.VisibleSlots, layout.Gap, layout.MinBreathing, layout.CardWidth, layout.CardHeight, layout.Breathing);

    private static RailSlotLayout Map(Reference.RailSlotLayout layout) => new(layout.CanvasWidth, layout.SafeInset,
        layout.VisibleSlots, layout.Gap, layout.MinBreathing, layout.CardWidth, layout.CardHeight, layout.Breathing);

    private static ArtworkWindow Map(Reference.ArtworkWindow window) => new(window.Start, window.End);

    /// <summary>A result or the exception's type, parameter name and message, so both sides must fail alike.</summary>
    private static object? Outcome<T>(Func<T> run)
    {
        try
        {
            return run();
        }
        catch (Exception ex)
        {
            return (ex.GetType(), (ex as ArgumentException)?.ParamName, ex.Message);
        }
    }
}
