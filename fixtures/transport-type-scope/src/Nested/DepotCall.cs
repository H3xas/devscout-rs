using System;
using MassTransit;

namespace Nested;

public class DepotCall : Depot
{
    public void Post()
    {
        berth.GetSendEndpoint(new Uri("queue:type-scope-nested-lookalike"));
    }
}
