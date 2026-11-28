import { describe, expect, it } from 'vitest';
import {
	bindSteps,
	checkPinned,
	runSteps,
	testName,
	trackValues,
	SpecMismatchError,
	type ExampleSpec,
	type StepFacts
} from './index';

const EX = {
	id: 'PICK-INV-002',
	hash: '97c8',
	feature: 'PICK',
	spec: 'specs/booking.feature',
	rule: { id: 'R4', text: 'A booking reserves its cookies' },
	title: 'Booking more than the troop has',
	layers: ['api'],
	steps: [
		{ keyword: 'Given', text: 'the troop has 20 Samoas on hand', values: [20] },
		{ keyword: 'When', text: 'a parent books 21 Samoas', values: [21] },
		{ keyword: 'Then', text: 'the booking is pending', values: [] },
		{ keyword: 'And', text: 'the troop has -1 Samoas on hand', values: [-1] }
	]
} as const satisfies ExampleSpec;

describe('testName', () => {
	it('carries the ID, row and hash the gate matches', () => {
		expect(testName(EX, '97c8')).toBe('PICK-INV-002@97c8: Booking more than the troop has');
		expect(testName(EX, '97c8', { id: 'b', values: {}, steps: [] })).toBe(
			'PICK-INV-002b@97c8: Booking more than the troop has (row b)'
		);
	});

	it('uses the pinned hash, not the example hash', () => {
		expect(testName(EX, '1111')).toBe('PICK-INV-002@1111: Booking more than the troop has');
	});
});

describe('checkPinned', () => {
	it('passes when the pin is the current hash', () => {
		expect(() => checkPinned(EX, '97c8')).not.toThrow();
	});

	it('fails with a SpecMismatchError naming both hashes and the remedy', () => {
		const run = () => checkPinned(EX, '1111');
		expect(run).toThrow(SpecMismatchError);
		expect(run).toThrow(/spec changed since this test was written \(pinned 1111, current 97c8\)/);
		expect(run).toThrow(/Review the test against the spec.*re-pin/);
	});
});

describe('bindSteps', () => {
	it('binds in order and passes typed values', async () => {
		const seen: unknown[] = [];
		const bound = bindSteps(EX.steps, (s) => {
			s.given(({ values: [n] }) => seen.push(n));
			s.when(({ values: [n] }) => seen.push(n));
			s.then(() => {
				seen.push('then');
				expect(seen).toContain('then');
			});
			s.and(({ values: [n] }) => {
				seen.push(n);
				expect(n).toBe(-1);
			});
		});
		await runSteps(bound);
		expect(seen).toEqual([20, 21, 'then', -1]);
	});

	it('refuses the wrong keyword', () => {
		expect(() =>
			bindSteps(EX.steps, (s) => {
				s.given(() => {});
				s.then(() => {});
			})
		).toThrow(/step 2 is "When a parent books 21 Samoas", so it needs s.when\(\)/);
	});

	it('refuses a test that leaves steps unwritten', () => {
		expect(() =>
			bindSteps(EX.steps, (s) => {
				s.given(() => {});
				s.when(() => {});
			})
		).toThrow(SpecMismatchError);
	});

	it('refuses extra steps', () => {
		expect(() =>
			bindSteps(EX.steps.slice(0, 1), (s) => {
				s.given(() => {});
				s.when(() => {});
			})
		).toThrow(/has no matching step/);
	});
});

describe('runSteps', () => {
	it('names the failing step and shows the trail', async () => {
		const bound = bindSteps(EX.steps, (s) => {
			s.given(() => {});
			s.when(() => {});
			s.then(() => expect('cancelled').toBe('pending'));
			s.and(() => {});
		});
		const err = await runSteps(bound).catch((e: Error) => e);
		expect(err).toBeInstanceOf(Error);
		const msg = (err as Error).message;
		expect(msg.startsWith('THEN the booking is pending\n')).toBe(true);
		expect(msg).toContain('  ok   WHEN a parent books 21 Samoas');
		expect(msg).toContain('  FAIL THEN the booking is pending');
		expect(msg).toContain('       AND the troop has -1 Samoas on hand');
	});

	const run = (steps: ExampleSpec['steps'], register: Parameters<typeof bindSteps>[1]) =>
		runSteps(bindSteps(steps, register));

	it('fails an outcome step that asserts nothing', async () => {
		const err = await run(EX.steps, (s) => {
			s.given(() => {});
			s.when(() => {});
			s.then(() => {});
			s.and(() => expect(1).toBe(1));
		}).catch((e: Error) => e);
		expect(err).toBeInstanceOf(SpecMismatchError);
		const msg = (err as Error).message;
		expect(msg.startsWith('THEN the booking is pending\n')).toBe(true);
		expect(msg).toContain('made no assertion');
		expect(msg).toContain('  FAIL THEN the booking is pending');
		expect(msg).toContain('  ok   WHEN a parent books 21 Samoas');
	});

	it('passes a Then that asserts', async () => {
		await run(EX.steps, (s) => {
			s.given(() => {});
			s.when(() => {});
			s.then(() => expect(1).toBe(1));
			s.and(() => expect.soft(2).toBe(2));
		});
	});

	it('fails an empty And after a Then', async () => {
		const err = await run(EX.steps, (s) => {
			s.given(() => {});
			s.when(() => {});
			s.then(() => expect(1).toBe(1));
			s.and(() => {});
		}).catch((e: Error) => e);
		expect(err).toBeInstanceOf(SpecMismatchError);
		expect((err as Error).message.startsWith('AND the troop has -1 Samoas on hand\n')).toBe(true);
		expect((err as Error).message).toContain('made no assertion');
	});

	it('does not check an And after a Given', async () => {
		const steps = [
			{ keyword: 'Given', text: 'a', values: [] },
			{ keyword: 'And', text: 'b', values: [] },
			{ keyword: 'When', text: 'c', values: [] },
			{ keyword: 'Then', text: 'd', values: [] }
		] as const;
		await run(steps, (s) => {
			s.given(() => {});
			s.and(() => {});
			s.when(() => {});
			s.then(() => expect(1).toBe(1));
		});
	});

	it('passes an async Then that awaits an assertion', async () => {
		await run(EX.steps, (s) => {
			s.given(() => {});
			s.when(() => {});
			s.then(async () => {
				await expect(Promise.resolve(1)).resolves.toBe(1);
			});
			s.and(async () => {
				await new Promise((r) => setTimeout(r, 1));
				expect(1).toBe(1);
			});
		});
	});
});

describe('trackValues', () => {
	const tracked = (values: readonly (string | number)[]) => {
		const read = new Set<number>();
		return { values: trackValues(values, read), read: () => [...read].sort() };
	};

	it('marks index 0 read through array destructuring, which goes through the iterator', () => {
		const t = tracked([20, 'x']);
		const [first] = t.values;
		expect(first).toBe(20);
		expect(t.read()).toEqual([0]);
	});

	it('marks each index read by indexing, spreading and iterating, but not by length', () => {
		const t = tracked([1, 2, 3]);
		expect(t.values.length).toBe(3);
		expect(t.read()).toEqual([]);
		expect(t.values[2]).toBe(3);
		expect(t.read()).toEqual([2]);
		expect([...t.values]).toEqual([1, 2, 3]);
		expect(t.read()).toEqual([0, 1, 2]);
	});

	it('marks a skipped destructuring slot read too: the iterator reads it', () => {
		const t = tracked([1, 2]);
		const [, second] = t.values;
		expect(second).toBe(2);
		expect(t.read()).toEqual([0, 1]);
	});
});

describe('step facts', () => {
	it('records assertions and values read per step, through parameter destructuring', async () => {
		const facts: StepFacts[] = [];
		await runSteps(
			bindSteps(EX.steps, (s) => {
				s.given(({ values: [boxes] }) => void boxes);
				s.when(() => {});
				s.then(() => {
					expect(1).toBe(1);
					expect(2).toBe(2);
				});
				s.and(() => expect(-1).toBe(-1));
			}),
			facts
		);
		expect(facts.map((f) => [f.index, f.keyword, f.outcome, f.outcome_step, f.assertions, f.values, f.values_read])).toEqual([
			[0, 'Given', 'passed', false, 0, 1, [0]],
			[1, 'When', 'passed', false, 0, 1, []],
			[2, 'Then', 'passed', true, 2, 0, []],
			// The And hardcodes -1 instead of reading it: the gate's require_values_read sees this.
			[3, 'And', 'passed', true, 1, 1, []]
		]);
	});

	it('records the failing step last', async () => {
		const facts: StepFacts[] = [];
		await runSteps(
			bindSteps(EX.steps, (s) => {
				s.given(() => {});
				s.when(({ values }) => {
					throw new Error(`boom ${values[0]}`);
				});
				s.then(() => expect(1).toBe(1));
				s.and(() => expect(1).toBe(1));
			}),
			facts
		).catch(() => {});
		expect(facts.map((f) => [f.outcome, f.values_read])).toEqual([
			['passed', []],
			['failed', [0]]
		]);
	});
});
