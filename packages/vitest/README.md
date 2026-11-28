# brine-test

Given/When/Then for [Vitest](https://vitest.dev), driven by the modules that
`brine gen ts` writes from a [Brine](https://github.com/devenjarvis/brine) spec.
Each case reports its result to the Brine gate.

```bash
npm install -D brine-test vitest
brine gen ts                      # specs/cart.feature -> specs/cart.gen.ts
brine run -- npx vitest run
brine gate
```

```ts
import { expect } from 'vitest';
import { scenario } from 'brine-test';
import { CART_001 } from '../specs/cart.gen';

scenario(CART_001, '67b0', (s) => {
	s.given('a cart with items costing {a} and {b}', ({ a, b }) => cart.add(a, b));
	s.when('the cart is totalled', () => cart.total());
	s.then('the total is {total}', ({ total }) => expect(cart.totalCents).toBe(total));
});
```

Each step carries the spec's own words with a `{name}` for each value; the SDK
checks them against the spec and the names are typed from the text. The
`brine` command itself comes from `cargo install brine-cli` or a prebuilt
binary on the [releases page](https://github.com/devenjarvis/brine/releases).

See the [Vitest SDK section](https://github.com/devenjarvis/brine#vitest-sdk) of the Brine README.

Licensed under either of Apache-2.0 or MIT at your option.
