namespace Shop.Data;

public interface IOrderRepository
{
    void Save(Order order);
}
