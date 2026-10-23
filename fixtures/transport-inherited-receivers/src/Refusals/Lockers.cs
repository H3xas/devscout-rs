using System;

namespace Refusals;

public class Lockers : DepotCarrier<MassTransit.ISendEndpointProvider>
{
    public void Post()
    {
        locker.GetSendEndpoint(new Uri("queue:refused-parameter"));
    }
}
