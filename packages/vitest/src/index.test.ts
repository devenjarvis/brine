import { describe, expect, it } from 'vitest';
import {
	bindSteps,
	checkPinned,
	parseStepText,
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
		{
			keyword: 'Given',
			text: 'the troop has 20 Samoas on hand',
			values: [20],
			pattern: 'the troop has {} Samoas on hand',
			slots: [{ value: 20, reads: [0] }]
		},
		{
			keyword: 'When',
			text: 'a parent books 21 Samoas',
			values: [21],
			pattern: 'a parent books {} Samoas',
			slots: [{ value: 21, reads: [0] }]
		},
		{ keyword: 'Then', text: 'the booking is pending', values: [], pattern: 'the booking is pending', slots: [] },
		{
			keyword: 'And',
			text: 'the troop has -1 Samoas on hand',
			values: [-1],
			pattern: 'the troop has {} Samoas on hand',
			slots: [{ value: -1, reads: [0] }]
		}
	]
} as const satisfies ExampleSpec;

const GIVEN = 'the troop has {boxes} Samoas on hand';
const WHEN = 'a parent books {boxes} Samoas';
const THEN = 'the booking is pending';
const AND = 'the troop has {left} Samoas on hand';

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
			s.given(GIVEN, (_, { values: [n] }) => seen.push(n));
			s.when(WHEN, (_, { values: [n] }) => seen.push(n));
			s.then(THEN, () => {
				seen.push('then');
				expect(seen).toContain('then');
			});
			s.and(AND, (_, { values: [n] }) => {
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
				s.given(GIVEN, () => {});
				s.then(THEN, () => {});
			})
		).toThrow(/step 2 is "When a parent books 21 Samoas", so it needs s.when\(\)/);
	});

	it('refuses a test that leaves steps unwritten', () => {
		expect(() =>
			bindSteps(EX.steps, (s) => {
				s.given(GIVEN, () => {});
				s.when(WHEN, () => {});
			})
		).toThrow(SpecMismatchError);
	});

	it('refuses extra steps', () => {
		expect(() =>
			bindSteps(EX.steps.slice(0, 1), (s) => {
				s.given(GIVEN, () => {});
				s.when(WHEN, () => {});
			})
		).toThrow(/has no matching step/);
	});
});

describe('step text', () => {
	const register = (given: string) => (s: Parameters<Parameters<typeof bindSteps>[1]>[0]) => {
		s.given(given, () => {});
		s.when(WHEN, () => {});
		s.then(THEN, () => {});
		s.and(AND, () => {});
	};

	it('parses names out of a test\'s text', () => {
		expect(parseStepText('the {time} slot has {seats} seats')).toEqual({
			pattern: 'the {} slot has {} seats',
			names: ['time', 'seats']
		});
		expect(parseStepText('the booking is pending')).toEqual({ pattern: 'the booking is pending', names: [] });
	});

	it('binds when the words match the spec, whatever the names', () => {
		expect(bindSteps(EX.steps, register('the troop has {onHand} Samoas on hand')).map((b) => b.names)).toEqual([
			['onHand'],
			['boxes'],
			[],
			['left']
		]);
	});

	it('refuses reworded text, showing the words the spec has', () => {
		const run = () => bindSteps(EX.steps, register('the troop has {boxes} Thin Mints on hand'));
		expect(run).toThrow(SpecMismatchError);
		expect(run).toThrow(/step 1 is "Given the troop has 20 Samoas on hand"/);
		expect(run).toThrow(/its words differ from the spec/);
		expect(run).toThrow(/'the troop has \{\?\} Samoas on hand'/);
		expect(run).toThrow(/review this step's code against its new words/);
	});

	it('refuses a literal where the spec has a value: every value is named', () => {
		expect(() => bindSteps(EX.steps, register('the troop has 20 Samoas on hand'))).toThrow(/words differ/);
	});

	it('refuses a name used twice, and a slot that is not a name', () => {
		const two = { ...EX.steps[0], pattern: 'from {} to {}', slots: [EX.steps[0].slots[0], EX.steps[0].slots[0]] };
		expect(() => bindSteps([two], (s) => s.given('from {t} to {t}', () => {}))).toThrow(/\{t\} is used twice/);
		expect(() => bindSteps([two], (s) => s.given('from {a b} to {t}', () => {}))).toThrow(/\{a b\} is not a name/);
	});

	it('refuses the old form, a step function with no words, and says what to write', () => {
		const old = (s: Parameters<Parameters<typeof bindSteps>[1]>[0]) =>
			(s.given as unknown as (fn: () => void) => void)(() => {});
		expect(() => bindSteps(EX.steps, old)).toThrow(/needs its words first: s.given\('the troop has \{\?\} Samoas on hand', \.\.\.\)/);
	});

	it('types the names: destructuring one the text does not have does not compile', () => {
		bindSteps(EX.steps, (s) => {
			// @ts-expect-error `seats` is not a {name} in this text
			s.given(GIVEN, ({ boxes, seats }) => void [boxes, seats]);
			s.when(WHEN, ({ boxes }) => void boxes);
			s.then(THEN, () => {});
			s.and(AND, ({ left }) => void left);
		});
	});
});

describe('runSteps', () => {
	it('names the failing step and shows the trail', async () => {
		const bound = bindSteps(EX.steps, (s) => {
			s.given(GIVEN, () => {});
			s.when(WHEN, () => {});
			s.then(THEN, () => expect('cancelled').toBe('pending'));
			s.and(AND, () => {});
		});
		const err = await runSteps(bound).catch((e: Error) => e);
		expect(err).toBeInstanceOf(Error);
		const msg = (err as Error).message;
		expect(msg.startsWith('THEN the booking is pending\n')).toBe(true);
		expect(msg).toContain('  ok   WHEN a parent books 21 Samoas');
		expect(msg).toContain('  FAIL THEN the booking is pending');
		expect(msg).toContain('       AND the troop has -1 Samoas on hand');
	});

	const run = (steps: readonly ExampleSpec['steps'][number][], register: Parameters<typeof bindSteps>[1]) =>
		runSteps(bindSteps(steps, register));

	it('fails an outcome step that asserts nothing', async () => {
		const err = await run(EX.steps, (s) => {
			s.given(GIVEN, () => {});
			s.when(WHEN, () => {});
			s.then(THEN, () => {});
			s.and(AND, () => expect(1).toBe(1));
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
			s.given(GIVEN, () => {});
			s.when(WHEN, () => {});
			s.then(THEN, () => expect(1).toBe(1));
			s.and(AND, () => expect.soft(2).toBe(2));
		});
	});

	it('fails an empty And after a Then', async () => {
		const err = await run(EX.steps, (s) => {
			s.given(GIVEN, () => {});
			s.when(WHEN, () => {});
			s.then(THEN, () => expect(1).toBe(1));
			s.and(AND, () => {});
		}).catch((e: Error) => e);
		expect(err).toBeInstanceOf(SpecMismatchError);
		expect((err as Error).message.startsWith('AND the troop has -1 Samoas on hand\n')).toBe(true);
		expect((err as Error).message).toContain('made no assertion');
	});

	it('does not check an And after a Given', async () => {
		const plain = (keyword: 'Given' | 'And' | 'When' | 'Then', text: string) =>
			({ keyword, text, values: [], pattern: text, slots: [] }) as const;
		const steps = [plain('Given', 'a'), plain('And', 'b'), plain('When', 'c'), plain('Then', 'd')];
		await run(steps, (s) => {
			s.given('a', () => {});
			s.and('b', () => {});
			s.when('c', () => {});
			s.then('d', () => expect(1).toBe(1));
		});
	});

	it('passes an async Then that awaits an assertion', async () => {
		await run(EX.steps, (s) => {
			s.given(GIVEN, () => {});
			s.when(WHEN, () => {});
			s.then(THEN, async () => {
				await expect(Promise.resolve(1)).resolves.toBe(1);
			});
			s.and(AND, async () => {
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

describe('slots', () => {
	it('passes each named value, and marks the values in its slot read', async () => {
		const facts: StepFacts[] = [];
		const seen: unknown[] = [];
		await runSteps(
			bindSteps(EX.steps, (s) => {
				s.given(GIVEN, ({ boxes }) => seen.push(boxes));
				s.when(WHEN, (_, { values }) => seen.push(values.length));
				s.then(THEN, (_, step) => expect(step.text).toBe('the booking is pending'));
				s.and(AND, ({ left }) => expect(left).toBe(-1));
			}),
			facts
		);
		expect(seen).toEqual([20, 1]);
		expect(facts.map((f) => f.values_read)).toEqual([[0], [], [], [0]]);
	});

	it('reads a cell slot holding several values as all of them, and a bare word as none', async () => {
		const step = {
			keyword: 'Then',
			text: '2026-03-02 has the slots 09:00, 10:00 and is open',
			values: ['2026-03-02', '09:00', '10:00'],
			pattern: '{} has the slots {} and is {}',
			slots: [
				{ value: '2026-03-02', reads: [0] },
				{ value: '09:00, 10:00', reads: [1, 2] },
				{ value: 'open', reads: [] }
			]
		} as const;
		const facts: StepFacts[] = [];
		await runSteps(
			bindSteps([step], (s) =>
				s.then('{date} has the slots {slots} and is {state}', ({ slots, state }) => {
					expect(slots).toBe('09:00, 10:00');
					expect(state).toBe('open');
				})
			),
			facts
		);
		expect(facts[0].values_read).toEqual([1, 2]);
	});
});

describe('step facts', () => {
	it('records assertions and values read per step, through parameter destructuring', async () => {
		const facts: StepFacts[] = [];
		await runSteps(
			bindSteps(EX.steps, (s) => {
				s.given(GIVEN, (_, { values: [boxes] }) => void boxes);
				s.when(WHEN, () => {});
				s.then(THEN, () => {
					expect(1).toBe(1);
					expect(2).toBe(2);
				});
				s.and(AND, () => expect(-1).toBe(-1));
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
				s.given(GIVEN, () => {});
				s.when(WHEN, (_, { values }) => {
					throw new Error(`boom ${values[0]}`);
				});
				s.then(THEN, () => expect(1).toBe(1));
				s.and(AND, () => expect(1).toBe(1));
			}),
			facts
		).catch(() => {});
		expect(facts.map((f) => [f.outcome, f.values_read])).toEqual([
			['passed', []],
			['failed', [0]]
		]);
	});
});
