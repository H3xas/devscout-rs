using System;
using MassTransit;

namespace Inherited;

public class Outer : Root
{
    public class Inner
    {
        protected ISendEndpointProvider berth;

        public void Post()
        {
            berth.GetSendEndpoint(new Uri("queue:type-scope-enclosing"));
        }
    }
}
