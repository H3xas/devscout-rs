using System;
using MassTransit;

namespace Inherited;

public class Walked : Root
{
    protected ISendEndpointProvider berth;

    public void Post()
    {
        berth.GetSendEndpoint(new Uri("queue:type-scope-walked"));
    }
}
