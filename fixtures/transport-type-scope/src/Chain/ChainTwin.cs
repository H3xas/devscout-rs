using MassTransit;
using Microsoft.Extensions.DependencyInjection;

namespace Chain;

public class ChainTwin
{
    public void Configure(IServiceCollection services)
    {
        services.AddMassTransit(x => { });
    }
}
