using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Automation.Peers;
using Windows.UI.Xaml.Automation.Provider;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Controls;

/// <summary>
/// The one invisible element that holds XAML focus while the shell model has the Rust top bar (RustShellFocus). Narrator
/// can't see Rust's visuals, so this element's peer lists what the bar shows: its tabs (the current one selected), the
/// profile avatar and the open menu's rows, named as the bar labels them, and the item the model focuses raises
/// focus-changed. Modelled on <see cref="RustGridHost"/>.
/// </summary>
public sealed partial class ShellFocusHost : ContentControl
{
    internal enum ItemKind { Tab, Avatar, Row }

    internal readonly record struct Item(ItemKind Kind, string Name, bool Selected);

    private readonly List<ItemPeer> _peers = [];

    /// <summary>The focused item's index in the last <see cref="Announce"/>, or -1 (nothing of the bar).</summary>
    internal int Focused { get; private set; } = -1;

    /// <summary>The model moved its focus (FocusShell): <paramref name="items"/> are the bar's tabs, avatar and the open menu's rows,
    /// and <paramref name="focused"/> the index of the one focused (-1: none).</summary>
    internal void Announce(IReadOnlyList<Item> items, int focused)
    {
        for (var i = 0; i < items.Count; i++)
        {
            if (i == _peers.Count) _peers.Add(new ItemPeer(this, i));
            _peers[i].Item = items[i];
        }
        if (_peers.Count > items.Count) _peers.RemoveRange(items.Count, _peers.Count - items.Count);
        // Announced on every model move (a menu's columns can reuse an index), never on a mere refresh.
        Focused = focused;
        if (focused >= 0 && focused < _peers.Count
            && FocusState != Windows.UI.Xaml.FocusState.Unfocused
            && AutomationPeer.ListenerExists(AutomationEvents.AutomationFocusChanged))
            _peers[focused].RaiseAutomationEvent(AutomationEvents.AutomationFocusChanged);
    }

    /// <summary>The model left the bar.</summary>
    internal void Release() => Focused = -1;

    protected override AutomationPeer OnCreateAutomationPeer() => new BarPeer(this);

    private sealed partial class BarPeer(ShellFocusHost owner) : FrameworkElementAutomationPeer(owner)
    {
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Group;

        protected override string GetClassNameCore() => nameof(ShellFocusHost);

        protected override IList<AutomationPeer> GetChildrenCore() => new List<AutomationPeer>(owner._peers);
    }

    private sealed partial class ItemPeer(ShellFocusHost owner, int index) : AutomationPeer, ISelectionItemProvider
    {
        internal Item Item { get; set; }

        public bool IsSelected => Item is { Kind: ItemKind.Tab, Selected: true };

        public IRawElementProviderSimple SelectionContainer =>
            ProviderFromPeer(FrameworkElementAutomationPeer.CreatePeerForElement(owner));

        // Selecting goes through the model's keys; the pattern is here to report the current tab.
        public void AddToSelection() { }

        public void RemoveFromSelection() { }

        public void Select() { }

        protected override object? GetPatternCore(PatternInterface patternInterface) =>
            patternInterface == PatternInterface.SelectionItem && Item.Kind == ItemKind.Tab ? this : base.GetPatternCore(patternInterface);

        protected override AutomationControlType GetAutomationControlTypeCore() => Item.Kind switch
        {
            ItemKind.Tab => AutomationControlType.TabItem,
            ItemKind.Avatar => AutomationControlType.Button,
            _ => AutomationControlType.MenuItem,
        };

        protected override string GetClassNameCore() => "RustShell" + Item.Kind;

        protected override string GetNameCore() => Item.Name;

        protected override bool HasKeyboardFocusCore() =>
            owner.FocusState != Windows.UI.Xaml.FocusState.Unfocused && owner.Focused == index;

        protected override bool IsKeyboardFocusableCore() => true;

        protected override bool IsContentElementCore() => true;

        protected override bool IsControlElementCore() => true;

        protected override bool IsEnabledCore() => true;

        protected override bool IsOffscreenCore() => false;
    }
}
