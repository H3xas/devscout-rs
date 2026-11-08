using MassTransit;

namespace Beta;

public class Carrier<TMessage>
{
    protected ISendEndpointProvider bay;
}
