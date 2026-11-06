using MassTransit;

namespace Refusals;

public class SplitQuay
{
}

public class SplitWharf
{
}

public partial class SplitFerry : SplitQuay
{
    protected ISendEndpointProvider ramp;
}

public partial class SplitFerry : SplitWharf
{
}
