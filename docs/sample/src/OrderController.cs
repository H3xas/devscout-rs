namespace Shop.Web;

using Shop.Data;

public class OrderController
{
    private readonly OrderService service;

    public OrderController(OrderService service)
    {
        this.service = service;
    }

    public void Submit(Order order)
    {
        service.Place(order);
    }
}
