// Package brinetest is Brine's Go SDK: Given/When/Then for `go test`, driven by the
// files `brine gen go` generates from a spec.
//
//		import (
//			"testing"
//
//			"github.com/devenjarvis/brine/packages/brinetest"
//			"example.com/app/specs" // the package `brine gen go` wrote for specs/booking.feature
//		)
//
//		func TestPICK_INV_002(t *testing.T) {
//			troop := NewTroop()
//			var res Booking
//			brinetest.Scenario(t, specs.PICK_INV_002, "85fe", brinetest.NewSteps().
//				Given("the troop has {boxes} Samoas on hand", func(s *brinetest.Step) {
//					troop.SetOnHand("Samoas", s.Int("boxes"))
//				}).
//				When("a parent books {boxes} Samoas", func(s *brinetest.Step) {
//					res = troop.Book("Samoas", s.Int("boxes"))
//				}).
//				Then("the booking is {status}", func(s *brinetest.Step) {
//					s.Equal(res.Status, s.Str("status"))
//				}).
//				And("the troop has {left} Samoas on hand", func(s *brinetest.Step) {
//					s.Equal(troop.OnHand("Samoas"), s.Int("left"))
//				}))
//		}
//
//	  - Each Given/When/Then/And/But binds to the spec's next step, in order, and its function
//	    gets that step (*Step: its typed values, and the assertions). Steps out of order, or a
//	    step left unwritten, fail the test: a test can't silently skip the Then. The steps
//	    share state through the variables their closures capture.
//	  - The first argument is the step's own words, with {name} where the spec has a typed
//	    value (or, in a Scenario Outline, a <placeholder>). They must match the spec's step, so
//	    the test reads like the spec and can't drift from it; a reworded step fails the test
//	    until it is reviewed. The accessors read a value by its name (s.Int("boxes")) or by
//	    its index (s.Int(0)).
//	  - The pin ("85fe") is the spec version the test was written against (`brine show` and
//	    `brine scaffold` print it). A pin that is not the spec's current hash fails the test,
//	    and the gate reports it stale, until the test is reviewed and re-pinned.
//	  - An outcome step (a Then, and every And/But after the first Then) must assert through
//	    its Step: s.Equal, s.NotEqual, s.Assert, s.Contains, s.NoError. One that makes none
//	    fails the test. A t.Error inside a step fails the step too, but only the Step's
//	    assertions count.
//	  - Each step's facts are reported: assertions made, how many typed values it has, and
//	    which an accessor read. The gate's require_values_read turns an outcome step that
//	    left a value unread into a gate failure; the test itself does not fail for it.
//	  - A failing step's message starts with the step's own words, then shows how far the
//	    scenario got.
//
// ScenarioRows runs every row of a Scenario Outline as its own case (PICK-LEAD-001a, ...),
// with the steps its function builds for each row; the *RowSpec's Get, Str, Int, Num and
// Money read the row's cells.
//
// Results: with BRINE_RESULTS_DIR set (`brine run -- go test ./...` sets it), each case
// writes one record (a JSON line, the format `brine gate` and `brine seal` read) to its own
// .jsonl file there, named <file>--<case>--<pid>.jsonl and never replacing another record,
// with BRINE_RUN_ID as its run. The file is the source file that calls Scenario or
// ScenarioRows, relative to the project root (the nearest brine.toml at or above the
// working directory); a caller cannot choose it.
package brinetest
