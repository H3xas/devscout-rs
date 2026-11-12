using MassTransit;
using Microsoft.Extensions.DependencyInjection;

namespace Chain;

public class ChainScope
{
    public class IServiceCollection
    {
    }

    public void Configure(IServiceCollection services)
    {
        services.AddMassTransit(x => { });
    }
}
