using System;

namespace BaseList;

public class HolderHost : HolderBase
{
    public class Inner : Holder
    {
        public void Post()
        {
            berth.GetSendEndpoint(new Uri("queue:type-scope-holder"));
        }
    }
}
