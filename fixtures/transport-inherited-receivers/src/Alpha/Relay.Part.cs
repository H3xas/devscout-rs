using MassTransit;

namespace Alpha;

public partial class Relay
{
    private ISendEndpointProvider depot;

    internal IBus conveyor { get; set; }

    private ISendEndpointProvider shuttle;

    private IBusFactoryConfigurator frame;
}
