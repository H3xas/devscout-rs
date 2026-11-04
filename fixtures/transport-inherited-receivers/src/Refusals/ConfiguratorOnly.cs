namespace Refusals;

public partial class ConfiguratorOnly
{
    public void Describe()
    {
        hidden.Message<Alpha.Order>(x => x.SetEntityName("orders-outside"));
    }
}
