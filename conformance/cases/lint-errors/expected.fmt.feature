Feature: Lint errors on purpose
  Prefix: SHOP
  Each problem below has a code in the expected output.

  Rule: R1 A cart should hold items
    @SHOP-CART-001 @api
    Example: Hedging and no Then
      Given an empty cart {fresh}
      When the shopper adds 1 item

    @SHOP-CART-001 @web
    Example: Duplicate ID and unknown layer
      Given an empty cart
      Then the cart has <count> items

    @SHOP-CART-002 @unit
    Scenario Outline: Bad table
      Given a cart with <items> items
      Then the total is <total>
      Examples:
        | id | items | total | spare |
        | A  | 1     | $6    | x     |

  Rule: R2 Nobody checks this rule
