using MassTransit;

namespace Facts;

public class NamesHost : NamesBase
{
    public void Configure(IReceiveConfigurator cfg)
    {
        cfg.ReceiveEndpoint(Names.Orders, e => { });
    }
}
