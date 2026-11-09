using System;

namespace Beta;

public class Docked : DockedBase
{
    public void Post()
    {
        hold.GetSendEndpoint(new Uri("queue:vessel-docked"));
    }
}
