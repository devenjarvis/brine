Feature: Pickup booking
  Prefix: PICK
  Parents book a time to pick up their cookies through the troop's public pickup link.

  Terms:
    slot: one bookable start time in the troop's pickup hours, slotDuration minutes long
    seat: a place in a slot; a slot has maxCapacityPerSlot seats
    active booking: a booking that is pending or confirmed
    troop time: the wall-clock time in the troop's timezone
    lead time: the minimum hours between troop time now and the start of a slot
    email on file: the email stored for a volunteer on the troop roster

  Rule: R1 An active booking holds one seat, and a slot never has more active bookings than seats
    Always: the active bookings in a slot never exceed its seats, including under concurrent bookings
    Not: cancelled or completed bookings hold seats

    @PICK-SEAT-001 @api
    Example: Booking the last seat
      Given the 10:00 slot tomorrow has 2 seats and 1 active booking
      When a parent books the 10:00 slot tomorrow
      Then the booking is pending
      And the 10:00 slot tomorrow has 0 seats left

    @PICK-SEAT-002 @api
    Example: A full slot is refused as full
      Given the 10:00 slot tomorrow has 2 seats and 2 active bookings
      When a parent books the 10:00 slot tomorrow
      Then the booking is refused with "That time just filled up. Pick another one."

    @PICK-SEAT-003 @api
    Example: Two parents race for the last seat
      Given the 10:00 slot tomorrow has 2 seats and 1 active booking
      When two parents book the 10:00 slot tomorrow at the same moment
      Then exactly 1 of the 2 bookings is pending

  Rule: R2 A slot is bookable only if it starts at least the lead time after troop time now
    Not: the clock on a parent's device changes troop time for a troop with a timezone

    @PICK-LEAD-001 @unit
    Scenario Outline: A 2-hour lead time on Monday 2026-03-02
      Given pickup hours on Mondays from 09:00 to 20:00 with 60-minute slots
      And a lead time of 2 hours
      And troop time now is <now> on 2026-03-02
      When the slots for 2026-03-02 are listed
      Then the <slot> slot is <bookable>
      Examples:
        | row | now   | slot  | bookable |
        | a   | 15:30 | 17:00 | hidden   |
        | b   | 15:30 | 18:00 | offered  |
        | c   | 16:00 | 18:00 | offered  |
        | d   | 16:01 | 18:00 | hidden   |

    @PICK-LEAD-002 @api
    Example: A device clock can't move the lead time
      Given the troop is in "America/Los_Angeles"
      And troop time now is 15:30 on 2026-03-02
      And the parent's device reports 00:00 on 2026-03-02
      When a parent books the 16:00 slot on 2026-03-02
      Then the booking is refused

  Rule: R3 Only the troop's pickup hours are bookable: weekly hours, minus closed days, with custom days replacing the weekly hours
    @PICK-HOURS-001 @unit
    Scenario Outline: Which days have slots
      Given pickup hours on Mondays from 09:00 to 11:00 with 60-minute slots
      And 2026-03-09 is closed
      And 2026-03-16 has custom hours from 13:00 to 14:00
      When the slots from 2026-03-02 to 2026-03-16 are listed
      Then <date> has the slots <slots>
      Examples:
        | row | date       | slots        |
        | a   | 2026-03-02 | 09:00, 10:00 |
        | b   | 2026-03-03 | none         |
        | c   | 2026-03-09 | none         |
        | d   | 2026-03-16 | 13:00        |

  Rule: R4 A booking reserves its cookies: on-hand inventory drops by each quantity booked, even below zero
    Always: on-hand inventory plus the cookies in active bookings is unchanged by booking, changing or cancelling
    Not: a booking is refused because the troop is short

    @PICK-INV-001 @api
    Example: Booking reserves cookies
      Given the troop has 50 Thin Mints on hand
      When a parent books 3 Thin Mints
      Then the troop has 47 Thin Mints on hand

    @PICK-INV-002 @api
    Example: Booking more than the troop has
      Given the troop has 20 Samoas on hand
      When a parent books 21 Samoas
      Then the booking is pending
      And the troop has -1 Samoas on hand

    @PICK-INV-003 @ui
    Example: The form warns about a short troop and still books
      Given the troop has 5 Samoas on hand
      When a parent picks 6 Samoas
      Then the parent sees "Only 5 on hand, so the troop may be short"
      And the parent can book the pickup

    @PICK-INV-004 @api
    Example: Cancelling returns the cookies
      Given the troop has 50 Thin Mints on hand
      And a pending booking for 3 Thin Mints
      When the parent cancels the booking
      Then the troop has 50 Thin Mints on hand

  Rule: R5 The server counts the boxes: a booking's total is the sum of its quantities
    Not: a total sent by the parent's device is stored

    @PICK-BOX-001 @api
    Example: A wrong total from the device is ignored
      Given a parent's device sends a total of 1 box
      When the parent books 4 Samoas
      Then the booking's total is 4 boxes

  Rule: R6 The confirmation goes to the email typed, else to the email on file for the chosen volunteer when the names match
    Not: a public response includes an email the parent didn't type

    @PICK-MAIL-001 @api
    Scenario Outline: Who gets the confirmation
      Given volunteer "Pat Parent" has the email on file "pat@example.com"
      When a parent picks volunteer "Pat Parent", gives the name <name> and types the email <typed>
      Then the confirmation goes to <recipient>
      And the response contains no email the parent didn't type
      Examples:
        | row | name           | typed             | recipient         |
        | a   | "Pat Parent"   | ""                | "pat@example.com" |
        | b   | "Pat Parent"   | "new@example.com" | "new@example.com" |
        | c   | "Someone Else" | ""                | nobody            |

  Rule: R7 Only an active booking can be changed or cancelled
    @PICK-CHANGE-001 @api
    Scenario Outline: Changes by booking status
      Given a booking that is <status>
      When the parent <action>
      Then the change is <outcome>
      Examples:
        | row | status    | action                | outcome  |
        | a   | pending   | "cancels it"          | accepted |
        | b   | cancelled | "cancels it"          | refused  |
        | c   | cancelled | "changes its cookies" | refused  |
        | d   | completed | "changes its cookies" | refused  |

  Rule: R8 Moving a booking follows R1 and R2 for the new slot, and a booking never counts against its own slot
    @PICK-MOVE-001 @api
    Example: Changing cookies inside a full slot
      Given the 10:00 slot tomorrow has 2 seats and 2 active bookings, one of them the parent's
      When the parent changes its cookies
      Then the change is accepted

    @PICK-MOVE-002 @api
    Example: Moving into a full slot
      Given the 11:00 slot tomorrow has 2 seats and 2 active bookings
      And the parent's booking is in the 10:00 slot tomorrow
      When the parent moves it to the 11:00 slot tomorrow
      Then the change is refused
      And the booking is still in the 10:00 slot tomorrow
