using System;

namespace Refusals;

public partial class SplitFerry
{
    public void Post()
    {
        ramp.GetSendEndpoint(new Uri("queue:refused-part"));
    }
}
