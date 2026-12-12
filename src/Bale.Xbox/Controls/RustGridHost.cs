#if DEBUG_SERVER
using Windows.UI.Xaml.Automation.Peers;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Controls;

/// <summary>
/// The element a Rust grid page (RustGridPage) draws in. Narrator can't see Rust's visuals, so this element's peer is a
/// list of item peers named like the XAML cards, and the card Rust focuses raises focus-changed.
/// </summary>
public sealed partial class RustGridHost : ContentControl
{
    private readonly List<string> _names = [];
    private readonly Dictionary<int, ItemPeer> _peers = [];
    private ItemPeer? _other;

    internal string Title { get; set; } = string.Empty;

    /// <summary>The card focused, or -1 when focus is on something else of the page (Retry).</summary>
    internal int Focused { get; private set; } = -1;

    /// <summary>What Rust's focus is called (debug `where`).</summary>
    internal string FocusedName { get; private set; } = string.Empty;

    internal void SetItems(IEnumerable<string> names, bool append)
    {
        if (!append) Clear();
        _names.AddRange(names);
    }

    internal void Clear()
    {
        _names.Clear();
        _peers.Clear();
        _other = null;
        Focused = -1;
    }

    /// <summary>Rust moved its focus to card <paramref name="index"/> (or to something else, -1) named <paramref name="name"/>.</summary>
    internal void FocusChanged(int index, string name)
    {
        Focused = index;
        FocusedName = name;
        AutomationPeer peer;
        if (index >= 0 && index < _names.Count)
        {
            _names[index] = name;
            peer = Peer(index);
        }
        else
        {
            peer = _other ??= new ItemPeer(this, -1);
            _other.Name = name;
        }
        if (FocusState != Windows.UI.Xaml.FocusState.Unfocused
            && AutomationPeer.ListenerExists(AutomationEvents.AutomationFocusChanged))
            peer.RaiseAutomationEvent(AutomationEvents.AutomationFocusChanged);
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new ListPeer(this);

    private ItemPeer Peer(int index)
    {
        if (!_peers.TryGetValue(index, out var peer)) _peers[index] = peer = new ItemPeer(this, index);
        peer.Name = _names[index];
        return peer;
    }

    private sealed partial class ListPeer(RustGridHost owner) : FrameworkElementAutomationPeer(owner)
    {
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.List;

        protected override string GetClassNameCore() => nameof(RustGridHost);

        protected override string GetNameCore() => owner.Title;

        protected override IList<AutomationPeer> GetChildrenCore()
        {
            var children = new List<AutomationPeer>(owner._names.Count + 1);
            for (var i = 0; i < owner._names.Count; i++) children.Add(owner.Peer(i));
            if (owner.Focused < 0 && owner._other is { } other) children.Add(other);
            return children;
        }
    }

    private sealed partial class ItemPeer(RustGridHost owner, int index) : AutomationPeer
    {
        internal string Name { get; set; } = string.Empty;

        protected override AutomationControlType GetAutomationControlTypeCore() =>
            index < 0 ? AutomationControlType.Button : AutomationControlType.ListItem;

        protected override string GetClassNameCore() => index < 0 ? "RustGridButton" : "RustGridCard";

        protected override string GetNameCore() => Name;

        protected override bool HasKeyboardFocusCore() =>
            owner.FocusState != Windows.UI.Xaml.FocusState.Unfocused && owner.Focused == index;

        protected override bool IsKeyboardFocusableCore() => true;

        protected override bool IsContentElementCore() => true;

        protected override bool IsControlElementCore() => true;

        protected override bool IsEnabledCore() => true;

        protected override bool IsOffscreenCore() => false;
    }
}
#endif
