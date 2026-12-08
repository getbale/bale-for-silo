using System.ComponentModel;
using Bale.Core.Browse;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Views;

internal sealed record LibraryRecommendedEntry(string LibraryId, string Title, string? MediaScope);

public sealed partial class LibrarySectionChoiceView(LibrarySection section)
{
    public LibrarySection Section { get; } = section;
    public string Title => Section.ToString();
    public Visibility RecommendedVisibility => Section == LibrarySection.Recommended ? Visibility.Visible : Visibility.Collapsed;
    public Visibility BrowseVisibility => Section == LibrarySection.Browse ? Visibility.Visible : Visibility.Collapsed;
    public Visibility CollectionsVisibility => Section == LibrarySection.Collections ? Visibility.Visible : Visibility.Collapsed;
}

public sealed partial class LibraryPanelRow(string key, string title, Action choose) : INotifyPropertyChanged
{
    public string Key { get; } = key;
    public string Title { get; } = title;
    public Action Choose { get; } = choose;
    public string Detail { get; private set; } = string.Empty;
    public string Mark { get; private set; } = string.Empty;
    public double RowOpacity { get; private set; } = 1;
    public event PropertyChangedEventHandler? PropertyChanged;

    public void Update(string detail = "", string mark = "", bool muted = false)
    {
        Detail = detail;
        Mark = mark;
        RowOpacity = muted ? 0.45 : 1;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(string.Empty));
    }
}
