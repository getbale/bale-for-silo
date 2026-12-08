using System.Text.RegularExpressions;
using System.Xml.Linq;

namespace Bale.Core.Tests;

/// <summary>
/// Static guards for UWP XAML startup and resource integrity that CI's Windows build cannot catch
/// because it cannot launch the Xbox app. Covers the 2026-12-01 startup crash (0.2.856/0.2.858:
/// accessing Application.Resources in App() threw E_UNEXPECTED 0x8000FFFF before OnLaunched),
/// Resource load order, Setter/attribute token types, compiled Detail template types, and
/// the 0.2.866 failure when XAML's hit-test walk reached a closed Composition visual.
/// </summary>
public sealed class XamlStartupSafetyTests
{
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly string XboxXamlRoot = Path.Combine(AppContext.BaseDirectory, "xbox-xaml");
    private static readonly string XboxSrcRoot = Path.Combine(AppContext.BaseDirectory, "xbox-src");

    private static readonly Regex ResourceMarkupRegex = new(
        @"\{(StaticResource|ThemeResource)\s+([^}\s]+)\}",
        RegexOptions.Compiled);

    private static readonly Regex CSharpResourceCastRegex = new(
        @"\((?<type>[A-Za-z0-9_.]+)\)\s*(?:Application\.Current\.)?Resources\[""(?<key>[^""]+)""\]",
        RegexOptions.Compiled);

    private static readonly Regex PreviewOverrideRegex = new(
        @"Override(?:Inset|Double)?\(""(?<key>[^""]+)"",\s*(?<expr>new Thickness\([^)]*\)|\w+)" +
        @"(?:,\s*typeof\((?<target>\w+)\),\s*(?<property>\w+\.\w+)(?:,\s*""(?<style>[^""]+)"")+)?\);",
        RegexOptions.Compiled);

    private static readonly Dictionary<string, string> PropertyExpectedType = new(StringComparer.Ordinal)
    {
        ["Margin"] = "Thickness",
        ["Padding"] = "Thickness",
        ["BorderThickness"] = "Thickness",
        ["services:RailLayout.ContentInset"] = "Thickness",
        ["CornerRadius"] = "CornerRadius",
        ["Spacing"] = "Double",
        ["FontSize"] = "Double",
        ["LineHeight"] = "Double",
        ["ItemTemplate"] = "DataTemplate",
        ["HeaderGap"] = "Double",
        ["ListStyle"] = "Style",
        ["HeaderLayoutStyle"] = "Style",
        ["TitleStyle"] = "Style",
        ["MinWidth"] = "Double",
        ["MinHeight"] = "Double",
        ["MaxWidth"] = "Double",
        ["MaxHeight"] = "Double",
        ["services:RailLayout.CardWidth"] = "Double",
        ["services:RailLayout.CardHeight"] = "Double",
    };

    [Fact]
    public void AppConstructorNeverAccessesApplicationResourcesAndPreviewRunsInOnLaunched()
    {
        // In UWP, App.InitializeComponent() does not load App.xaml; evaluating Application.Resources
        // inside App() throws E_UNEXPECTED (0x8000FFFF) before UnhandledException or OnLaunched runs.
        var appSource = File.ReadAllText(Path.Combine(XboxSrcRoot, "App.xaml.cs"));
        var ctorBody = ExtractMethodBody(appSource, "public App()");
        var onLaunchedStart = appSource.IndexOf("protected override void OnLaunched(", StringComparison.Ordinal);
        Assert.True(onLaunchedStart > 0);

        Assert.DoesNotMatch(@"\bResources\b", ctorBody);
        Assert.DoesNotContain("DebugLayoutPreview.ApplySaved", ctorBody);

        var onLaunched = appSource[onLaunchedStart..];
        var applyAt = onLaunched.IndexOf("DebugLayoutPreview.ApplySaved(() => Resources);", StringComparison.Ordinal);
        var navigateAt = onLaunched.IndexOf("frame.Navigate(typeof(MainPage)", StringComparison.Ordinal);
        Assert.True(applyAt >= 0, "OnLaunched must apply saved layout previews via a lazy Resources getter.");
        Assert.True(navigateAt > applyAt, "Layout previews must apply before the first page opens.");

        var previewSource = File.ReadAllText(Path.Combine(XboxSrcRoot, "Services", "DebugLayoutPreview.cs"));
        Assert.StartsWith("#if DEBUG_SERVER", previewSource.TrimStart());
        Assert.EndsWith("#endif", previewSource.TrimEnd());
        Assert.Matches(@"#if DEBUG_SERVER\s*(?://[^\r\n]*\s*)?DebugLayoutPreview\.ApplySaved\(\(\) => Resources\);\s*#endif", onLaunched);
        Assert.Matches(@"if \(margin != ""tvos"" && offset != ""28"" && text != ""floor"" && detailScrim != ""art"" && detailLayout != ""compact""\)\s*return;\s*try\s*\{\s*(?://[^\r\n]*\s*)*var resources = getResources\(\);", previewSource);
    }

    [Fact]
    public void PreviewPublishesASeparateDictionaryAfterBuildingItsOverrides()
    {
        var previewSource = File.ReadAllText(Path.Combine(XboxSrcRoot, "Services", "DebugLayoutPreview.cs"));
        Assert.Contains("var preview = new ResourceDictionary();", previewSource);
        Assert.DoesNotMatch(@"\bSource\s*=|MergedDictionaries\s*\[|resources\[[^\]]+\]\s*=", previewSource);
        Assert.Contains("void Override(string key, object value) => preview[key] = value;", previewSource);
        Assert.Contains("resources[styleKey] is not Style basedOn", previewSource);
        Assert.Contains("new Style(targetType) { BasedOn = basedOn }", previewSource);
        Assert.Contains("style.Setters.Add(new Setter(property, value));", previewSource);
        Assert.Contains("preview.Add(styleKey, style);", previewSource);

        const string publish = "resources.MergedDictionaries.Add(preview);";
        var publishAt = previewSource.IndexOf(publish, StringComparison.Ordinal);
        Assert.True(publishAt >= 0 && PreviewOverrideRegex.Matches(previewSource).All(match => match.Index < publishAt),
            "Every override must be ready before the preview is published.");
        Assert.Contains("Log.Info($\"Debug layout preview applied:", previewSource[publishAt..]);
    }

    [Fact]
    public void PreviewShadowsStylesWhoseEffectiveSettersUseAnOverriddenToken()
    {
        var previewSource = File.ReadAllText(Path.Combine(XboxSrcRoot, "Services", "DebugLayoutPreview.cs"));
        var overrideMatches = PreviewOverrideRegex.Matches(previewSource).Cast<Match>().ToList();
        var overriddenKeys = overrideMatches.Select(match => match.Groups["key"].Value).ToHashSet(StringComparer.Ordinal);
        var skyline = XDocument.Load(Path.Combine(XboxXamlRoot, "Themes", "Skyline.xaml"));
        var styles = skyline.Root!.Elements()
            .Where(entry => entry.Name.LocalName == "Style")
            .ToDictionary(entry => entry.Attribute(Xaml + "Key")?.Value ?? entry.Attribute("TargetType")!.Value);
        var errors = new List<string>();

        var actual = overrideMatches
            .SelectMany(match => match.Groups["style"].Captures.Select(style =>
                (Token: match.Groups["key"].Value, Style: style.Value, Target: match.Groups["target"].Value,
                    Property: match.Groups["property"].Value)))
            .ToList();
        var expected = new List<(string Token, string Style, string Target, string Property)>();
        foreach (var (styleKey, style) in styles)
        {
            var qualifiedType = style.Attribute("TargetType")!.Value;
            var targetType = qualifiedType.Split(':').Last();
            var effectiveProperties = new HashSet<string>();

            // A BasedOn style inside Skyline still inherits from the original Skyline style.
            // A more specific Setter for the same property ends that inheritance.
            for (var current = style; current is not null;)
            {
                foreach (var setter in current.Elements().Where(element => element.Name.LocalName == "Setter"))
                {
                    var property = setter.Attribute("Property")?.Value;
                    if (property is null || !effectiveProperties.Add(property))
                        continue;

                    var reference = ResourceMarkupRegex.Match(setter.Attribute("Value")?.Value ?? string.Empty);
                    var token = reference.Groups[2].Value;
                    if (!overriddenKeys.Contains(token))
                        continue;

                    var dependencyProperty = property switch
                    {
                        "services:RailLayout.ContentInset" => "RailLayout.ContentInsetProperty",
                        "Margin" => "FrameworkElement.MarginProperty",
                        "Width" => "FrameworkElement.WidthProperty",
                        "Height" => "FrameworkElement.HeightProperty",
                        "FontSize" when targetType == "Button" => "Control.FontSizeProperty",
                        "FontSize" => "TextBlock.FontSizeProperty",
                        "LineHeight" => "TextBlock.LineHeightProperty",
                        "Padding" when targetType == "ScrollViewer" => "Control.PaddingProperty",
                        "Padding" => $"{targetType}.PaddingProperty",
                        _ => throw new InvalidOperationException($"Unhandled preview setter '{property}' in {styleKey}."),
                    };
                    expected.Add((token, styleKey, targetType, dependencyProperty));
                }

                var basedOn = ResourceMarkupRegex.Match(current.Attribute("BasedOn")?.Value ?? string.Empty);
                current = styles.GetValueOrDefault(basedOn.Groups[2].Value);
            }
        }

        Assert.NotEmpty(expected);
        foreach (var missing in expected.Except(actual))
            errors.Add($"Missing preview style override: {missing}.");
        foreach (var extra in actual.Except(expected))
            errors.Add($"Unexpected preview style override: {extra}.");
        Assert.True(errors.Count == 0, string.Join(Environment.NewLine, errors));
    }

    [Fact]
    public void SkylineThemeDefinesEveryResourceBeforeUseWithNoDuplicates()
    {
        var skyline = XDocument.Load(Path.Combine(XboxXamlRoot, "Themes", "Skyline.xaml"));
        var defined = new Dictionary<string, string>(StringComparer.Ordinal);
        var errors = new List<string>();

        foreach (var entry in skyline.Root!.Elements())
        {
            var entryKey = (string?)entry.Attribute(Xaml + "Key");
            var entryType = entry.Name.LocalName;

            foreach (var element in entry.DescendantsAndSelf())
            {
                foreach (var attr in element.Attributes())
                {
                    foreach (Match match in ResourceMarkupRegex.Matches(attr.Value))
                    {
                        var kind = match.Groups[1].Value;
                        var refKey = match.Groups[2].Value;
                        if (!defined.ContainsKey(refKey))
                        {
                            errors.Add($"Skyline.xaml: {entryKey ?? entryType} ({element.Name.LocalName}.{attr.Name.LocalName}) references {{{kind} {refKey}}} before it is defined.");
                        }
                    }
                }
            }

            if (entryKey is not null)
            {
                if (!defined.TryAdd(entryKey, entryType))
                {
                    errors.Add($"Skyline.xaml: duplicate x:Key '{entryKey}' ({entryType}, previously {defined[entryKey]}).");
                }
            }
        }

        Assert.True(errors.Count == 0, string.Join(Environment.NewLine, errors));
    }

    [Fact]
    public void EveryXboxXamlFileResolvesEveryResourceReferenceWithCompatibleType()
    {
        var skylineTypes = LoadResourceTypes("Skyline.xaml");
        var appTypes = skylineTypes.Concat(LoadResourceTypes("MediaCards.xaml"))
            .ToDictionary(pair => pair.Key, pair => pair.Value, StringComparer.Ordinal);
        var xamlFiles = Directory.GetFiles(XboxXamlRoot, "*.xaml", SearchOption.AllDirectories)
            .OrderBy(path => path, StringComparer.Ordinal)
            .ToArray();
        Assert.NotEmpty(xamlFiles);

        var errors = new List<string>();
        foreach (var file in xamlFiles)
        {
            var rel = Path.GetRelativePath(XboxXamlRoot, file).Replace('\\', '/');
            var doc = XDocument.Load(file);
            var localTypes = new Dictionary<string, string>(StringComparer.Ordinal);
            // Match the merge order checked below. Neither dictionary sees its own forward references.
            var inheritedTypes = rel switch
            {
                "Themes/Skyline.xaml" => new Dictionary<string, string>(),
                "Themes/MediaCards.xaml" => skylineTypes,
                _ => appTypes,
            };

            // Walk in document order so page-local resources must also be declared before use.
            foreach (var element in doc.Root!.DescendantsAndSelf())
            {
                var tag = element.Name.LocalName;
                if (tag == "Setter")
                {
                    var prop = (string?)element.Attribute("Property") ?? string.Empty;
                    var val = (string?)element.Attribute("Value") ?? string.Empty;
                    CheckMarkupReferences(rel, tag, prop, val, inheritedTypes, localTypes, errors, isGridDefinition: false);
                }
                else
                {
                    var isGridDef = tag is "RowDefinition" or "ColumnDefinition";
                    foreach (var attr in element.Attributes())
                    {
                        CheckMarkupReferences(rel, tag, attr.Name.LocalName, attr.Value, inheritedTypes, localTypes, errors, isGridDef);
                    }
                }

                var key = (string?)element.Attribute(Xaml + "Key");
                if (key is not null)
                {
                    localTypes[key] = tag;
                }
            }
        }

        Assert.True(errors.Count == 0, string.Join(Environment.NewLine, errors));
    }

    [Fact]
    public void AppInstantiatesCompiledCardDictionaryAfterSkyline()
    {
        var app = XDocument.Load(Path.Combine(XboxXamlRoot, "App.xaml")).Root!;
        var merged = app.Descendants(app.Name.Namespace + "ResourceDictionary.MergedDictionaries").Single();
        Assert.Collection(merged.Elements(),
            skyline => Assert.Equal("ms-appx:///Themes/Skyline.xaml", (string?)skyline.Attribute("Source")),
            cards =>
            {
                Assert.Equal(XName.Get("MediaCards", "using:Bale.Xbox.Themes"), cards.Name);
                Assert.Null(cards.Attribute("Source"));
            });
        var dictionary = XDocument.Load(Path.Combine(XboxXamlRoot, "Themes", "MediaCards.xaml")).Root!;
        Assert.Equal("Bale.Xbox.Themes.MediaCards", (string?)dictionary.Attribute(Xaml + "Class"));
        var source = File.ReadAllText(Path.Combine(XboxSrcRoot, "Themes", "MediaCards.xaml.cs"));
        Assert.Contains("InitializeComponent();", ExtractMethodBody(source, "public MediaCards()"));
    }

    [Fact]
    public void DetailItemTemplatesMatchTheViewsSuppliedByDetailPage()
    {
        var detail = XDocument.Load(Path.Combine(XboxXamlRoot, "DetailPage.xaml")).Root!;
        var cards = XDocument.Load(Path.Combine(XboxXamlRoot, "Themes", "MediaCards.xaml")).Root!;
        var resources = detail.Element(detail.Name.Namespace + "Page.Resources")!.Elements()
            .Concat(cards.Elements()).ToDictionary(element => (string)element.Attribute(Xaml + "Key")!);
        var controls = detail.Descendants().Where(element => element.Attribute(Xaml + "Name") is not null)
            .ToLookup(element => (string)element.Attribute(Xaml + "Name")!);
        var sources = Directory.GetFiles(XboxSrcRoot, "DetailPage*.cs")
            .Select(File.ReadAllText).ToArray();

        // Mirror the item types at the C# ItemsSource assignments, including restored Detail entries.
        AssertTemplate(controls["EpisodeShelf"].Single(), "ItemTemplate", "EpisodeView");
        AssertSource(@"episodes\.Select\(episode => new EpisodeView\(");
        AssertSource(@"cards\.AddRange\(views\);[\s\S]+?_episodesRail\.ReplaceWindow\(cards, anchor\);");
        AssertSource(@"_episodeSeasons\[index\] = MakeEpisodeViews\(episodes\);");
        foreach (var (name, source, itemType) in new[]
        {
            ("CastSection", "CastSection", "CastView"), ("TrailersSection", "TrailersSection", "TrailerView"),
            ("DetailFacts", "DetailFacts", "DetailFactView"),
        })
        {
            AssertTemplate(controls[name].Single(), "ItemTemplate", itemType);
            AssertSource($@"\b{source}\.ItemsSource\s*=\s*[^;]+ => new {itemType}\(");
        }
        AssertTemplate(controls["SimilarSection"].Single(), "ItemTemplate", "CardView");
        AssertSource(@"\bSimilarSection\.ItemsSource = cards\.Select\(card => DetailPoster\(");
        AssertSource(@"\bCardView DetailPoster\(");

        var selector = Resolve(controls["CollectionsSection"].Single(), "ItemTemplateSelector");
        Assert.Equal("BrowseTileTemplateSelector", selector.Name.LocalName);
        AssertTemplate(selector, "MediaTemplate", "CardView");
        AssertTemplate(selector, "ExploreTemplate", "ExploreAllView");
        AssertSource(@"\bCollectionsSection\.ItemsSource = _collectionTiles;");
        AssertSource(@"\b_collectionTiles = row\.Cards\.Select\([\s\S]+?return DetailPoster\(");
        AssertSource(@"\b_collectionTiles\.Add\(new CollectionExploreAllView\(");
        var collectionViews = File.ReadAllText(Path.Combine(XboxSrcRoot, "Views", "DetailViews.cs"));
        Assert.Matches(@"class CollectionExploreAllView\s*:\s*ExploreAllView\b", collectionViews);

        var boundControls = new[] { "EpisodeShelf", "CastSection", "TrailersSection", "SimilarSection", "DetailFacts", "CollectionsSection" };
        foreach (var name in boundControls)
        {
            Assert.All(sources, text => Assert.DoesNotMatch($@"\b{name}\.(ItemTemplate|ItemTemplateSelector|ItemContainerStyle)\s*=", text));
        }

        void AssertSource(string pattern) =>
            Assert.True(sources.Any(text => Regex.IsMatch(text, pattern)), $"Detail source must match {pattern}.");

        XElement Resolve(XElement owner, string property)
        {
            var reference = ResourceMarkupRegex.Match((string?)owner.Attribute(property) ?? string.Empty);
            Assert.True(reference.Success, $"Expected {property} resource on {owner.Name.LocalName}.");
            return resources[reference.Groups[2].Value];
        }

        void AssertTemplate(XElement owner, string property, string itemType)
        {
            var template = Resolve(owner, property);
            Assert.Equal("DataTemplate", template.Name.LocalName);
            Assert.Equal($"views:{itemType}", (string?)template.Attribute(Xaml + "DataType"));
        }
    }

    [Fact]
    public void MediaGridTemplatesMatchTheViewsTheirGridsHold()
    {
        // Stage 4: every media grid gets its compiled template from SkylineMediaGridStyle, so the template's x:DataType
        // must be what MediaGrid binds (ObservableCollection<CardView>) and what Library Collections' rows bind.
        var cards = XDocument.Load(Path.Combine(XboxXamlRoot, "Themes", "MediaCards.xaml")).Root!;
        var resources = cards.Elements().Where(element => element.Attribute(Xaml + "Key") is not null)
            .ToDictionary(element => (string)element.Attribute(Xaml + "Key")!);
        string TemplateType(string styleKey)
        {
            var setter = resources[styleKey].Elements().Single(element => element.Name.LocalName == "Setter"
                && (string?)element.Attribute("Property") == "ItemTemplate");
            var key = ResourceMarkupRegex.Match((string)setter.Attribute("Value")!).Groups[2].Value;
            Assert.Equal("DataTemplate", resources[key].Name.LocalName);
            return (string)resources[key].Attribute(Xaml + "DataType")!;
        }

        Assert.Equal("views:CardView", TemplateType("SkylineMediaGridStyle"));
        Assert.Equal("{StaticResource SkylineMediaGridStyle}", (string?)resources["SkylineMediaGridRowStyle"].Attribute("BasedOn"));
        Assert.Equal("views:MediaGridSkeletonView", (string?)resources["SkylineMediaGridSkeletonTemplate"].Attribute(Xaml + "DataType"));

        var grid = File.ReadAllText(Path.Combine(XboxSrcRoot, "Services", "MediaGrid.cs"));
        Assert.Contains("public static MediaGrid Attach(GridView view, ObservableCollection<CardView> items, MediaGridSpec spec, bool routed = false)", grid);
        Assert.Contains("view.ItemsSource = items;", grid);
        Assert.Contains("if (!routed) view.PreviewKeyDown += OnPreviewKeyDown;", grid);
        var rows = File.ReadAllText(Path.Combine(XboxSrcRoot, "Views", "LibraryCollectionViews.cs"));
        Assert.Contains("public ObservableCollection<CardView> Cards { get; }", rows);
        var catalog = File.ReadAllText(Path.Combine(XboxSrcRoot, "CatalogGridPage.xaml.cs"));
        Assert.Contains("Skeleton.ItemsSource = MediaGridSkeletonView.Rows(slot, LayoutV2.Enabled ? LayoutV2.Tokens : null);", catalog);
        var skeleton = File.ReadAllText(Path.Combine(XboxSrcRoot, "Views", "MediaGridViews.cs"));
        Assert.Contains("internal static List<MediaGridSkeletonView> Rows(RailSlotLayout slot, LayoutTokens? layout = null)", skeleton);
        Assert.Matches(@"public sealed partial class MediaGridSkeletonView\b", skeleton);
    }

    [Fact]
    public void ShadowTeardownDetachesTheCompositionTreeWithoutClosingItsVisuals()
    {
        var source = File.ReadAllText(Path.Combine(XboxSrcRoot, "Services", "UiShadow.cs"));
        var release = ExtractMethodBody(source, "public UiResourceCounts Release()");
        Assert.Contains("ElementCompositionPreview.SetElementChildVisual(_host, null);", release);
        Assert.Contains("_root.Children.RemoveAll();", release);
        Assert.Contains("_layers.Clear();", release);
        Assert.Contains("_root = null;", release);
        // Closing any handed-in visual races UWP's hit-test walk. The detached DropShadow can close.
        Assert.DoesNotMatch(@"\.(Dispose|Close)\s*\(", release.Replace("shadow.Dispose();", string.Empty, StringComparison.Ordinal));
    }

    [Theory]
    [InlineData("BrowsePage", "HeaderScrim")]
    [InlineData("MainPage", "Aurora")]
    [InlineData("ChangeAccountPage", "Aurora")]
    [InlineData("ProfilesPage", "BackdropScrim")]
    public void StaticDitheredScrimsKeepTheirXamlFallback(string page, string host)
    {
        var xaml = XDocument.Load(Path.Combine(XboxXamlRoot, page + ".xaml"));
        var element = xaml.Descendants().Single(e => (string?)e.Attribute(Xaml + "Name") == host);
        Assert.Equal("Rectangle", element.Name.LocalName);
        Assert.Equal("False", (string?)element.Attribute("IsHitTestVisible"));
        Assert.True(element.Attribute("Fill") is not null
            || element.Descendants().Any(e => e.Name.LocalName == "LinearGradientBrush"));
        var source = File.ReadAllText(Path.Combine(XboxSrcRoot, page + ".xaml.cs"));
        Assert.Contains($"DitheredGradient.Attach({host});", source);
    }

    [Fact]
    public void DitheredWashParticipatesInUiResidencyAndDetachesVisualsBeforeReleasingSurfaces()
    {
        var source = File.ReadAllText(Path.Combine(XboxSrcRoot, "Services", "DitheredGradient.cs"));
        Assert.Contains("UiResidency.Register(host, this);", source);
        Assert.Contains("host.Unloaded += OnUnloaded;", source);
        var release = ExtractMethodBody(source, "public UiResourceCounts Release()");
        Assert.Contains("_pending?.Cancel();", release);
        var detachAt = release.IndexOf("ElementCompositionPreview.SetElementChildVisual(_host, null);", StringComparison.Ordinal);
        var releaseAt = release.IndexOf("Remove(_outgoing);", StringComparison.Ordinal);
        Assert.True(detachAt >= 0 && releaseAt > detachAt);
        Assert.Contains("Remove(_current);", release);
        Assert.Contains("_showFallback?.Invoke(true);", release);
        Assert.DoesNotMatch(@"(?:Visual|_root)\.(?:Dispose|Close)\(", source);
    }

    [Fact]
    public void EdgeFadeParticipatesInUiResidencyAndDetachesItsBandsBeforeClosingTheirCaptures()
    {
        var source = File.ReadAllText(Path.Combine(XboxSrcRoot, "Services", "EdgeFade.cs"));
        Assert.Contains("UiResidency.Register(host, fade);", source);
        Assert.Contains("host.Unloaded += OnUnloaded;", source);
        var release = ExtractMethodBody(source, "public UiResourceCounts Release()");
        // The clip comes off with the bands, so a released row is XAML's whole rendering again, never a clipped row.
        Assert.Contains("_clipped.Clip = null;", release);
        var detachAt = release.IndexOf("ElementCompositionPreview.SetElementChildVisual(_host, null);", StringComparison.Ordinal);
        var closeAt = release.IndexOf("surface.Dispose();", StringComparison.Ordinal);
        Assert.True(detachAt >= 0 && closeAt > detachAt);
        // Closing a handed-in visual races XAML's hit-test walk (UiShadow); only the capture surfaces close.
        Assert.DoesNotMatch(@"(?:_root|band|Visual|visual)\.(?:Dispose|Close)\(", source);
        // The clip goes on last, so a failed setup leaves the row unclipped rather than cut without its bands.
        var restore = ExtractMethodBody(source, "public UiResourceCounts Restore()");
        Assert.True(restore.IndexOf("_clipped.Clip = clip;", StringComparison.Ordinal)
            > restore.IndexOf("ElementCompositionPreview.SetElementChildVisual(_host, root);", StringComparison.Ordinal));
    }

    [Fact]
    public void DetailScrimPreviewWiresOnlyDetailHeroesAndKeepsDefaultUnchanged()
    {
        var previewSource = File.ReadAllText(Path.Combine(XboxSrcRoot, "Services", "DebugLayoutPreview.cs"));
        Assert.Contains("\"detail-scrim\" => option.Value is not (\"default\" or \"art\")", previewSource);
        Assert.Contains("values.Remove(DetailScrimKey);", previewSource);
        Assert.Contains("internal static bool UseArtDetailScrim => _activeDetailScrim == \"art\";", previewSource);

        var serverSource = File.ReadAllText(Path.Combine(XboxSrcRoot, "Services", "DebugServer.cs"));
        Assert.Contains("detail-scrim=default|art", serverSource);

        var debugScript = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "bale-debug.sh"));
        Assert.Contains("detail-scrim=(default|art)", debugScript);

        var maskedArt = File.ReadAllText(Path.Combine(XboxSrcRoot, "Services", "MaskedArt.cs"));
        Assert.Contains("if (detail && DebugLayoutPreview.UseArtDetailScrim)", maskedArt);
        Assert.Contains("GradientBitmap.Mode.RadialMask", maskedArt);

        var gradientBitmap = File.ReadAllText(Path.Combine(XboxSrcRoot, "Services", "GradientBitmap.cs"));
        Assert.Contains("enum Mode : uint { Gradient, Opaque, Mask, RadialMask }", gradientBitmap);

        // Movie/Series Detail and Request Detail share SkylineDetailArtBoxStyle; Requests hub and Person are untouched.
        foreach (var page in new[] { "DetailPage.xaml", "RequestDetailPage.xaml" })
        {
            var xaml = XDocument.Load(Path.Combine(XboxXamlRoot, page));
            var artBox = xaml.Descendants().Single(e => (string?)e.Attribute(Xaml + "Name") == "ArtBox");
            Assert.Equal("{StaticResource SkylineDetailArtBoxStyle}", (string?)artBox.Attribute("Style"));
        }

        var requestsXaml = XDocument.Load(Path.Combine(XboxXamlRoot, "RequestsPage.xaml"));
        var requestsArt = requestsXaml.Descendants().Single(e => (string?)e.Attribute(Xaml + "Name") == "ArtBox");
        Assert.Equal("{StaticResource SkylineRequestArtBoxStyle}", (string?)requestsArt.Attribute("Style"));

        var personXaml = XDocument.Load(Path.Combine(XboxXamlRoot, "PersonPage.xaml"));
        Assert.DoesNotContain(personXaml.Descendants(), e => (string?)e.Attribute(Xaml + "Name") == "ArtBox");
    }

    [Fact]
    public void CompactDetailPreviewPublishesBeforePagesAndFadesWithoutSliding()
    {
        string Source(params string[] path) => File.ReadAllText(Path.Combine([XboxSrcRoot, .. path]));
        var app = Source("App.xaml.cs");
        Assert.Contains("DebugLayoutPreview.ApplySaved(() => Resources);", ExtractMethodBody(app, "protected override void OnLaunched"));
        var preview = Source("Services", "DebugLayoutPreview.cs");
        Assert.Contains("\"detail-layout\" => option.Value is not (\"default\" or \"compact\")", preview);
        Assert.Contains("values.Remove(DetailLayoutKey);", preview);
        Assert.Contains("RailSlotTokens.AddDetailPreview(resources, preview,", preview);
        Assert.Contains("resources.MergedDictionaries.Add(preview);", preview);
        Assert.Contains("detail-layout=default|compact", Source("Services", "DebugServer.cs"));
        Assert.Contains("detail-layout=(default|compact)", File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "bale-debug.sh")));

        var frame = Source("Services", "PageFrame.xaml.cs");
        Assert.Contains("PrepareCompactHero(e);", frame);
        Assert.Contains("TimeSpan.FromMilliseconds(240)", frame);
        Assert.DoesNotContain("StartAnimation(\"Translation\"", frame);
        Assert.DoesNotContain("ChromeOverlay", frame);

        var frameXaml = XDocument.Load(Path.Combine(XboxXamlRoot, "Services", "PageFrame.xaml"));
        var host = frameXaml.Descendants().Single(element => (string?)element.Attribute(Xaml + "Name") == "HeroLayerHost");
        var layerXaml = XDocument.Load(Path.Combine(XboxXamlRoot, "Controls", "CompactHeroLayer.xaml"));
        Assert.Equal("False", (string?)layerXaml.Root!.Attribute("IsHitTestVisible"));
        Assert.Equal("FirstPresenter", (string?)host.ElementsAfterSelf().First().Attribute(Xaml + "Name"));
        var handoff = Source("Services", "PageFrame.CompactHero.cs");
        Assert.Contains("ReferenceEquals(Window.Current?.Content, this)", handoff);
        Assert.Contains("navigation.Parameter is LandingDetailEntry entry", handoff);
        Assert.Contains("HeroLayerHandoff.CanReuse(_heroLayer?.ContentId, entry.ContentId", handoff);
        Assert.Contains("returning.HasLandingPage(origin)", handoff);
        Assert.Contains("hero.ReturnToLanding();", handoff);
        Assert.Contains("if (_releaseHeroAfterFade) ReleaseCompactHero();", frame);
        Assert.Contains("_heroLayer?.Release();", handoff);
        Assert.Contains("DebugUiCounter.HeroLayerReuse", handoff);
    }

    [Fact]
    public void BothPreviewsUseTheSameTitleAndVideoDetailsControls()
    {
        XElement Find(XDocument page, string name) =>
            page.Descendants().Single(element => (string?)element.Attribute(Xaml + "Name") == name);
        string Source(params string[] path) => File.ReadAllText(Path.Combine([XboxSrcRoot, .. path]));

        var layer = XDocument.Load(Path.Combine(XboxXamlRoot, "Controls", "CompactHeroLayer.xaml"));
        Assert.Equal("TitleBlock", Find(layer, "Editorial").Name.LocalName);
        Assert.Equal("VideoDetailsStrip", Find(layer, "VideoDetails").Name.LocalName);
        Assert.Equal("Grid", Find(layer, "ArtBox").Name.LocalName);

        var hero = Source("Controls", "CompactHeroLayer.xaml.cs");
        Assert.Contains("layout.HeroTop", hero);
        Assert.Contains("Info.Spacing = layout.SectionGap;", hero);
        Assert.Contains("VideoDetails.ShowBadges(card.SpecBadges);", hero);
        Assert.Contains("VideoDetails.ShowPlayback(values);", hero);
        Assert.Contains("if (!keepLandingArt)\n            SetArtwork(", hero);
        Assert.Contains("if (_metadata == metadata) return;", hero);
        Assert.Contains("DebugUiCounter.HeroLayerRebuild", hero);
        Assert.Contains("UiResidency.RetirePage(this);", hero);
        var title = Source("Controls", "TitleBlock.xaml.cs");
        Assert.Contains("Height = layout.TitleBlockHeight;", title);
        Assert.Contains("TitleSlot.Height = layout.TitleHeight;", title);
        Assert.Contains("TitleText.LineHeight = layout.Type.TitleLine;", title);
        Assert.Contains("TitleText.MaxLines = SubtitleSlot.Visibility == Visibility.Visible ? 1 : 2;", title);
        Assert.Contains("MetadataRow.Margin = TopGap(layout.SectionGap);", title);
        Assert.Contains("Synopsis.MaxHeight = layout.SynopsisHeight;", title);
        Assert.Contains("CreditLine.Margin = TopGap(layout.Unit);", title);
        // The shared metadata line keeps the outlined rating badge and the TMDB mark (not plain "TMDB 6.5" text), with
        // dimmed dots, and only its last token trims.
        var metadata = ExtractMethodBody(title, "internal void SetMetadata(HeroMetadata? metadata)");
        Assert.Contains("MetadataLead.Children.Add(Chip(rating));", metadata);
        Assert.Contains("Add(RatingMark.Build(tmdb, DetailPreviewLayout.MetadataFontSize));", metadata);
        Assert.Contains("MetadataLead.Children.Add(Fact(\"·\", dotColor));", metadata);
        Assert.Contains("MetadataTail.Text = metadata.Trailing[^1];", metadata);
        Assert.DoesNotContain("TMDB ", metadata);
        Assert.Contains("MetadataLead.Spacing = 2 * layout.Unit;", title);
        var titleXaml = XDocument.Load(Path.Combine(XboxXamlRoot, "Controls", "TitleBlock.xaml"));
        Assert.Equal("Horizontal", (string?)Find(titleXaml, "MetadataLead").Attribute("Orientation"));
        Assert.Equal("NoWrap", (string?)Find(titleXaml, "MetadataTail").Attribute("TextWrapping"));
        Assert.Equal("CharacterEllipsis", (string?)Find(titleXaml, "MetadataTail").Attribute("TextTrimming"));
        Assert.Equal("1", (string?)Find(titleXaml, "MetadataTail").Attribute("Grid.Column"));

        var landing = Source("BrowsePage.xaml.cs");
        Assert.Contains("if (LandingHero(create: true) is { } hero)", landing);
        Assert.Contains("hero.ShowLanding(card);", landing);
        Assert.Contains("OpenLandingDetail(card.ContentId, card.Type);", landing);
        Assert.Contains("useSlotLayout: !_forYou || CompactMarquee", landing);
        Assert.Contains("RowPinOffset(index)", landing);
        var detail = Source("DetailPage.xaml.cs");
        Assert.Contains("SharedHero()?.ShowPlayback(values);", detail);
        Assert.Contains("keepLandingArt: (Frame as PageFrame)?.KeepsLandingArt(this) == true", detail);
        Assert.Contains("EpisodesSection.Margin = new Thickness(0, compact.EpisodePlacement.Gap, 0, 0);", detail);
        Assert.Contains("EpisodeRailBand.Margin = new Thickness(0, screen.HeaderGap, 0, 0);", detail);
        Assert.Contains("SupportingSections.Spacing = 0;", detail);
        // The season band heads the episode row (no "Episodes" text). An empty season keeps the band, its message inside
        // (TvItemDetailScreen.kt), so a series page's supporting rows always follow it and only a leaf page's first row
        // takes the Detail line.
        Assert.DoesNotContain("EpisodeHeading", detail);
        Assert.DoesNotContain(XDocument.Load(Path.Combine(XboxXamlRoot, "DetailPage.xaml")).Descendants(),
            element => (string?)element.Attribute(Xaml + "Name") == "EpisodeHeading");
        Assert.DoesNotContain("SeasonBand.Children.Add(NoEpisodes);", detail);
        Assert.Contains("AttachDetailRail(EpisodeShelf, FocusMap.Episodes, LayoutV2.Wide, RailSlotLayout.HomeLandscape", detail);
        Assert.Contains("AttachDetailRail(TrailersSection, TrailersZone, LayoutV2.Wide, RailSlotLayout.HomeLandscape", detail);
        var sections = Source("DetailPage.Sections.cs");
        Assert.Contains("var leaf = !UsesSeriesLayout(detail);", sections);
        Assert.Contains("var firstLeafSection = leaf;", sections);
        Assert.Contains("gap = placement.Gap;", sections);
        Assert.Contains("RailSlotLayout.HomeLandscape.CardHeight", sections);
        Assert.DoesNotContain("TitleScale", title);
    }

    [Fact]
    public void CompactCastCardsUseTheSlotWidthAndKeepOneLinePerCaption()
    {
        var detail = XDocument.Load(Path.Combine(XboxXamlRoot, "DetailPage.xaml"));
        var cast = detail.Descendants().Single(element => (string?)element.Attribute(Xaml + "Key") == "CastTemplate");
        var photo = cast.Descendants().Single(element => (string?)element.Attribute(Xaml + "Name") == "Art");
        Assert.Equal("{x:Bind CardWidth}", (string?)photo.Attribute("Width"));
        Assert.Equal("{x:Bind CardWidth}", (string?)photo.Attribute("Height"));
        var castName = cast.Descendants().Single(element => (string?)element.Attribute(Xaml + "Name") == "CastName");
        Assert.Equal("{StaticResource SkylineDetailCastCardNameStyle}", (string?)castName.Attribute("Style"));

        var tokens = File.ReadAllText(Path.Combine(XboxSrcRoot, "Services", "RailSlotTokens.cs"));
        Assert.Contains("(TextBlock.MaxLinesProperty, 1)", tokens);
        Assert.Contains("(TextBlock.TextWrappingProperty, TextWrapping.NoWrap)", tokens);
        var views = File.ReadAllText(Path.Combine(XboxSrcRoot, "Views", "DetailViews.cs"));
        Assert.Contains("Artwork.Load(member.PhotoUrl, width: (int)CardWidth, owner: owner)", views);
        var artwork = File.ReadAllText(Path.Combine(XboxSrcRoot, "Services", "Artwork.cs"));
        Assert.Contains("DecodePixelType = DecodePixelType.Logical", artwork);
    }

    [Fact]
    public void DetailArtScrimStopsPreserveTopBandArtworkAndHeroTextContrast()
    {
        var maskedArt = File.ReadAllText(Path.Combine(XboxSrcRoot, "Services", "MaskedArt.cs"));
        var ellipseMatch = Regex.Match(maskedArt,
            @"DetailArtEllipse\s*=\s*new\(new Vector2\((?<cx>[0-9.]+)f,\s*(?<cy>[0-9.]+)f\),\s*new Vector2\((?<rx>[0-9.]+)f,\s*(?<ry>[0-9.]+)f\),\s*\[(?<stops>[^\]]+)\]\);");
        Assert.True(ellipseMatch.Success, "Expected DetailArtEllipse ramp definition.");
        var bottomMatch = Regex.Match(maskedArt,
            @"DetailArtBottomFade\s*=\s*new\(Vector2\.Zero,\s*Vector2\.UnitY,\s*\[(?<stops>[^\]]+)\]\);");
        Assert.True(bottomMatch.Success, "Expected DetailArtBottomFade ramp definition.");

        static (double Offset, double Alpha)[] ParseStops(string raw)
        {
            var matches = Regex.Matches(raw, @"Alpha\((?<offset>[0-9.]+)f,\s*(?<alpha>\d+)\)");
            Assert.True(matches.Count >= 2);
            var stops = matches.Select(m => (
                Offset: double.Parse(m.Groups["offset"].Value, System.Globalization.CultureInfo.InvariantCulture),
                Alpha: int.Parse(m.Groups["alpha"].Value, System.Globalization.CultureInfo.InvariantCulture) / 255.0)).ToArray();
            for (var i = 0; i < stops.Length; i++)
            {
                Assert.InRange(stops[i].Offset, 0.0, 1.0);
                Assert.InRange(stops[i].Alpha, 0.0, 1.0);
                if (i > 0) Assert.True(stops[i].Offset > stops[i - 1].Offset);
            }
            return stops;
        }

        static double Sample((double Offset, double Alpha)[] stops, double t)
        {
            if (t <= stops[0].Offset) return stops[0].Alpha;
            for (var i = 1; i < stops.Length; i++)
            {
                if (t <= stops[i].Offset)
                {
                    var frac = (t - stops[i - 1].Offset) / (stops[i].Offset - stops[i - 1].Offset);
                    return stops[i - 1].Alpha + frac * (stops[i].Alpha - stops[i - 1].Alpha);
                }
            }
            return stops[^1].Alpha;
        }

        var cx = double.Parse(ellipseMatch.Groups["cx"].Value, System.Globalization.CultureInfo.InvariantCulture);
        var cy = double.Parse(ellipseMatch.Groups["cy"].Value, System.Globalization.CultureInfo.InvariantCulture);
        var rx = double.Parse(ellipseMatch.Groups["rx"].Value, System.Globalization.CultureInfo.InvariantCulture);
        var ry = double.Parse(ellipseMatch.Groups["ry"].Value, System.Globalization.CultureInfo.InvariantCulture);
        var ellipseStops = ParseStops(ellipseMatch.Groups["stops"].Value);
        var bottomStops = ParseStops(bottomMatch.Groups["stops"].Value);

        double MaskAlpha(double x, double y)
        {
            var u = x / 960.0;
            var v = y / 540.0;
            var t = Math.Sqrt(Math.Pow((u - cx) / rx, 2) + Math.Pow((v - cy) / ry, 2));
            return Sample(ellipseStops, t) * Sample(bottomStops, v);
        }

        // Top band and upper-right show artwork instead of a dark top-left slab.
        Assert.True(MaskAlpha(48, 24) >= 0.70, $"Top-left band alpha {MaskAlpha(48, 24):F2}");
        Assert.True(MaskAlpha(300, 24) >= 0.70, $"Top-mid band alpha {MaskAlpha(300, 24):F2}");
        Assert.True(MaskAlpha(760, 24) >= 0.95, $"Top-right band alpha {MaskAlpha(760, 24):F2}");
        Assert.True(MaskAlpha(760, 140) >= 0.85, $"Upper-right artwork alpha {MaskAlpha(760, 140):F2}");

        // Hero text block stays dark enough for readable text even over a bright sky.
        Assert.True(MaskAlpha(48, 64) <= 0.45, $"Movie title top alpha {MaskAlpha(48, 64):F2}");
        Assert.True(MaskAlpha(250, 110) <= 0.15, $"Movie title mid alpha {MaskAlpha(250, 110):F2}");
        Assert.True(MaskAlpha(48, 154) <= 0.10, $"Metadata left alpha {MaskAlpha(48, 154):F2}");
        Assert.True(MaskAlpha(580, 195) <= 0.20, $"Synopsis right alpha {MaskAlpha(580, 195):F2}");
        Assert.True(MaskAlpha(500, 242) <= 0.10, $"Credit line right alpha {MaskAlpha(500, 242):F2}");
        Assert.True(MaskAlpha(540, 264) <= 0.15, $"Playback row right alpha {MaskAlpha(540, 264):F2}");
        Assert.True(MaskAlpha(500, 305) <= 0.10, $"Actions row alpha {MaskAlpha(500, 305):F2}");

        // Bottom fade finishes before the rails start.
        Assert.Equal(0.0, MaskAlpha(48, 345), precision: 4);
    }

    [Fact]
    public void CSharpResourceCastsAndLayoutPreviewOverridesMatchSkylineResourceTypes()
    {
        var skylineTypes = LoadResourceTypes("Skyline.xaml");
        var csFiles = Directory.GetFiles(XboxSrcRoot, "*.cs", SearchOption.AllDirectories)
            .OrderBy(path => path, StringComparer.Ordinal)
            .ToArray();
        Assert.NotEmpty(csFiles);

        var errors = new List<string>();
        foreach (var file in csFiles)
        {
            var rel = Path.GetRelativePath(XboxSrcRoot, file).Replace('\\', '/');
            var text = File.ReadAllText(file);

            foreach (Match match in CSharpResourceCastRegex.Matches(text))
            {
                var castType = match.Groups["type"].Value.Split('.').Last();
                var key = match.Groups["key"].Value;
                if (!skylineTypes.TryGetValue(key, out var xamlType))
                {
                    errors.Add($"{rel}: Resources[\"{key}\"] not found in Themes/Skyline.xaml.");
                    continue;
                }

                if (!IsCompatibleCSharpCast(castType, xamlType))
                {
                    errors.Add($"{rel}: ({castType})Resources[\"{key}\"] does not match Skyline.xaml type {xamlType}.");
                }
            }
        }

        var previewSource = File.ReadAllText(Path.Combine(XboxSrcRoot, "Services", "DebugLayoutPreview.cs"));
        var overrideMatches = PreviewOverrideRegex.Matches(previewSource);
        Assert.NotEmpty(overrideMatches);
        foreach (Match match in overrideMatches)
        {
            var key = match.Groups["key"].Value;
            var expr = match.Groups["expr"].Value.Trim();
            if (!skylineTypes.TryGetValue(key, out var xamlType))
            {
                errors.Add($"DebugLayoutPreview.cs: Override(\"{key}\", ...) does not match any key in Themes/Skyline.xaml.");
                continue;
            }

            var expected = expr.StartsWith("new Thickness(", StringComparison.Ordinal) ? "Thickness" : "Double";
            if (!string.Equals(xamlType, expected, StringComparison.Ordinal))
            {
                errors.Add($"DebugLayoutPreview.cs: Override(\"{key}\", {expr}) writes {expected} but Skyline.xaml defines {xamlType}.");
            }
        }

        Assert.True(errors.Count == 0, string.Join(Environment.NewLine, errors));
    }

    private static Dictionary<string, string> LoadResourceTypes(string theme) =>
        XDocument.Load(Path.Combine(XboxXamlRoot, "Themes", theme)).Root!.Elements()
            .Where(entry => entry.Attribute(Xaml + "Key") is not null)
            .ToDictionary(entry => (string)entry.Attribute(Xaml + "Key")!, entry => entry.Name.LocalName, StringComparer.Ordinal);

    private static void CheckMarkupReferences(
        string rel,
        string elementTag,
        string propertyName,
        string value,
        IReadOnlyDictionary<string, string> skylineTypes,
        IReadOnlyDictionary<string, string> localTypes,
        List<string> errors,
        bool isGridDefinition)
    {
        foreach (Match match in ResourceMarkupRegex.Matches(value))
        {
            var kind = match.Groups[1].Value;
            var key = match.Groups[2].Value;
            if (!localTypes.TryGetValue(key, out var resourceType) && !skylineTypes.TryGetValue(key, out resourceType))
            {
                errors.Add($"{rel}: {elementTag}.{propertyName} references missing {{{kind} {key}}}.");
                continue;
            }

            string? expectedType = null;
            if (propertyName is "Width" or "Height")
            {
                expectedType = isGridDefinition ? "GridLength" : "Double";
            }
            else
            {
                PropertyExpectedType.TryGetValue(propertyName, out expectedType);
            }

            if (expectedType is not null && !string.Equals(resourceType, expectedType, StringComparison.Ordinal))
            {
                errors.Add($"{rel}: {elementTag}.{propertyName} expects {expectedType} but {{{kind} {key}}} is {resourceType}.");
            }
        }
    }

    private static string ExtractMethodBody(string source, string signature)
    {
        var start = source.IndexOf(signature, StringComparison.Ordinal);
        Assert.True(start >= 0, signature);
        var openBrace = source.IndexOf('{', start + signature.Length);
        Assert.True(openBrace > start);
        var depth = 0;
        for (var i = openBrace; i < source.Length; i++)
        {
            if (source[i] == '{') depth++;
            else if (source[i] == '}' && --depth == 0)
                return source[openBrace..(i + 1)];
        }

        throw new InvalidOperationException($"Unclosed method body for {signature}");
    }

    private static bool IsCompatibleCSharpCast(string castType, string xamlType) => castType switch
    {
        "Brush" => xamlType is "SolidColorBrush" or "LinearGradientBrush" or "ImageBrush" or "AcrylicBrush",
        "double" => xamlType == "Double",
        _ => string.Equals(castType, xamlType, StringComparison.Ordinal),
    };
}
