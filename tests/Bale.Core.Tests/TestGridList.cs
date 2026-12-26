using Bale.Core.Browse;
using Bale.Core.Native;

namespace Bale.Core.Tests;

/// <summary>A grid's list, held as Search and the Person page hold theirs.</summary>
internal sealed class TestGridList() : GridList(BaleCoreGridList.Open())
{
    public GridRequest Begin() => ReadFirst(keep: false);

    public GridRequest? BeginMore(bool retry = false) => ReadNext(retry);

    public bool Apply(GridRequest request, GridPageResult page) => Accept(request, page);

    public bool Fail(GridRequest request) => AcceptFailure(request);
}
