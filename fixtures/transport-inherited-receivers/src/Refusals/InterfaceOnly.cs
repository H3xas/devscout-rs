using System;
using MassTransit;

namespace Refusals;

public interface IFeed
{
    ISendEndpointProvider port { get; }
}

public class Impl : IFeed
{
    public void Post()
    {
        port.GetSendEndpoint(new Uri("queue:refused-interface"));
    }
}
