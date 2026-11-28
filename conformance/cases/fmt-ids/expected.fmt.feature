Feature: Formatting assigns IDs
  Prefix: SHOP

  Rule: R1 A cart total is the sum of its prices
    @SHOP-TOTAL-007 @unit
    Example: One item
      Given a cart with one $6 item
      Then the total is $6.00

    @SHOP-008 @unit
    Example: Two items
      Given a cart with two $6 items
      Then the total is $12.00

    @SHOP-009
    Scenario Outline: Many items
      Given a cart with <n> items at $6
      Then the total is <total>
      Examples:
        | row | n  | total  |
        | a   | 1  | $6.00  |
        | b   | 10 | $60.00 |
