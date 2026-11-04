using MassTransit;

namespace Beta;

public class Carrier<TMessage>
{
    protected ISendEndpointProvider bay;
}

public class ParcelRelay : Carrier<Alpha.Order>
{
    public void PostBay()
    {
        bay.GetSendEndpoint(new System.Uri("queue:vessel-bay"));
    }
}
