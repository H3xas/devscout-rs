using System;

namespace Inherited;

public class HostCall : Host
{
    public void Post()
    {
        berth.GetSendEndpoint(new Uri("queue:type-scope-inherited"));
    }
}
