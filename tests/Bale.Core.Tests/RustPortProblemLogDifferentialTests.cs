using Bale.Core.Api.Models;
using Bale.Core.Playback;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing the Rust-backed playback problem log (slice 27, docs/rust-port.md) against the C# original
/// in <c>Reference/</c>.
/// </summary>
public class RustPortProblemLogDifferentialTests
{
    private const string Prefix = "https://siloserver.org/docs/api/v2/problems/";
    private static readonly KeyValuePair<string, string>[] Titles = [.. ReferencePlaybackProblemLog.Titles];
    private static readonly string[] Fields = [.. ReferencePlaybackProblemLog.BodyFields];
    private static readonly string[] Codes =
        ["required", "out_of_range", "invalid_type", "invalid_enum", "unknown_field", "unknown_parameter", "invalid", "malformed_json"];
    private static readonly string?[] Odd = [null, "", "?", "fake1", "body", "Body", "body.", "body..", "body[0]", "conflict ", "\uD800", "İ", "\0"];
    private static readonly int[] Statuses = [int.MinValue, -1, 0, 99, 100, 404, 599, 600, int.MaxValue];

    private static void Same(Problem problem) =>
        Assert.Equal(ReferencePlaybackProblemLog.Describe(problem), PlaybackProblemLog.Describe(problem));

    [Fact]
    public void EveryTableEntryMatches()
    {
        foreach (var (code, title) in Titles) Same(new() { Type = Prefix + code, Title = title, Status = 400 });
        foreach (var field in Fields) Same(new() { Errors = [new() { Location = $"body.{field}", Code = "invalid" }] });
        foreach (var code in Codes) Same(new() { Errors = [new() { Location = "body", Code = code }] });
    }

    [Fact]
    public void RandomProblemsMatchReference()
    {
        var random = new Random(27);
        T Pick<T>(IReadOnlyList<T> values) => values[random.Next(values.Count)];
        for (var round = 0; round < 8000; round++)
        {
            var known = Pick(Titles);
            Same(new()
            {
                Type = random.Next(8) switch
                {
                    0 => Pick(Odd), 1 => known.Key, 2 => Prefix + Pick(Odd), 3 => Prefix.ToUpperInvariant() + known.Key, _ => Prefix + known.Key,
                },
                Title = random.Next(4) switch { 0 => Pick(Odd), 1 => Pick(Titles).Value, _ => known.Value },
                ResponseStatusCode = Pick(Statuses),
                Status = random.Next(6) switch { 0 => null, 1 => long.MaxValue, _ => Pick(Statuses) },
                Errors = random.Next(6) == 0 ? null : Enumerable.Range(0, random.Next(14)).Select(_ => new ProblemError
                {
                    Location = random.Next(6) switch
                    {
                        0 => Pick(Odd), 1 => "body." + Pick(Odd), 2 => $"body.{Pick(Fields)}.x[1]", 3 => $"body.{Pick(Fields)}[0].x",
                        4 => "query." + Pick(Fields), _ => "body." + Pick(Fields.AsSpan(0, 3).ToArray()),
                    },
                    Code = random.Next(4) == 0 ? Pick(Odd) : Pick(Codes),
                }).ToList(),
            });
        }
    }
}
