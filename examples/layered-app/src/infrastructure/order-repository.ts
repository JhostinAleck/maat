import type { Order } from "../domain/order";

const saved: Order[] = [];

export function saveOrder(order: Order): void {
  saved.push(order);
}
