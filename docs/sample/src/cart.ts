import { Order, newOrder } from "./order";

export class Cart {
  private readonly orders: Order[] = [];

  add(id: string): void {
    this.orders.push(newOrder(id));
  }

  count(): number {
    return this.orders.length;
  }
}
