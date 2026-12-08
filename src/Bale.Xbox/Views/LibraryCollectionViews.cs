using System.Collections.ObjectModel;
using Bale.Core;
using Bale.Core.Browse;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Views;

internal sealed class LibraryCollectionsEntry(string libraryId, string title, string? mediaScope, SiloClient client)
{
    public string LibraryId { get; } = libraryId;
    public string Title { get; } = title;
    public string? MediaScope { get; } = mediaScope;
    public SiloClient Client { get; } = client;
    public string? ProfileId { get; } = client.ProfileId;
    public IReadOnlyList<LibraryCollectionSection>? Sections { get; set; }
    public string? LastFocusedId { get; set; }
    public int LastFocusedIndex { get; set; }
    public bool IsCurrent => ReferenceEquals(Client, Session.Client) && Client.ProfileId == ProfileId;
}

public sealed partial class LibraryCollectionRowView(string? header, IReadOnlyList<CardView> cards)
{
    public string Header { get; } = header ?? string.Empty;
    /// <summary>D9: the group name in tvOS's mono eyebrow casing (TVLibraryCollectionsView.swift:83 uppercased()).</summary>
    public string Eyebrow => Header.ToUpperInvariant();
    public bool IsHeader { get; } = header is not null;
    // An interface-typed list bound by x:Bind reached the GridView empty under Native AOT; the
    // concrete ObservableCollection is what CalendarViews/BrowseViews bind successfully.
    public ObservableCollection<CardView> Cards { get; } = new(cards);
}

public sealed partial class LibraryCollectionRowTemplateSelector : DataTemplateSelector
{
    public DataTemplate HeaderTemplate { get; set; } = null!;
    public DataTemplate CardsTemplate { get; set; } = null!;
    protected override DataTemplate SelectTemplateCore(object item) => item is LibraryCollectionRowView { IsHeader: true } ? HeaderTemplate : CardsTemplate;
    protected override DataTemplate SelectTemplateCore(object item, DependencyObject container) => SelectTemplateCore(item);
}
