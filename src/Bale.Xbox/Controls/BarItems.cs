using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Automation.Peers;
using Windows.UI.Xaml.Automation.Provider;

namespace Bale.Xbox.Controls;

/// <summary>
/// What a screen reader reads of the shell's bar, which Rust draws: its tabs (the current one selected), the profile's avatar and
/// the open menu's rows, named as the bar labels them. The item with the focus raises focus-changed. For <see cref="PagesElement"/>.
/// </summary>
internal sealed partial class BarItems
{
    internal enum ItemKind { Tab, Avatar, Row }

    internal readonly record struct Item(ItemKind Kind, string Name, bool Selected);

    private readonly FrameworkElement _element;
    private readonly Func<bool> _isRead;
    private readonly List<ItemPeer> _peers = [];

    /// <param name="element">Where they are drawn.</param>
    /// <param name="isRead">It has the focus, and it is for these that it has it.</param>
    internal BarItems(FrameworkElement element, Func<bool> isRead) => (_element, _isRead) = (element, isRead);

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
        if (focused >= 0 && focused < _peers.Count && _isRead()
            && AutomationPeer.ListenerExists(AutomationEvents.AutomationFocusChanged))
            _peers[focused].RaiseAutomationEvent(AutomationEvents.AutomationFocusChanged);
    }

    /// <summary>The model left the bar.</summary>
    internal void Release() => Focused = -1;

    /// <summary>What a screen reader finds in the element.</summary>
    internal List<AutomationPeer> Children() => [.. _peers];

    private sealed partial class ItemPeer(BarItems owner, int index) : AutomationPeer, ISelectionItemProvider
    {
        internal Item Item { get; set; }

        public bool IsSelected => Item is { Kind: ItemKind.Tab, Selected: true };

        public IRawElementProviderSimple SelectionContainer =>
            ProviderFromPeer(FrameworkElementAutomationPeer.CreatePeerForElement(owner._element));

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
            owner._isRead() && owner.Focused == index;

        protected override bool IsKeyboardFocusableCore() => true;

        protected override bool IsContentElementCore() => true;

        protected override bool IsControlElementCore() => true;

        protected override bool IsEnabledCore() => true;

        protected override bool IsOffscreenCore() => false;
    }
}
