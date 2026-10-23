using System;
using Alpha;
using MassTransit;

namespace Twins;

public class RelayTwins
{
    private ISendEndpointProvider depot;

    internal IBus conveyor { get; set; }

    private ISendEndpointProvider shuttle;

    private IBusFactoryConfigurator spare;

    public void Post()
    {
        depot.GetSendEndpoint(new Uri("queue:relay-bare"));
        this.conveyor.GetSendEndpoint(new Uri("queue:relay-property"));
        shuttle.GetSendEndpoint(new Uri("queue:relay-nested"));
    }

    public void Describe()
    {
        spare.Message<Order>(x => x.SetEntityName("orders-lambda"));
    }
}
