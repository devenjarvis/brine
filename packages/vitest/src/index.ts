/**
 * @exemplar/vitest: Given/When/Then for Vitest, driven by modules that
 * `exemplar gen ts` generates from a spec.
 *
 *   scenario(PICK_INV_002, '97c8', (s) => {
 *     s.given('the troop has {boxes} Samoas on hand', ({ boxes }) => seedTroop({ samoas: boxes }));
 *     s.when('a parent books {boxes} Samoas', async ({ boxes }) => (res = await book({ samoas: boxes })));
 *     s.then('the booking is {status}', ({ status }) => expect(res.body.status).toBe(status));
 *     s.and('the troop has {left} Samoas on hand', ({ left }) => expect(inventory().samoas).toBe(left));
 *   });
 *
 * - Each `s.given/when/then/and/but` binds to the spec's next step, in order.
 *   Calling them out of order, or leaving a step unwritten, fails the test: a
 *   test can't silently skip the Then.
 * - The first argument is the step's own words, with `{name}` where the spec
 *   has a typed value (or, in a Scenario Outline, a `<placeholder>`). They must
 *   match the spec's step, so the test reads like the spec and can't drift from
 *   it; a reworded step fails with a SpecMismatchError until the test is
 *   reviewed. The step function gets each `{name}`'s value by name (typed:
 *   destructuring a name the text doesn't have is a compile error), and the
 *   step itself (`keyword`, `text`, `values`) second.
 * - The second argument pins the spec version the test was written against
 *   (the hash `exemplar show` / `exemplar scaffold` print). The test is named
 *   `<ID>@<pinned hash>: <title>`, so `exemplar gate` reports it `stale` when the
 *   spec has moved on. It also fails with a SpecMismatchError until the test is
 *   reviewed against the spec and re-pinned. The pin is never taken from the
 *   generated module, so regenerating cannot silently re-version a test.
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
 * - Each step's `values` is a Proxy that notes which values the test read
 *   (by index: `values[0]`, destructuring `({ values: [boxes] })`, spreading,
 *   iterating). Reading `values.length` reads none.
 * - Results: with `EXEMPLAR_RESULTS_DIR` set, each case writes one record (a
 *   JSON line, the format `exemplar gate` and `exemplar seal` read) to its own
 *   `.jsonl` file there (`<file>--<case>--<pid>-<thread>.jsonl`, never
 *   replacing another record): the case, its pin, the test file relative to the
 *   project root (the nearest `exemplar.toml` at or above the working
 *   directory), the outcome, and each step's facts (assertions made, values it
 *   has, values read), with `EXEMPLAR_RUN_ID` as its `run`.
 *   `exemplar run -- npx vitest run` sets both. A relative directory is taken
 *   from the project root.
 */

import { expect, it, type TestOptions } from 'vitest';

export type Value = string | number;
export type Keyword = 'Given' | 'When' | 'Then' | 'And' | 'But';

export interface StepSpec {
	readonly keyword: Keyword;
	readonly text: string;
	readonly values: readonly Value[];
	/** The step's words with `{}` for each slot; a test writes them with a name in each `{}`. */
	readonly pattern: string;
	/** One per `{}` in `pattern`, in order. */
	readonly slots: readonly SlotSpec[];
}

/** What a `{name}` in a test's step text reads. */
export interface SlotSpec {
	/** The typed value; for a placeholder, its row's cell (typed when the whole cell is one value, else its text). */
	readonly value: Value;
	/** The indexes in `values` that this slot holds: reading the slot reads them. */
	readonly reads: readonly number[];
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

/** The `{name}`s in a step's text: `'the {time} slot has {seats} seats'` -> `'time' | 'seats'`. */
export type SlotNames<T extends string> = T extends `${string}{${infer Name}}${infer Rest}` ? Name | SlotNames<Rest> : never;

/** A step's values, by the names its text gives them. */
export type Slots<T extends string> = { readonly [K in SlotNames<T>]: Value };

/** The step itself: its words as in the spec (row cells filled in), and its typed values in order. */
export interface StepContext {
	readonly keyword: Keyword;
	readonly text: string;
	readonly values: readonly Value[];
}

export type StepFn<T extends string = string> = (slots: Slots<T>, step: StepContext) => unknown | Promise<unknown>;

export interface Steps {
	given<T extends string>(text: T, fn: StepFn<T>): void;
	when<T extends string>(text: T, fn: StepFn<T>): void;
	then<T extends string>(text: T, fn: StepFn<T>): void;
	and<T extends string>(text: T, fn: StepFn<T>): void;
	but<T extends string>(text: T, fn: StepFn<T>): void;
}

/** A step function bound to its spec step, with the names the test gave its slots. */
export interface BoundStep {
	readonly step: StepSpec;
	readonly fn: StepFn;
	readonly names: readonly string[];
}

type Method = keyof Steps;

const METHOD_FOR: Record<Keyword, Method> = { Given: 'given', When: 'when', Then: 'then', And: 'and', But: 'but' };

/** The name the gate matches: `PICK-LEAD-001a@edbb: Title (row a)`. `hash` is the pinned hash. */
export function testName(example: ExampleSpec, hash: string, row?: RowSpec): string {
	const suffix = row ? ` (row ${row.id})` : '';
	return `${example.id}${row?.id ?? ''}@${hash}: ${example.title}${suffix}`;
}

export class SpecMismatchError extends Error {
	override name = 'SpecMismatchError';
}

/** Fails when the hash a test pinned is not the spec's current hash. */
export function checkPinned(example: ExampleSpec, pinned: string): void {
	if (pinned !== example.hash) {
		throw new SpecMismatchError(
			`${example.id}: the spec changed since this test was written (pinned ${pinned}, current ${example.hash}). ` +
				`Review the test against the spec (\`exemplar checklist ${example.id}\`), then re-pin it to '${example.hash}'.`
		);
	}
}

const SLOT = /\{([^{}]*)\}/g;
const NAME = /^[A-Za-z_$][A-Za-z0-9_$]*$/;

/** The `{}`-pattern of a test's step text, and the names in it. */
export function parseStepText(text: string): { pattern: string; names: string[] } {
	const names = [...text.matchAll(SLOT)].map((m) => m[1]);
	return { pattern: text.replace(SLOT, '{}'), names };
}

/** The spec's pattern as a test writes it, a `{?}` for each slot still to be named. */
const wanted = (step: StepSpec) => step.pattern.replaceAll('{}', '{?}');

/**
 * Check a test's words for a step against the spec's, and return the slot names.
 * The test must name every slot, once each, and match every other word exactly.
 */
export function checkStepText(step: StepSpec, index: number, text: string): string[] {
	if (typeof text !== 'string') {
		throw new SpecMismatchError(
			`step ${index + 1} needs its words first: s.${METHOD_FOR[step.keyword]}('${wanted(step)}', ...), naming each {?}`
		);
	}
	const { pattern, names } = parseStepText(text);
	const bad = names.find((n) => !NAME.test(n));
	const repeated = names.find((n, i) => names.indexOf(n) !== i);
	const problem =
		pattern !== step.pattern
			? 'its words differ from the spec'
			: bad !== undefined
				? `{${bad}} is not a name (letters, digits, _ and $)`
				: repeated !== undefined
					? `{${repeated}} is used twice`
					: undefined;
	if (problem) {
		throw new SpecMismatchError(
			`step ${index + 1} is "${step.keyword} ${step.text}", but the test's text for it, '${text}', doesn't match: ${problem}.\n` +
				`The test's text is the spec's step with a {name} for each value:\n  '${wanted(step)}'\n` +
				`If the spec changed, review this step's code against its new words before updating them.`
		);
	}
	return names;
}

/** Bind the step functions a test registers to the spec's steps, checking order and words. */
export function bindSteps(steps: readonly StepSpec[], register: (s: Steps) => void): BoundStep[] {
	const bound: BoundStep[] = [];
	const make =
		(method: Method) =>
		(text: string, fn: StepFn): void => {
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
			const names = checkStepText(step, bound.length, text);
			bound.push({ step, fn, names });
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

/** Facts about one step that ran, as reported to the gate. */
export interface StepFacts {
	index: number;
	keyword: Keyword;
	outcome: 'passed' | 'failed';
	/** A Then, or an And/But after the first Then. */
	outcome_step: boolean;
	/** `expect` calls during the step; `null` when the shared counter was reset mid-step (concurrent tests). */
	assertions: number | null;
	/** How many typed values the step has. */
	values: number;
	/** Which of them (by index) the test read, ascending. */
	values_read: number[];
}

const INDEX = /^(0|[1-9][0-9]*)$/;

/**
 * `values`, as a Proxy that adds each index read to `read`. Destructuring and
 * spreading go through the array iterator, which reads indices through the Proxy.
 */
export function trackValues(values: readonly Value[], read: Set<number>): readonly Value[] {
	return new Proxy(values, {
		get(target, prop, receiver) {
			if (typeof prop === 'string' && INDEX.test(prop) && Number(prop) < target.length) read.add(Number(prop));
			return Reflect.get(target, prop, receiver);
		}
	});
}

/**
 * The step's values by the test's names for its slots. Reading a name marks the values in its slot read.
 */
export function trackSlots(step: StepSpec, names: readonly string[], read: Set<number>): Slots<string> {
	const slots: Record<string, Value> = {};
	names.forEach((name, i) => {
		const slot = step.slots[i];
		Object.defineProperty(slots, name, {
			enumerable: true,
			get() {
				for (const r of slot.reads) read.add(r);
				return slot.value;
			}
		});
	});
	return slots;
}

/**
 * Run bound steps in order. A failure names the step and shows how far the scenario got.
 * Each step that runs adds its facts to `facts`, when given.
 */
export async function runSteps(bound: BoundStep[], facts: StepFacts[] = []): Promise<void> {
	let seenThen = false;
	for (let i = 0; i < bound.length; i++) {
		const { step, fn, names } = bound[i];
		if (step.keyword === 'Then') seenThen = true;
		const outcome = seenThen;
		const read = new Set<number>();
		const fact: StepFacts = {
			index: i,
			keyword: step.keyword,
			outcome: 'passed',
			outcome_step: outcome,
			assertions: null,
			values: step.values.length,
			values_read: []
		};
		facts.push(fact);
		const before = expect.getState().assertionCalls;
		const done = () => {
			const after = expect.getState().assertionCalls;
			fact.assertions = after >= before ? after - before : null;
			fact.values_read = [...read].sort((a, b) => a - b);
		};
		try {
			await fn(trackSlots(step, names, read), {
				keyword: step.keyword,
				text: step.text,
				values: trackValues(step.values, read)
			});
			done();
			// A lower count means the shared counter was reset mid-step (concurrent tests): unknown, so don't fail.
			if (outcome && fact.assertions === 0) {
				throw new SpecMismatchError('this step made no assertion: an outcome step must call expect()');
			}
		} catch (err) {
			if (fact.assertions === null) done();
			fact.outcome = 'failed';
			const trail = bound
				.map(({ step: s }, j) => `${j < i ? '  ok   ' : j === i ? '  FAIL ' : '       '}${s.keyword.toUpperCase()} ${s.text}`)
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

function define(
	example: ExampleSpec,
	pinned: string,
	row: RowSpec | undefined,
	steps: readonly StepSpec[],
	register: (s: Steps) => void,
	options?: TestOptions
): void {
	it(testName(example, pinned, row), options ?? {}, async () => {
		const facts: StepFacts[] = [];
		let error: unknown;
		try {
			checkPinned(example, pinned);
			await runSteps(bindSteps(steps, register), facts);
		} catch (err) {
			error = err;
		}
		await report(example, pinned, row, facts, error);
		if (error !== undefined) throw error;
	});
}

/** One case's record: what `exemplar gate` reads (see the README's "Results format"). */
export interface CaseRecord {
	version: 1;
	run: string | null;
	sdk: string;
	case: string;
	example: string;
	row: string | null;
	pin: string;
	title: string;
	file: string;
	outcome: 'passed' | 'failed' | 'skipped';
	message: string;
	at: number;
	steps: StepFacts[];
}

export function caseRecord(
	example: ExampleSpec,
	pinned: string,
	row: RowSpec | undefined,
	file: string,
	facts: StepFacts[],
	error: unknown,
	run: string | null
): CaseRecord {
	return {
		version: 1,
		run,
		sdk: '@exemplar/vitest 0.1.0',
		case: `${example.id}${row?.id ?? ''}`,
		example: example.id,
		row: row?.id ?? null,
		pin: pinned,
		title: example.title,
		file,
		outcome: error === undefined ? 'passed' : 'failed',
		message: error === undefined ? '' : error instanceof Error ? error.message : String(error),
		at: Date.now(),
		steps: facts
	};
}

const written = new Map<string, number>();

// The few Node APIs the results writer uses, typed here rather than through @types/node, so the
// SDK type-checks in projects whose tests compile without Node's types (a Cloudflare Worker's
// tsconfig, say). Loaded only when results are being written.
interface NodeFs {
	existsSync(path: string): boolean;
	mkdirSync(path: string, options: { recursive: true }): unknown;
	writeFileSync(path: string, data: string): void;
	linkSync(existing: string, link: string): void;
	unlinkSync(path: string): void;
	renameSync(from: string, to: string): void;
}
interface NodePath {
	readonly sep: string;
	dirname(path: string): string;
	join(...parts: string[]): string;
	isAbsolute(path: string): boolean;
	relative(from: string, to: string): string;
	resolve(...parts: string[]): string;
}
interface NodeProcess {
	readonly env: { readonly [name: string]: string | undefined };
	readonly pid: number;
	cwd(): string;
}
const nodeProcess = (globalThis as { process?: NodeProcess }).process;
/** `import(id)` of a Node built-in, without needing its type declarations. */
const nodeBuiltin = <T>(id: string): Promise<T> => import(/* @vite-ignore */ id) as Promise<T>;

/** Write the case's record when `EXEMPLAR_RESULTS_DIR` is set (Node only; loaded lazily). */
async function report(
	example: ExampleSpec,
	pinned: string,
	row: RowSpec | undefined,
	facts: StepFacts[],
	error: unknown
): Promise<void> {
	const env = nodeProcess?.env;
	const dirSetting = env?.EXEMPLAR_RESULTS_DIR;
	if (!nodeProcess || !env || !dirSetting) return;
	const fs = await nodeBuiltin<NodeFs>('node:fs');
	const path = await nodeBuiltin<NodePath>('node:path');
	let root = nodeProcess.cwd();
	for (let d = root; ; d = path.dirname(d)) {
		if (fs.existsSync(path.join(d, 'exemplar.toml'))) {
			root = d;
			break;
		}
		if (path.dirname(d) === d) break;
	}
	const testPath = expect.getState().testPath ?? '';
	const file = (path.isAbsolute(testPath) ? path.relative(root, testPath) : testPath).split(path.sep).join('/');
	const record = caseRecord(example, pinned, row, file, facts, error, env.EXEMPLAR_RUN_ID || null);
	const dir = path.resolve(root, dirSetting);
	const { threadId } = await nodeBuiltin<{ threadId: number }>('node:worker_threads');
	// One file per case, never replacing another record: the process and worker thread keep
	// workers (and other test processes) apart, and a second test claiming the same case in the
	// same file gets `~2`.
	let stem = `${file}--${record.case}`.replace(/[^A-Za-z0-9-]/g, '_') + `--${nodeProcess.pid}-${threadId}`;
	const n = (written.get(stem) ?? 0) + 1;
	written.set(stem, n);
	if (n > 1) stem += `~${n}`;
	const tmp = path.join(dir, `.${stem}.${Math.random().toString(36).slice(2)}.tmp`);
	fs.mkdirSync(dir, { recursive: true });
	fs.writeFileSync(tmp, JSON.stringify(record) + '\n');
	// linkSync fails if the name is taken (an exited process with the same ID), unlike renameSync.
	for (let k = 1; ; k++) {
		const target = path.join(dir, k === 1 ? `${stem}.jsonl` : `${stem}.${k}.jsonl`);
		try {
			fs.linkSync(tmp, target);
			fs.unlinkSync(tmp);
			return;
		} catch (e) {
			const code = (e as { code?: string }).code;
			if (code === 'EEXIST') continue;
			// No hard links on this filesystem: check, then rename.
			if (fs.existsSync(target)) continue;
			fs.renameSync(tmp, target);
			return;
		}
	}
}

export interface ScenarioFn {
	/** One test for a single `Example`. */
	(example: ExampleSpec, hash: string, register: (s: Steps) => void, options?: TestOptions): void;
	/** One test per row of an `Examples` table. */
	rows(example: ExampleSpec, hash: string, register: (s: Steps, row: RowSpec) => void, options?: TestOptions): void;
}

export const scenario: ScenarioFn = Object.assign(
	(example: ExampleSpec, hash: string, register: (s: Steps) => void, options?: TestOptions) => {
		if (example.rows) {
			throw new SpecMismatchError(`${example.id} is an Examples table: use scenario.rows()`);
		}
		define(example, hash, undefined, example.steps, register, options);
	},
	{
		rows(example: ExampleSpec, hash: string, register: (s: Steps, row: RowSpec) => void, options?: TestOptions) {
			if (!example.rows) {
				throw new SpecMismatchError(`${example.id} is a single Example: use scenario()`);
			}
			for (const row of example.rows) {
				define(example, hash, row, row.steps, (s) => register(s, row), options);
			}
		}
	}
);
