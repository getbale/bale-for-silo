namespace Bale.Core.Detail;

/// <summary>
/// Reads the title of a card that has held focus for a moment, so that its page opens with the data already here
/// (behavior-spec TM-5, PM-Grid-4). Focus that moves on sooner reads nothing. One per page, on the page's thread.
/// </summary>
/// <param name="read">Reads the title of the card at this place, if it has one; asked only after the wait.</param>
public sealed class TitleReadAhead(Action<int> read, TimeProvider? time = null)
{
    /// <summary>TM-5: how long a card holds focus before its title is read.</summary>
    public static TimeSpan Rest { get; } = TimeSpan.FromMilliseconds(150);

    private readonly TimeProvider _time = time ?? TimeProvider.System;
    private int _move;

    /// <summary>Focus is on the card at this place now; below 0: on none, or the page is left.</summary>
    public void Focus(int card) => _ = RestAsync(card);

    internal async Task RestAsync(int card)
    {
        var move = ++_move;
        if (card < 0) return;
        await Task.Delay(Rest, _time);
        if (move == _move) read(card);
    }
}
