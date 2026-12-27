using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Core.Browse;

public sealed partial class GridFeed
{
    /// <summary>
    /// TvItemDetailViewModel.openPerson: the id of a cast credit's person. An older credit has none and finds it by the
    /// name; null when that finds nobody, or fails for anything but a rejected login.
    /// </summary>
    public async Task<string?> ResolvePersonAsync(CastMember member, CancellationToken cancellationToken = default)
    {
        if (!string.IsNullOrWhiteSpace(member.PersonId)) return member.PersonId;
        cancellationToken.ThrowIfCancellationRequested();
        return (await _native.CallAsync("people.resolve", BaleCoreApiJson.Default.ResolvedPerson, cancellationToken,
            json => json.WriteString("name", member.Name)).ConfigureAwait(false)).Id;
    }
}
