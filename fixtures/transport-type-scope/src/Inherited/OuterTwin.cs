using System;
using MassTransit;

namespace Inherited;

public class OuterTwin
{
    public class InnerTwin
    {
        protected ISendEndpointProvider berth;

        public void Post()
        {
            berth.GetSendEndpoint(new Uri("queue:type-scope-enclosing"));
        }
    }
}
