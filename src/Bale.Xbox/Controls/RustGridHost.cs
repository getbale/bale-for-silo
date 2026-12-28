using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation.Peers;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Controls;

/// <summary>An element that Rust draws in and moves its own focus in: the player's controls. A screen reader finds <see cref="DrawnItems"/>.</summary>
public sealed partial class RustGridHost : ContentControl
{
    private readonly DrawnItems _items;

    public RustGridHost() => _items = new DrawnItems(() => FocusState != FocusState.Unfocused);

    internal string Title { init => _items.Title = value; }

    /// <summary>What Rust's focus is called (debug `where`).</summary>
    internal string FocusedName => _items.FocusedName;

    internal void Clear() => _items.Clear();

    /// <summary>Rust moved its focus to card <paramref name="index"/> (or to something else, -1) named <paramref name="name"/>.</summary>
    internal void FocusChanged(int index, string name) => _items.FocusChanged(index, name);

    protected override AutomationPeer OnCreateAutomationPeer() => new ListPeer(this);

    private sealed partial class ListPeer(RustGridHost owner) : FrameworkElementAutomationPeer(owner)
    {
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.List;

        protected override string GetClassNameCore() => nameof(RustGridHost);

        protected override string GetNameCore() => owner._items.Title;

        protected override IList<AutomationPeer> GetChildrenCore() => owner._items.Children();
    }
}
