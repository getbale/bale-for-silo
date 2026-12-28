using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Automation.Peers;
using Windows.UI.Xaml.Automation.Provider;

namespace Bale.Xbox.Controls;

/// <summary>
/// What a screen reader reads of what Rust draws in one element, whose visuals it can't see: a list of item peers named like the
/// cards, and the one that Rust focuses raises focus-changed. For <see cref="PagesElement"/> and <see cref="RustGridHost"/>.
/// </summary>
internal sealed partial class DrawnItems
{
    private readonly Func<bool> _isRead;
    private readonly List<string> _names = [];
    private readonly Dictionary<int, ItemPeer> _peers = [];
    private ItemPeer? _other;
    // The text field that Rust draws and has focus, or null.
    private FieldPeer? _field;

    /// <param name="isRead">The element has the focus, and it is for these that it has it.</param>
    internal DrawnItems(Func<bool> isRead) => _isRead = isRead;

    /// <summary>What all of it is called.</summary>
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

    /// <summary>Something else is drawn there from now on.</summary>
    internal void Reset()
    {
        Clear();
        _field = null;
        Title = FocusedName = string.Empty;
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
        if (_isRead() && AutomationPeer.ListenerExists(AutomationEvents.AutomationFocusChanged))
            peer.RaiseAutomationEvent(AutomationEvents.AutomationFocusChanged);
    }

    /// <summary>
    /// Focus is on a text field Rust draws: Narrator hears an edit box named <paramref name="name"/> holding
    /// <paramref name="value"/> (a password's is never given). <paramref name="setValue"/> takes a screen reader's text.
    /// </summary>
    internal void FieldFocused(string name, string value, bool password, Action<string>? setValue)
    {
        var field = _field ??= new FieldPeer(this);
        var moved = Focused != -2 || field.Name != name;
        Focused = -2;
        FocusedName = name;
        field.Name = name;
        field.Password = password;
        field.SetValueAction = setValue;
        var before = field.Value;
        field.Value = password ? string.Empty : value;
        if (!_isRead()) return;
        if (moved && AutomationPeer.ListenerExists(AutomationEvents.AutomationFocusChanged))
            field.RaiseAutomationEvent(AutomationEvents.AutomationFocusChanged);
        else if (!password && before != field.Value && AutomationPeer.ListenerExists(AutomationEvents.PropertyChanged))
            field.RaisePropertyChangedEvent(ValuePatternIdentifiers.ValueProperty, before, field.Value);
    }

    private ItemPeer Peer(int index)
    {
        if (!_peers.TryGetValue(index, out var peer)) _peers[index] = peer = new ItemPeer(this, index);
        peer.Name = _names[index];
        return peer;
    }

    /// <summary>What a screen reader finds in the element.</summary>
    internal List<AutomationPeer> Children()
    {
        var children = new List<AutomationPeer>(_names.Count + 1);
        for (var i = 0; i < _names.Count; i++) children.Add(Peer(i));
        if (Focused == -2 && _field is { } field) children.Add(field);
        else if (Focused < 0 && _other is { } other) children.Add(other);
        return children;
    }

    /// <summary>A text field Rust draws: an edit box with a value, as the XAML TextBox and PasswordBox were.</summary>
    internal sealed partial class FieldPeer(DrawnItems owner) : AutomationPeer, IValueProvider
    {
        internal string Name { get; set; } = string.Empty;
        internal bool Password { get; set; }
        internal Action<string>? SetValueAction { get; set; }

        public string Value { get; internal set; } = string.Empty;

        public bool IsReadOnly => SetValueAction is null;

        public void SetValue(string value) => SetValueAction?.Invoke(value);

        protected override object? GetPatternCore(PatternInterface patternInterface) =>
            patternInterface == PatternInterface.Value ? this : base.GetPatternCore(patternInterface);

        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Edit;

        protected override string GetClassNameCore() => Password ? "PasswordBox" : "TextBox";

        protected override string GetNameCore() => Name;

        protected override bool IsPasswordCore() => Password;

        protected override bool HasKeyboardFocusCore() =>
            owner._isRead() && owner.Focused == -2;

        protected override bool IsKeyboardFocusableCore() => true;

        protected override bool IsContentElementCore() => true;

        protected override bool IsControlElementCore() => true;

        protected override bool IsEnabledCore() => true;

        protected override bool IsOffscreenCore() => false;
    }

    private sealed partial class ItemPeer(DrawnItems owner, int index) : AutomationPeer
    {
        internal string Name { get; set; } = string.Empty;

        protected override AutomationControlType GetAutomationControlTypeCore() =>
            index < 0 ? AutomationControlType.Button : AutomationControlType.ListItem;

        protected override string GetClassNameCore() => index < 0 ? "RustGridButton" : "RustGridCard";

        protected override string GetNameCore() => Name;

        protected override bool HasKeyboardFocusCore() =>
            owner._isRead() && owner.Focused == index;

        protected override bool IsKeyboardFocusableCore() => true;

        protected override bool IsContentElementCore() => true;

        protected override bool IsControlElementCore() => true;

        protected override bool IsEnabledCore() => true;

        protected override bool IsOffscreenCore() => false;
    }
}
