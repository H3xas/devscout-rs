using System;

namespace Refusals;

public partial class SplitBarge
{
    public void Post()
    {
        mooring.GetSendEndpoint(new Uri("queue:refused-one-base"));
    }
}
