using System;

namespace Beta;

public class DockedBase
{
    protected MassTransit.ISendEndpointProvider hold;
}

public class Docked : DockedBase
{
    public void Post()
    {
        hold.GetSendEndpoint(new Uri("queue:vessel-docked"));
    }
}
