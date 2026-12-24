//! Vendor quantity, price and purse lines.
//!
//! A vendor sells either for pyreals or for a currency of its own, which the lines about buying
//! then name. What it pays for the player's items is always pyreals.

use dereth_client_contract::view::{ShopCurrency, ShopRow, ShopView};

#[must_use]
pub fn transaction_line(verb: &str, items: i32, value: i32) -> String {
    format!(
        "{verb} {items} {} worth {}p",
        item_noun(items),
        crate::appraisal::insert_commas(value)
    )
}

const fn item_noun(items: i32) -> &'static str {
    if items == 1 {
        "item"
    } else {
        "items"
    }
}

/// What the player is about to buy, and what it comes to.
#[must_use]
pub fn buying_line(shop: &ShopView) -> String {
    match &shop.currency {
        None => transaction_line("Buying", shop.buy_items, shop.buy_transaction),
        Some(c) => format!(
            "Buying {} {} worth {} {}.",
            shop.buy_items,
            item_noun(shop.buy_items),
            shop.buy_transaction,
            c.name
        ),
    }
}

/// What the player has to buy with.
#[must_use]
pub fn buying_purse_line(shop: &ShopView) -> String {
    match &shop.currency {
        None => purse_line(shop.total_value),
        Some(c) => format!("You have {} {}.", c.held, c.name),
    }
}

#[must_use]
pub fn purse_line(total_value: i32) -> String {
    format!("You have {}p", crate::appraisal::insert_commas(total_value))
}

#[must_use]
pub fn item_name_line(name: &str, plural: Option<&str>, split_size: u32) -> String {
    if split_size > 1 {
        format!("{split_size} {}", plural.unwrap_or(name))
    } else {
        name.to_string()
    }
}

/// What `split_size` of a stock row cost together. The vendor's rate is on the whole amount, so the
/// price of several is not so many times the price of one, which is rounded up.
fn cost_of(row: &ShopRow, shop: &ShopView, split_size: u32) -> i32 {
    if split_size <= 1 {
        return row.price;
    }
    dereth_rules::vendor::sell_price_on_world(
        shop.notes_cash_anywhere,
        row.unit_value,
        row.obj_type,
        shop.sell_rate,
        i32::try_from(split_size).unwrap_or(i32::MAX),
    )
}

/// What `split_size` of the picked stock `row` cost, and what the player has to pay with.
#[must_use]
pub fn item_cost_line(row: &ShopRow, shop: &ShopView, split_size: u32) -> String {
    let price = cost_of(row, shop, split_size);
    if let Some(ShopCurrency { name, held }) = &shop.currency {
        return format!("This item costs {price} {name}. You have {held} {name}.");
    }
    let verb = if split_size > 1 { "cost" } else { "costs" };
    format!(
        "{verb} {}p (you have {}p)",
        crate::appraisal::insert_commas(price),
        crate::appraisal::insert_commas(shop.total_value)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Behaviour: vendor.money.each-of-the-four-lines-is-written-by-its-own-source
    #[test]
    fn the_lines_about_buying_name_the_vendors_own_currency() {
        let mut shop = ShopView {
            open: true,
            buy_items: 1,
            buy_transaction: 1_250,
            total_value: 99_000,
            ..ShopView::default()
        };
        assert_eq!(buying_line(&shop), "Buying 1 item worth 1,250p");
        assert_eq!(buying_purse_line(&shop), "You have 99,000p");
        let row = ShopRow {
            price: 50,
            unit_value: 50,
            ..ShopRow::default()
        };
        shop.sell_rate = 1.0;
        assert_eq!(
            item_cost_line(&row, &shop, 1),
            "costs 50p (you have 99,000p)"
        );
        shop.currency = Some(ShopCurrency {
            name: "Colosseum Coins".into(),
            held: 1_300,
        });
        assert_eq!(
            buying_line(&shop),
            "Buying 1 item worth 1250 Colosseum Coins."
        );
        assert_eq!(buying_purse_line(&shop), "You have 1300 Colosseum Coins.");
        assert_eq!(
            item_cost_line(&row, &shop, 2),
            "This item costs 100 Colosseum Coins. You have 1300 Colosseum Coins."
        );
        shop.buy_items = 2;
        assert_eq!(
            buying_line(&shop),
            "Buying 2 items worth 1250 Colosseum Coins."
        );
    }

    /// Behaviour: vendor.money.each-of-the-four-lines-is-written-by-its-own-source
    #[test]
    fn several_of_a_thing_cost_what_the_vendor_asks_for_them_together() {
        let shop = ShopView {
            total_value: 500,
            sell_rate: 1.15,
            ..ShopView::default()
        };
        // One is worth 1 and sells for 2, since a price is rounded up.
        let row = ShopRow {
            price: 2,
            unit_value: 1,
            ..ShopRow::default()
        };
        assert_eq!(item_cost_line(&row, &shop, 1), "costs 2p (you have 500p)");
        assert_eq!(
            item_cost_line(&row, &shop, 100),
            "cost 115p (you have 500p)"
        );
    }
}
