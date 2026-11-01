using System;

namespace Refusals;

public class StoppedBase
{
    protected MassTransit.ISendEndpointProvider deeper;
}

public class StoppedMid : StoppedBase
{
    protected string deeper;
}

public class Stopped : StoppedMid
{
    public void Post()
    {
        deeper.GetSendEndpoint(new Uri("queue:refused-stopped"));
    }
}
