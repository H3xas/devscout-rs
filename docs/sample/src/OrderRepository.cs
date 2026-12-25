namespace Shop.Data;

public class OrderRepository : IOrderRepository
{
    public void Save(Order order)
    {
        _ = order.Id;
    }
}
