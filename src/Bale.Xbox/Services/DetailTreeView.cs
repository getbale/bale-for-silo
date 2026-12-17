using Bale.Core.Browse;

namespace Bale.Xbox.Services;

/// <summary>RT-3: restore card rails from identities and hints. The page and season chips retain their own offsets.</summary>
internal sealed record DetailTreeView(double VerticalOffset, double SeasonOffset, FocusMemory Cards);
