using MassTransit;

namespace Alpha;

public partial class Relay
{
    private IBusFactoryConfigurator spare;

    public void Describe()
    {
        frame.Message<Order>(x => x.SetEntityName("orders-lambda"));
    }
}
