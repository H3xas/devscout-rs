using System;
using System.Collections.Generic;
using System.Linq;
using Alpha;
using MassTransit;

namespace Refusals;

public class ShadowBase
{
    protected ISendEndpointProvider widget;
    protected ISendEndpointProvider taken;
    protected ISendEndpointProvider caught;
    protected ISendEndpointProvider range;
    protected ISendEndpointProvider first;
}

public class Outbox
{
    public bool TryTake(out ISendEndpointProvider taken)
    {
        taken = null;
        return false;
    }
}

public class Shadows : ShadowBase
{
    public void Pattern(object item)
    {
        if (item is Order widget)
        {
            widget.GetSendEndpoint(new Uri("queue:refused-pattern"));
        }
    }

    public void Take(Outbox box)
    {
        if (box.TryTake(out ISendEndpointProvider taken))
        {
            taken.GetSendEndpoint(new Uri("queue:refused-out"));
        }
    }

    public void Catching()
    {
        try
        {
            Catching();
        }
        catch (Exception caught)
        {
            caught.GetSendEndpoint(new Uri("queue:refused-catch"));
        }
    }

    public void Querying(IEnumerable<ISendEndpointProvider> items)
    {
        var posts = from range in items select range.GetSendEndpoint(new Uri("queue:refused-query"));
    }

    public void Unpacking(IEnumerable<(ISendEndpointProvider Port, string Other)> pairs)
    {
        foreach (var (first, other) in pairs)
        {
            first.GetSendEndpoint(new Uri("queue:refused-deconstruction"));
        }
    }
}
