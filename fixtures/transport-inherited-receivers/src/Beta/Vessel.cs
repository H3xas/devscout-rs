using System;

namespace Beta;

public class Vessel : VesselBase
{
    public void PostBare()
    {
        dock.GetSendEndpoint(new Uri("queue:vessel-bare"));
    }

    public void PostQualified()
    {
        base.dock.GetSendEndpoint(new Uri("queue:vessel-base"));
    }

    public void PostEngine()
    {
        engine.GetSendEndpoint(new Uri("queue:vessel-engine"));
    }
}
