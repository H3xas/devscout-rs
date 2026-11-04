using System;

namespace Refusals;

public class Outside : ExternalBase
{
    public void Post()
    {
        far.GetSendEndpoint(new Uri("queue:refused-outside"));
    }
}
