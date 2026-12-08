using System.Text.RegularExpressions;
using System.Xml.Linq;

namespace Bale.Core.Tests;

public sealed class XamlMotionTests
{
    private const string LayoutProperty = @"(?:\b(?:Width|Height|Margin|FontSize)\b|\bCanvas\.(?:Left|Top)\b)";
    private static readonly Regex Dependent = new(@"\bEnableDependentAnimation\b|\bdependent\s*:\s*true\b");
    private static readonly Regex StoryboardSetter = new(
        @"\bStoryboard\s*\.\s*SetTargetProperty\s*\([^;]*?,\s*(?:\w+\s*:\s*)?" +
        @"(?:""[^""]*" + LayoutProperty + @"[^""]*""|nameof\([^)]*" + LayoutProperty + @"[^)]*\))");

    [Fact]
    public void XboxStoryboardsNeverAnimateLayout()
    {
        var errors = new List<string>();
        var sourceRoot = Path.Combine(AppContext.BaseDirectory, "xbox-src");
        var source = Directory.GetFiles(sourceRoot, "*.cs", SearchOption.AllDirectories);
        Assert.NotEmpty(source);
        foreach (var file in source)
        {
            var code = File.ReadAllText(file);
            foreach (var expression in new[] { Dependent, StoryboardSetter })
                foreach (Match match in expression.Matches(code))
                    errors.Add($"{Path.GetRelativePath(sourceRoot, file)}: {match.Value}");
        }

        var xamlRoot = Path.Combine(AppContext.BaseDirectory, "xbox-xaml");
        var xaml = Directory.GetFiles(xamlRoot, "*.xaml", SearchOption.AllDirectories);
        Assert.NotEmpty(xaml);
        foreach (var file in xaml)
        {
            foreach (var element in XDocument.Load(file).Descendants())
            {
                foreach (var attribute in element.Attributes())
                {
                    if (attribute.Name.LocalName == "EnableDependentAnimation" ||
                        (attribute.Name.LocalName == "Storyboard.TargetProperty" && Regex.IsMatch(attribute.Value, LayoutProperty)))
                        errors.Add($"{Path.GetRelativePath(xamlRoot, file)}: {attribute}");
                }
                if (element.Name.LocalName.EndsWith(".EnableDependentAnimation", StringComparison.Ordinal) ||
                    (element.Name.LocalName == "Storyboard.TargetProperty" && Regex.IsMatch(element.Value, LayoutProperty)))
                    errors.Add($"{Path.GetRelativePath(xamlRoot, file)}: {element}");
            }
        }

        Assert.True(errors.Count == 0, string.Join(Environment.NewLine, errors));
    }
}
