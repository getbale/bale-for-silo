using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Views;

internal sealed partial class MediaGridGap { }

public sealed partial class MediaGridTemplateSelector : DataTemplateSelector
{
    public DataTemplate CardTemplate { get; set; } = null!;
    public DataTemplate GapTemplate { get; set; } = null!;

    protected override DataTemplate SelectTemplateCore(object item) =>
        item is MediaGridGap ? GapTemplate : CardTemplate;

    protected override DataTemplate SelectTemplateCore(object item, DependencyObject container) => SelectTemplateCore(item);
}
