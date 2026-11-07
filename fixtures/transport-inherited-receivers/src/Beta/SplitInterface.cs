using System;
using MassTransit;

namespace Beta;

public interface ISplitMooring
{
}

public class SplitBollard
{
    protected ISendEndpointProvider cleat;
}

public partial class SplitTug : SplitBollard
{
    public void PostMooring()
    {
        cleat.GetSendEndpoint(new Uri("queue:split-mooring"));
    }
}

public partial class SplitTug : ISplitMooring
{
}
