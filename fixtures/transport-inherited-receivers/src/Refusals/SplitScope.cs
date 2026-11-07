using System;
using MassTransit;

namespace Refusals;

public class SplitBeacon
{
    protected ISendEndpointProvider lantern;
}

public class SplitWatchtower
{
    internal class SplitLantern
    {
    }

    internal partial class SplitGuard : SplitBeacon
    {
        public void Post()
        {
            lantern.GetSendEndpoint(new Uri("queue:refused-scope"));
        }
    }

    internal partial class SplitGuard : SplitLantern
    {
    }
}
