using System;
using MassTransit;

namespace Refusals;

public class SplitCrane
{
    protected ISendEndpointProvider winch;
}

public class SplitHoist
{
}

public partial class SplitHull : SplitCrane
{
}

public partial class SplitHull : SplitHoist
{
}

public partial class SplitDeck : SplitHull
{
    public void Post()
    {
        winch.GetSendEndpoint(new Uri("queue:refused-chain"));
    }
}
