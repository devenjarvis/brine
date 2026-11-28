# brine-test

Given/When/Then for `cargo test`, driven by the modules that `brine gen rust`
writes from a [Brine](https://github.com/devenjarvis/brine) spec. Each case
reports its result to the Brine gate.

```toml
[dev-dependencies]
brine-test = "0.1"
```

The crate is `brine-test`; tests write `use brine::...`:

```rust
use brine::{scenario, Steps};

include!("../specs/booking.gen.rs");

#[test]
fn pick_inv_002() {
    scenario(
        &pick::PICK_INV_002,
        "85fe",
        Steps::new(Troop::default())
            .given("the troop has {boxes} Samoas on hand", |t, s| t.set_on_hand("Samoas", s.int("boxes")))
            .when("a parent books {boxes} Samoas", |t, s| t.book(s.int("boxes")))
            .then("the booking is {status}", |t, s| s.assert_eq(t.status(), s.str("status"))),
    );
}
```

Run the tests through `brine run -- cargo test` so the gate sees them. See the
[Rust SDK section](https://github.com/devenjarvis/brine#rust-sdk) of the Brine README.

Licensed under either of [Apache-2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT) at your option.
