using MassTransit;

namespace Beta;

public class HullBase
{
    protected IBus engine { get; }
}

public class VesselBase : HullBase
{
    protected ISendEndpointProvider dock;
}
