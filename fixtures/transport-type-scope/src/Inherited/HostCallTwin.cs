using System;

namespace Inherited;

public class HostCallTwin : HostTwin
{
    public void Post()
    {
        berth.GetSendEndpoint(new Uri("queue:type-scope-inherited"));
    }
}
