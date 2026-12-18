using Bale.Core.Detail;
using Windows.UI.Xaml;

namespace Bale.Xbox.Views;

/// <summary>A selector row preserves its catalog identity while subtitle rows are sorted for display.</summary>
public sealed partial class PlaybackOptionView(PlaybackSelectorOption option, int index)
{
    public PlaybackSelectorOption Option { get; } = option;
    public int Index { get; } = index;
    public Visibility CheckVisibility => Option.IsSelected ? Visibility.Visible : Visibility.Collapsed;
    public Visibility DetailVisibility => string.IsNullOrWhiteSpace(Option.Detail) ? Visibility.Collapsed : Visibility.Visible;
    public string AutomationName => string.IsNullOrWhiteSpace(Option.Detail) ? Option.Title : Option.Title + ", " + Option.Detail;
}
