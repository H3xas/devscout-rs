using System;
using MassTransit;

namespace Nested;

public class PlainCall : PlainDepot
{
    public void Post()
    {
        berth.GetSendEndpoint(new Uri("queue:type-scope-plain-lookalike"));
    }
}
