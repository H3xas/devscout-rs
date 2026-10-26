using MassTransit;

namespace Refusals;

public class SplitPier
{
    protected ISendEndpointProvider mooring;
}

public class SplitBerth
{
}

public partial class SplitBarge : SplitPier
{
}

public partial class SplitBarge : SplitBerth
{
}
