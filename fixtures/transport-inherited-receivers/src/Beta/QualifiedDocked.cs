using System;

namespace Beta;

public class QualifiedDocked : QualifiedDockedBase
{
    public void PostQualified()
    {
        berth.GetSendEndpoint(new Uri("queue:vessel-qualified-docked"));
    }
}
