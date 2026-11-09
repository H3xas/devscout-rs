using System;
using MassTransit;

namespace Refusals;

public class SplitShed
{
}

public class SplitDepot
{
}

public partial class SplitOuter
{
    internal partial class SplitInner : SplitShed
    {
        public void Post()
        {
            trolley.GetSendEndpoint(new Uri("queue:refused-nested"));
        }
    }

    internal partial class SplitInner : SplitDepot
    {
    }
}
