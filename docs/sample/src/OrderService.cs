namespace Shop.Data;

public class OrderService
{
    private readonly IOrderRepository repository;

    public OrderService(IOrderRepository repository)
    {
        this.repository = repository;
    }

    public void Place(Order order)
    {
        repository.Save(order);
    }
}
