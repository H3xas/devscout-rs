import { Cart } from "./cart";

const cart = new Cart();
cart.add("A-1");

if (cart.count() !== 1) {
  throw new Error("the cart must hold one order");
}
