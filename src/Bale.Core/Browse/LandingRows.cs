using Bale.Core.Native;

namespace Bale.Core.Browse;

/// <summary>The rows of Home or For You, held by Rust. They never change. Whoever got them disposes them.</summary>
public sealed class LandingRows : IDisposable
{
    private IReadOnlyList<PageRow>? _rows;

    internal LandingRows(BaleCorePage page) => Page = page;

    internal BaleCorePage Page { get; }

    public IReadOnlyList<PageRow> Rows => _rows ??= Page.Rows();

    public void Dispose() => Page.Dispose();

    /// <summary>The facts of one card, or null where there is none.</summary>
    public PageCard? Card(int row, int column) => Page.Card(row, column);

    /// <summary>What the Home rows editor shows of each row.</summary>
    public LandingRowPreview[] Previews() => Page.Previews();
}
