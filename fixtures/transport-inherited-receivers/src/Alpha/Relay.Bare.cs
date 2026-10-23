using System;

namespace Alpha;

public partial class Relay
{
    public void Post()
    {
        depot.GetSendEndpoint(new Uri("queue:relay-bare"));
    }
}
