using System;
using MassTransit;

namespace Twins;

public class SplitTwins
{
    private ISendEndpointProvider buoy;

    private ISendEndpointProvider cleat;

    public void PostSimple()
    {
        buoy.GetSendEndpoint(new Uri("queue:split-simple"));
    }

    public void PostQualified()
    {
        buoy.GetSendEndpoint(new Uri("queue:split-qualified"));
    }

    public void PostMooring()
    {
        cleat.GetSendEndpoint(new Uri("queue:split-mooring"));
    }
}
