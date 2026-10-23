using System;
using MassTransit;

namespace Refusals;

public class Lookalike : LookalikeBase
{
    public void Post()
    {
        nested.GetSendEndpoint(new Uri("queue:refused-lookalike"));
    }
}
