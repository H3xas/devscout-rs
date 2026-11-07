using MassTransit;

namespace Facts;

public class MessageHost : MessageBase
{
    public void Configure(IBusFactoryConfigurator cfg)
    {
        cfg.Message<OrderDue>(m => m.SetEntityName("type-scope-message"));
    }
}
