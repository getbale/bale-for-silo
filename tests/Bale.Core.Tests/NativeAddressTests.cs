using Bale.Core.Connection;

namespace Bale.Core.Tests;

public sealed class NativeAddressTests
{
    [Theory]
    [InlineData("https://silo.example/a%20b/c?sig=A%2BB%3D&x=%C3%BC", "https://silo.example/a%20b/c?sig=A%2BB%3D&x=%C3%BC")]
    [InlineData("http://192.168.1.20:8096/", "http://192.168.1.20:8096/")]
    [InlineData("http://[2001:db8::1]:8096/x", "http://[2001:db8::1]:8096/x")]
    [InlineData("https://filme.müller.example", "https://filme.xn--mller-kva.example/")]
    [InlineData("https://Filme.MÜLLER.example:8443/a%20b?sig=A%2BB%3D&host=müller", "https://filme.xn--mller-kva.example:8443/a%20b?sig=A%2BB%3D&host=m%C3%BCller")]
    [InlineData("http://映画.example/片.webp", "http://xn--liv394a.example/%E7%89%87.webp")]
    public void OnlyAHostOutsideAsciiChanges(string address, string expected) =>
        Assert.Equal(expected, NativeAddress.Of(new Uri(address)));

    [Theory]
    [InlineData("https://filme.müller.example", "https://filme.xn--mller-kva.example")]
    [InlineData("https://filme.müller.example:8443/mein server/ü/", "https://filme.xn--mller-kva.example:8443/mein%20server/%C3%BC")]
    [InlineData("http://192.168.1.20:8096/", "http://192.168.1.20:8096")]
    public void AServersAddressHasNoSlashAtItsEnd(string address, string expected) =>
        Assert.Equal(expected, NativeAddress.OfServer(ServerAddress.ToBaseUrl(new Uri(address))));
}
