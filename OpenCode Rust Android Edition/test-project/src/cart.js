export function total(price, quantity, discountPercent) {
  return price * quantity * (1 + discountPercent / 100)
}
