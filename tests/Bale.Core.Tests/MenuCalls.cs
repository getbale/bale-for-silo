using Bale.Core.Browse;
using Bale.Core.Tests.Reference;
using MediaCard = Bale.Core.Browse.MediaCard;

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
    Task<object?> DismissAsync(MediaCard card);
}

internal sealed class MenuCalls(SiloClient client) : IMenuCalls
{
    public async Task<object?> CardOverlaysAsync() => (await client.ReadCardOverlaysAsync()).Native;
    public async Task<object?> LibraryTabsAsync() => await client.Browse.LoadLibraryTabsAsync();
    public async Task<object?> DismissAsync(MediaCard card)
    {
        await client.Browse.DismissFromHomeAsync(card);
        return "dismissed";
    }
}
