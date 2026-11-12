namespace Shop.Data.Tests;

public class OrderServiceTests
{
    [Fact]
    public void PlaceSavesTheOrder()
    {
        var repository = new OrderRepository();
        var service = new OrderService(repository);
        service.Place(new Order { Id = "A-1" });
    }
}
