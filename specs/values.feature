Feature: Typed values in step text
  Prefix: VAL
  Exemplar reads typed values out of each step's text, so a test gets them typed instead of parsing prose.
  Each example's expected values are written as a quoted value list, so the reader under test does not also produce the expectation.

  Terms:
    value: a typed piece of step text: a string, money, a date, a time or a number
    value list: values written as kind then text, separated by "; ", in the order read: "number 20; time 15:30"
    cents: money as a whole number of hundredths of a dollar

  Rule: R1 The values in a text are read in the order they appear: numbers, times, dates and money

    @VAL-ORDER-001 @core
    Scenario Outline: Values of each kind, in order
      Given the step text <text>
      When its values are read
      Then they are <values>
      Examples:
        | row | text                                   | values                                  |
        | a   | "the troop has 20 Samoas"              | "number 20"                             |
        | b   | "pick up at 15:30 on 2026-03-02"       | "time 15:30; date 2026-03-02"           |
        | c   | "on 2026-03-02 at 15:30 for 3 boxes"   | "date 2026-03-02; time 15:30; number 3" |
        | d   | "a box costs $6 and weighs 2.5 ounces" | "money 600; number 2.5"                 |
        | e   | "no values here"                       | ""                                      |

  Rule: R2 Money is read as whole cents, with or without a cents part
    Not: money is read as a fraction of a dollar

    @VAL-MONEY-001 @core
    Scenario Outline: Money amounts in cents
      Given the step text <text>
      When its values are read
      Then they are <values>
      Examples:
        | row | text          | values       |
        | a   | "for $22.50"  | "money 2250" |
        | b   | "for $6"      | "money 600"  |
        | c   | "owes -$1.5"  | "money -150" |
        | d   | "costs $0.05" | "money 5"    |

  Rule: R3 A minus sign directly after a letter or digit is a hyphen, so the number after it is positive
    Not: a hyphenated word or a range makes a negative number

    @VAL-HYPHEN-001 @core
    Scenario Outline: Hyphens and minus signs
      Given the step text <text>
      When its values are read
      Then they are <values>
      Examples:
        | row | text               | values                 |
        | a   | "10-12 items"      | "number 10; number 12" |
        | b   | "a 60-minute slot" | "number 60"            |
        | c   | "the troop has -1" | "number -1"            |
        | d   | "from $5-$8"       | "money 500; money 800" |

  Rule: R4 A comma is a thousands separator only between groups of exactly three digits
    Not: a list of numbers is read as one number

    @VAL-COMMA-001 @core
    Scenario Outline: Commas in numbers
      Given the step text <text>
      When its values are read
      Then they are <values>
      Examples:
        | row | text        | values                |
        | a   | "$1,000"    | "money 100000"        |
        | b   | "1,234,567" | "number 1234567"      |
        | c   | "1,23"      | "number 1; number 23" |
        | d   | "1, 2"      | "number 1; number 2"  |

  Rule: R5 Quoted text is one string value, and nothing inside the quotes is read as another value

    @VAL-QUOTE-001 @core
    Example: A quoted name with a time in it
      Given the step text after the colon: a parent named "Pat at 15:30" pays $6
      When its values are read
      Then they are "string Pat at 15:30; money 600"
