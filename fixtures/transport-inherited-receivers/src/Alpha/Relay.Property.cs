using System;

namespace Alpha;

public partial class Relay
{
    public void Post()
    {
        this.conveyor.GetSendEndpoint(new Uri("queue:relay-property"));
    }
}
