using System;
using MassTransit;

namespace BaseList;

public class LedgerTwin
{
    protected ISendEndpointProvider berth;

    public void Post()
    {
        berth.GetSendEndpoint(new Uri("queue:type-scope-base-list"));
    }
}
