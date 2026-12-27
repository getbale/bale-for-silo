using Bale.Core.Browse;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// What the menus ask beside their pages, so that one test can drive <see cref="SiloClient"/> and the C# it was
/// (<see cref="MenuCallsReference"/>) alike.
/// </summary>
internal interface IMenuCalls
{
    /// <summary>All that the badges on cards are drawn from.</summary>
    Task<object?> CardOverlaysAsync();
    Task<object?> LibraryTabsAsync();
}

internal sealed class MenuCalls(SiloClient client) : IMenuCalls
{
    public async Task<object?> CardOverlaysAsync() => (await client.ReadCardOverlaysAsync()).Native;
    public async Task<object?> LibraryTabsAsync() => await client.Browse.LoadLibraryTabsAsync();
}
