using System;
using MassTransit;

namespace BaseList;

public class HolderFlat
{
    protected ISendEndpointProvider berth;
}

public class HolderTwin
{
    public class Inner : HolderFlat
    {
        public void Post()
        {
            berth.GetSendEndpoint(new Uri("queue:type-scope-holder"));
        }
    }
}
