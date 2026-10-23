using System;

namespace Alpha;

public partial class Relay
{
    internal class Inner
    {
        public void Post()
        {
            shuttle.GetSendEndpoint(new Uri("queue:relay-nested"));
        }
    }
}
