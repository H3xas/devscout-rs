using System;
using MassTransit;

namespace Refusals;

public class SplitOne
{
    protected ISendEndpointProvider split;
}

public class SplitTwo
{
    protected ISendEndpointProvider split;
}

public partial class SplitTwin : SplitOne
{
}

public partial class SplitTwin : SplitTwo
{
}

public partial class SplitTwin
{
    public void Post()
    {
        split.GetSendEndpoint(new Uri("queue:refused-split"));
    }
}
