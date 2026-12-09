import { confirm, type Order } from "../domain/order";

export function placeOrder(order: Order): Order {
  return confirm(order);
}
