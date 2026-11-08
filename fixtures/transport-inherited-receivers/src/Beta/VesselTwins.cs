using System;
using MassTransit;

namespace Beta;

public class VesselTwins
{
    protected ISendEndpointProvider dock;

    protected IBus engine { get; }

    protected ISendEndpointProvider bay;

    protected ISendEndpointProvider hold;

    protected ISendEndpointProvider berth;

    public void PostBare()
    {
        dock.GetSendEndpoint(new Uri("queue:vessel-bare"));
    }

    public void PostQualified()
    {
        dock.GetSendEndpoint(new Uri("queue:vessel-base"));
    }

    public void PostEngine()
    {
        engine.GetSendEndpoint(new Uri("queue:vessel-engine"));
    }

    public void PostBay()
    {
        bay.GetSendEndpoint(new Uri("queue:vessel-bay"));
    }

    public void PostDocked()
    {
        hold.GetSendEndpoint(new Uri("queue:vessel-docked"));
    }

    public void PostQualifiedDocked()
    {
        berth.GetSendEndpoint(new Uri("queue:vessel-qualified-docked"));
    }
}
