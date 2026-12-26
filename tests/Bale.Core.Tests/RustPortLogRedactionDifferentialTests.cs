using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using Bale.Core.Native;
using Bale.Core.Tests.Reference;
using Bale.Core.Text;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing the Rust-backed log masking (slice 27, docs/rust-port.md) against the .NET regular
/// expressions in <c>Reference/</c>, and what a line becomes when the native library can't mask it.
/// </summary>
public unsafe class RustPortLogRedactionDifferentialTests
{
    private const int Rounds = 12_000;

    // Characters where .NET's classes, \b or IgnoreCase might differ from ASCII, and lone surrogates.
    private static readonly string[] Odd =
    [
        "\u212A", "\u0130", "\u0131", "\u017F", "\u00E9", "\u0301", "\u200C", "\u200D", "\u203F", "\u00A0", "\u0085", "\u2028", "\u3000",
        "\u180E", "\u200B", "\u0663", "\uFF11", "\u00B2", "\u2167", "\uD800", "\uDC00", "\U0001F600", "\U0001D7CE", "\0", "\n", "\t",
    ];

    private static readonly string[] Common =
        ["a", "x", "Z", "7", "_", "-", ".", ",", ";", ":", "=", "&", "?", "/", "\"", "'", "<", ">", "(", ")", "[", "]", "+", "~", "%", " ", "  ", "[redacted]"];

    /// <summary>One regular expression each: its own fragments, in its own order most of the time.</summary>
    public static readonly TheoryData<string, string[]> Patterns = new()
    {
        { "parameter", ["token", "=", "fake1", "&", "access_token", "=", "ST", "st", "sig", "signature", "api_key", "apikey", "password", "secret", "to\u212Aen", "api_\u212Aey", "tokens", "best", "key=GamepadB"] },
        { "segment", ["/st/", "fake1", "/", "/st/fake1/master.m3u8", "st/", "/st", "/st/st/", "/ST/", "s1", "?st=a", ")", ";", "/s\u017F/", "\u00A0", "//st//"] },
        { "json", ["\"", "token", "\"", ":", "\"", "fake1", "\"", " : ", "\"refresh_token\"", "\"password\":", "\"secret\" :", "\"\"", "\"passwords\"", "to\u212Aen", "a\"b"] },
        { "authorization", ["authorization", ": ", "Bearer", " ", "fake1", "Proxy-Authorization", "=", ":", " = ", "Basic ", "authorization: Bearer fake1", "AUTHORIZATION:", "\u212A", ", ", "'"] },
        { "bearer", ["bearer", " ", "fake.1", "==", "Bearer ", "BEARER  ", "forbearer ", "bearer [redacted]", "[REDACTED]", "\u212A", "a=b", "=", "\u200D", "\u00E9"] },
        { "url", ["http", "://", "host.invalid", "https://a.invalid/x?y", "ms-appx:///A", "1http://", "+a", "://", "a://b://c", ":/", "\u00E9http://x", "_a://b", "-", ")"] },
        { "query", ["/", "a", "?", "b=c", "/api/x?st=fake1&b=2", "??", "/?", "a?b", "? No.", "/a b?c", "/a]?b)?c", "<", "/x?y/z?w q"] },
        { "ipv4", ["1", ".", "249", ".", "250", ".", "255", ".", "256", "0", "00", "01", "10", "99", "100", "199", "200", "0.1.812.0", " 192.0.2.20 ", " 198.51.100.7,", " 250.0.2.", "(249.1.99.255)", "\u0663", "1\u0663", "25\u0663"] },
        { "port", ["host", ".", "invalid", ":", "80", "silo.invalid:443", "65535", "123456", "-", "..", "\u0663", "x", "[redacted]:8096", "a.b:3-c.d:5", "1.2:3", "_"] },
    };

    private static string Line(Random random, string[] fragments, int most)
    {
        var text = new StringBuilder();
        for (int count = random.Next(1, most), at = random.Next(fragments.Length); count > 0; count--)
        {
            switch (random.Next(10))
            {
                case < 5: text.Append(fragments[at++ % fragments.Length]); break;
                case < 8: text.Append(fragments[at = random.Next(fragments.Length)]); break;
                case 8: text.Append(Common[random.Next(Common.Length)]); break;
                default: text.Append(random.Next(3) == 0 ? Odd[random.Next(Odd.Length)] : " "); break;
            }
        }
        return text.ToString();
    }

    private static void Same(string line)
    {
        Compare(ReferenceLogRedaction.MaskCredentials(line), LogRedaction.MaskCredentials(line), line);
        Compare(ReferenceLogRedaction.ForProduction(line), LogRedaction.ForProduction(line), line);
    }

    // Ordinal, and with the odd characters escaped in the message.
    private static void Compare(string expected, string actual, string line)
    {
        if (string.Equals(expected, actual, StringComparison.Ordinal)) return;
        Assert.Fail($"{Escape(line)}\nexpected {Escape(expected)}\nactual   {Escape(actual)}");
    }

    private static string Escape(string text) =>
        string.Concat(text.Select(c => c is >= ' ' and <= '~' ? c.ToString() : $"\\u{(int)c:X4}"));

    [Theory]
    [MemberData(nameof(Patterns))]
    public void EachPatternMatchesDotNetsRegex(string name, string[] fragments)
    {
        var random = new Random(name.Length * 27);
        var changed = 0;
        for (var round = 0; round < Rounds; round++)
        {
            var line = Line(random, fragments, 14);
            Same(line);
            if (ReferenceLogRedaction.ForProduction(line) != line) changed++;
        }
        Assert.InRange(changed, Rounds / 20, Rounds - Rounds / 20); // the generator hits and misses
    }

    [Fact]
    public void MixedLinesMatchDotNetsRegex()
    {
        var random = new Random(27);
        var fragments = Patterns.SelectMany(row => (string[])row[1]!).Concat(Common).ToArray();
        for (var round = 0; round < Rounds * 2; round++) Same(Line(random, fragments, 30));
        for (var round = 0; round < 20; round++) Same(Line(random, fragments, 8000));
    }

    [Fact]
    public void EveryUtf16UnitIsClassedAsDotNetDoes()
    {
        // Each unit where it decides a match: in and beside names, values, white space, digits and word boundaries.
        for (int unit = 0; unit <= char.MaxValue; unit++)
        {
            var c = (char)unit;
            Same($"{c}st=a{c}b \"{c}token\"{c}:\"x\" to{c}en=1 authorization:{c}Ab{c}c {c}bearer{c}a{c}=");
            Same($"{c}http://a{c}b /a{c}?b{c} {c}1.2.3.{c} {c}1.2.3.1{c} {c}a.b:{c} {c}a.b:1{c} a.b{c}c:1");
        }
    }

    [Fact]
    public void VeryLongLinesMatch()
    {
        foreach (var unit in new[] { "token", "\"token\" ", "authorization", "authorization ", "bearer ", "a://", "/?", "1.", "1.1.1.1 ", "a.", "a.b:1 ", "st=1 ", "/st", "/st/a", "\"", " " })
            Same(string.Concat(Enumerable.Repeat(unit, 20_000 / unit.Length)));
    }

    [Fact]
    public void ALineWithNothingToMaskStaysTheSameInstance()
    {
        var called = false;
        BaleCoreLogRedaction.NativeMask mask = (_, _, _, _) => { called = true; return -1; };
        var plain = new string("tokens are fine, really");
        Assert.Same(plain, LogRedaction.MaskCredentials(plain, mask));
        Assert.Same(plain, LogRedaction.ForProduction(plain, mask));
        Assert.Same(string.Empty, LogRedaction.ForProduction(string.Empty, mask));
        Assert.Null(LogRedaction.MaskCredentials(null!, mask));
        Assert.False(called);
        // Asked, and answered that nothing matched.
        var near = new string("key=GamepadB at 12:30:45.");
        Assert.Same(near, LogRedaction.MaskCredentials(near));
        Assert.Same(near, LogRedaction.ForProduction(near));
    }

    [DllImport("bale_core_not_installed", ExactSpelling = true)]
    private static extern int bale_core_log_mask_credentials(char* text, nuint length, char* output, nuint capacity);

    [DllImport("bale_native", ExactSpelling = true)]
    private static extern int bale_core_log_no_such_export(char* text, nuint length, char* output, nuint capacity);

    /// <summary>The ways the native call can fail, and what the log then says about it.</summary>
    private static readonly (string Failure, BaleCoreLogRedaction.NativeMask Mask)[] Failures =
    [
        ("DllNotFoundException 0x80131524", bale_core_log_mask_credentials),
        ("EntryPointNotFoundException 0x80131523", bale_core_log_no_such_export),
        ("InvalidOperationException 0x80131509", (_, _, _, _) => throw new InvalidOperationException("st=fake1")),
        ("BaleCoreException 0x80131500", (_, _, _, _) => -1),
        ("BaleCoreException 0x80131500", (_, _, _, _) => int.MinValue),
        // Too long for the buffer, then a different answer.
        ("BaleCoreException 0x80131500", (_, _, _, capacity) => (int)capacity + 1),
    ];

    [Fact]
    public void ALineThatCannotBeMaskedIsWithheld()
    {
        foreach (var (failure, mask) in Failures)
        {
            foreach (var line in new[] { "stream?st=fake1", "authorization: Bearer fake1 \"" + new string('x', 5000) })
            {
                var withheld = $"[line withheld: log masking unavailable] {failure}";
                Assert.Equal(withheld, LogRedaction.MaskCredentials(line, mask));
                Assert.Equal(withheld, LogRedaction.ForProduction(line, mask));
            }
        }
    }
}
