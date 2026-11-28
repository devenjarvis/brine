/**
 * @exemplar/vitest: Given/When/Then for Vitest, driven by modules that
 * `exemplar gen ts` generates from a spec.
 *
 *   scenario(PICK_INV_002, (s) => {
 *     s.given(() => seedTroop({ samoas: 20 }));
 *     s.when(async ({ values: [boxes] }) => (res = await book({ samoas: boxes })));
 *     s.then(() => expect(res.status).toBe(201));
 *     s.and(({ values: [onHand] }) => expect(inventory().samoas).toBe(onHand));
 *   });
 *
 * - Each `s.given/when/then/and/but` binds to the spec's next step, in order,
 *   and gets that step's typed values. Calling them out of order, or leaving a
 *   step unwritten, fails the test: a test can't silently skip the Then.
 * - The test is named `<ID>@<hash>: <title>` so `exemplar gate` can match it.
 * - A failing step's error starts with the step's own words.
 * - An outcome step (a Then, and every And/But after the first Then) must
 *   assert: if no `expect` ran during it, the test fails with a
 *   SpecMismatchError. Given/When steps, and And/But before the first Then, are
 *   not checked. The check reads Vitest's `expect.getState().assertionCalls`
 *   before and after the step; it counts every `expect(...)` call, including
 *   `expect.soft` and `expect(...).resolves/.rejects`, which register when
 *   `expect()` is called. Limit: that counter is global state shared by the
 *   worker, so under `test.concurrent` (tests interleaving in one file) another
 *   test's assertions can be counted (an empty step may then pass) and Vitest
 *   resets the counter when a concurrent test starts (the check is skipped if
 *   the counter went down). Assertions made via a test-local `expect` from the
 *   test context are not seen. Use sequential tests for a reliable check.
 */

import { expect, it, type TestOptions } from 'vitest';

export type Value = string | number;
export type Keyword = 'Given' | 'When' | 'Then' | 'And' | 'But';

export interface StepSpec {
	readonly keyword: Keyword;
	readonly text: string;
	readonly values: readonly Value[];
}

export interface RowSpec {
	readonly id: string;
	readonly values: { readonly [column: string]: Value };
	readonly steps: readonly StepSpec[];
}

export interface ExampleSpec {
	readonly id: string;
	readonly hash: string;
	readonly feature: string;
	readonly spec: string;
	readonly rule: { readonly id: string; readonly text: string };
	readonly title: string;
	readonly layers: readonly string[];
	readonly steps: readonly StepSpec[];
	readonly rows?: readonly RowSpec[];
}

export type StepFn = (step: StepSpec) => unknown | Promise<unknown>;

export interface Steps {
	given(fn: StepFn): void;
	when(fn: StepFn): void;
	then(fn: StepFn): void;
	and(fn: StepFn): void;
	but(fn: StepFn): void;
}

type Method = keyof Steps;

const METHOD_FOR: Record<Keyword, Method> = { Given: 'given', When: 'when', Then: 'then', And: 'and', But: 'but' };

/** The name the gate matches: `PICK-LEAD-001a@edbb: Title (row a)`. */
export function testName(example: ExampleSpec, row?: RowSpec): string {
	const suffix = row ? ` (row ${row.id})` : '';
	return `${example.id}${row?.id ?? ''}@${example.hash}: ${example.title}${suffix}`;
}

export class SpecMismatchError extends Error {
	override name = 'SpecMismatchError';
}

/** Bind the step functions a test registers to the spec's steps, checking order. */
export function bindSteps(steps: readonly StepSpec[], register: (s: Steps) => void): Array<[StepSpec, StepFn]> {
	const bound: Array<[StepSpec, StepFn]> = [];
	const make =
		(method: Method) =>
		(fn: StepFn): void => {
			const step = steps[bound.length];
			if (!step) {
				throw new SpecMismatchError(
					`s.${method}() has no matching step: the spec has ${steps.length} step(s). Regenerate the test from the spec.`
				);
			}
			const expected = METHOD_FOR[step.keyword];
			if (expected !== method) {
				throw new SpecMismatchError(
					`step ${bound.length + 1} is "${step.keyword} ${step.text}", so it needs s.${expected}(), not s.${method}()`
				);
			}
			bound.push([step, fn]);
		};
	register({ given: make('given'), when: make('when'), then: make('then'), and: make('and'), but: make('but') });
	if (bound.length < steps.length) {
		const missing = steps
			.slice(bound.length)
			.map((s) => `  ${s.keyword} ${s.text}`)
			.join('\n');
		throw new SpecMismatchError(`${steps.length - bound.length} step(s) have no code yet:\n${missing}`);
	}
	return bound;
}

/** Run bound steps in order. A failure names the step and shows how far the scenario got. */
export async function runSteps(bound: Array<[StepSpec, StepFn]>): Promise<void> {
	let seenThen = false;
	for (let i = 0; i < bound.length; i++) {
		const [step, fn] = bound[i];
		if (step.keyword === 'Then') seenThen = true;
		const outcome = seenThen;
		try {
			const before = expect.getState().assertionCalls;
			await fn(step);
			// A lower count means the shared counter was reset mid-step (concurrent tests): unknown, so don't fail.
			if (outcome && expect.getState().assertionCalls === before) {
				throw new SpecMismatchError('this step made no assertion: an outcome step must call expect()');
			}
		} catch (err) {
			const trail = bound
				.map(([s], j) => `${j < i ? '  ok   ' : j === i ? '  FAIL ' : '       '}${s.keyword.toUpperCase()} ${s.text}`)
				.join('\n');
			if (err instanceof Error) {
				// Keep the original error (and its stack and diff); lead with the step's own words.
				err.message = `${step.keyword.toUpperCase()} ${step.text}\n${err.message}\n\n${trail}`;
				throw err;
			}
			// Assigned, not the ES2022 `{ cause }` option, so it type-checks for ES2021 targets too.
			throw Object.assign(new Error(`${step.keyword.toUpperCase()} ${step.text}\n${String(err)}\n\n${trail}`), {
				cause: err
			});
		}
	}
}

function define(name: string, steps: readonly StepSpec[], register: (s: Steps) => void, options?: TestOptions): void {
	it(name, options ?? {}, async () => {
		await runSteps(bindSteps(steps, register));
	});
}

export interface ScenarioFn {
	/** One test for a single `Example`. */
	(example: ExampleSpec, register: (s: Steps) => void, options?: TestOptions): void;
	/** One test per row of an `Examples` table. */
	rows(example: ExampleSpec, register: (s: Steps, row: RowSpec) => void, options?: TestOptions): void;
}

export const scenario: ScenarioFn = Object.assign(
	(example: ExampleSpec, register: (s: Steps) => void, options?: TestOptions) => {
		if (example.rows) {
			throw new SpecMismatchError(`${example.id} is an Examples table: use scenario.rows()`);
		}
		define(testName(example), example.steps, register, options);
	},
	{
		rows(example: ExampleSpec, register: (s: Steps, row: RowSpec) => void, options?: TestOptions) {
			if (!example.rows) {
				throw new SpecMismatchError(`${example.id} is a single Example: use scenario()`);
			}
			for (const row of example.rows) {
				define(testName(example, row), row.steps, (s) => register(s, row), options);
			}
		}
	}
);
