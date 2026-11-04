using System;
using MassTransit;

namespace Refusals;

public class WrongBase
{
    protected IRabbitMqBusFactoryConfigurator wrong;
}

public class WrongKind : WrongBase
{
    public void Post()
    {
        wrong.GetSendEndpoint(new Uri("queue:refused-wrongkind"));
    }
}
