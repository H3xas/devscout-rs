using System;
using MassTransit;

namespace Refusals;

public class CycleA : CycleB
{
    public void Post()
    {
        loop.GetSendEndpoint(new Uri("queue:refused-cycle"));
    }
}

public class CycleB : CycleA
{
}
