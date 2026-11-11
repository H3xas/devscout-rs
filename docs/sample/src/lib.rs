pub mod carts {
    pub struct Cart {
        orders: Vec<String>,
    }

    impl Cart {
        pub fn new() -> Self {
            Cart { orders: Vec::new() }
        }

        pub fn add(&mut self, id: &str) {
            self.orders.push(id.to_string());
        }

        pub fn count(&self) -> usize {
            self.orders.len()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::carts::Cart;

    #[test]
    fn adding_an_order_counts_it() {
        let mut cart = Cart::new();
        cart.add("A-1");
        assert_eq!(cart.count(), 1);
    }
}
