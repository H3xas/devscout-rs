namespace Beta;

public class ParcelRelay : Carrier<Alpha.Order>
{
    public void PostBay()
    {
        bay.GetSendEndpoint(new System.Uri("queue:vessel-bay"));
    }
}
