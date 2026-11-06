using System;
using MassTransit;

namespace Beta;

public class SplitAnchor
{
    protected ISendEndpointProvider buoy;
}

public partial class SplitSkiff : SplitAnchor
{
    public void PostSimple()
    {
        buoy.GetSendEndpoint(new Uri("queue:split-simple"));
    }
}

public partial class SplitSkiff : Beta.SplitAnchor
{
    public void PostQualified()
    {
        buoy.GetSendEndpoint(new Uri("queue:split-qualified"));
    }
}
