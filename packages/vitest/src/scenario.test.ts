import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { threadId } from 'node:worker_threads';

// Capture what scenario() registers instead of running it as a real test.
const registered: Array<{ name: string; body: () => Promise<void> }> = [];
// The SDK reports the version it is published as (scripts/set-version.sh keeps them together).
const { version: packageVersion } = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8')) as { version: string };

vi.mock('vitest', async (importOriginal) => ({
	...(await importOriginal<typeof import('vitest')>()),
	it: (name: string, _options: unknown, body: () => Promise<void>) => registered.push({ name, body })
}));

import { scenario, SpecMismatchError, type ExampleSpec } from './index';

const EX = {
	id: 'SHOP-001',
	hash: '85fe',
	feature: 'SHOP',
	spec: 'specs/shop.feature',
	rule: { id: 'R1', text: 'A rule' },
	title: 'Buying one thing',
	layers: ['api'],
	steps: [
		{
			keyword: 'When',
			text: 'a shopper buys 1 thing',
			values: [1],
			pattern: 'a shopper buys {} thing',
			slots: [{ value: 1, reads: [0] }]
		},
		{ keyword: 'Then', text: 'the cart has one thing', values: [], pattern: 'the cart has one thing', slots: [] }
	],
	rows: [
		{
			id: 'a',
			values: { word: 'a' },
			steps: [{ keyword: 'Then', text: 'row a', values: [], pattern: 'row {}', slots: [{ value: 'a', reads: [] }] }]
		},
		{
			id: 'b',
			values: { word: 'b' },
			steps: [{ keyword: 'Then', text: 'row b', values: [], pattern: 'row {}', slots: [{ value: 'b', reads: [] }] }]
		}
	]
} as const satisfies ExampleSpec;

const SINGLE = { ...EX, rows: undefined } as ExampleSpec;

beforeEach(() => {
	registered.length = 0;
});

describe('scenario with a pinned hash', () => {
	it('names the test with the pinned hash and runs when it is current', async () => {
		let ran = 0;
		scenario(SINGLE, '85fe', (s) => {
			s.when('a shopper buys {n} thing', () => void ran++);
			s.then('the cart has one thing', () => expect(++ran).toBe(2));
		});
		expect(registered.map((r) => r.name)).toEqual(['SHOP-001@85fe: Buying one thing']);
		await registered[0].body();
		expect(ran).toBe(2);
	});

	it('keeps the pinned name and fails without running steps when the spec moved', async () => {
		let ran = 0;
		scenario(SINGLE, '0000', (s) => {
			s.when('a shopper buys {n} thing', () => void ran++);
			s.then('the cart has one thing', () => ran++);
		});
		expect(registered[0].name).toBe('SHOP-001@0000: Buying one thing');
		const err = await registered[0].body().catch((e: unknown) => e);
		expect(err).toBeInstanceOf(SpecMismatchError);
		expect((err as Error).message).toMatch(/pinned 0000, current 85fe/);
		expect((err as Error).message).toMatch(/re-pin/);
		expect(ran).toBe(0);
	});

	it('applies the pin to every row', async () => {
		scenario.rows(EX, '0000', (s, row) => {
			s.then('row {word}', () => void row);
		});
		expect(registered.map((r) => r.name)).toEqual([
			'SHOP-001a@0000: Buying one thing (row a)',
			'SHOP-001b@0000: Buying one thing (row b)'
		]);
		for (const r of registered) await expect(r.body()).rejects.toBeInstanceOf(SpecMismatchError);
	});
});

describe('results records', () => {
	let dir = '';
	beforeEach(() => {
		dir = mkdtempSync(join(tmpdir(), 'brine-vitest-'));
		vi.stubEnv('BRINE_RESULTS_DIR', dir);
		vi.stubEnv('BRINE_RUN_ID', 'run-7');
	});
	afterEach(() => {
		vi.unstubAllEnvs();
		rmSync(dir, { recursive: true, force: true });
	});

	const records = () =>
		readdirSync(dir)
			.sort()
			.map((f) => ({ f, lines: readFileSync(join(dir, f), 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l)) }));

	it('writes one record per case with the run, the root-relative file and step facts', async () => {
		scenario(SINGLE, '85fe', (s) => {
			s.when('a shopper buys {n} thing', ({ n }) => void n);
			s.then('the cart has one thing', () => expect(1).toBe(1));
		});
		await registered[0].body();
		const [only, ...rest] = records();
		expect(rest).toEqual([]);
		expect(only.f).toBe(`packages_vitest_src_scenario_test_ts--SHOP-001--${process.pid}-${threadId}.jsonl`);
		expect(only.lines).toHaveLength(1);
		const r = only.lines[0];
		expect({ ...r, at: 0 }).toEqual({
			version: 1,
			run: 'run-7',
			sdk: `brine-test/vitest ${packageVersion}`,
			case: 'SHOP-001',
			example: 'SHOP-001',
			row: null,
			pin: '85fe',
			title: 'Buying one thing',
			file: 'packages/vitest/src/scenario.test.ts',
			outcome: 'passed',
			message: '',
			at: 0,
			steps: [
				{ index: 0, keyword: 'When', outcome: 'passed', outcome_step: false, assertions: 0, values: 1, values_read: [0] },
				{ index: 1, keyword: 'Then', outcome: 'passed', outcome_step: true, assertions: 1, values: 0, values_read: [] }
			]
		});
		expect(r.at).toBeGreaterThan(0);
	});

	it('records a failing case, and every row as its own case', async () => {
		scenario.rows(EX, '0000', (s) => {
			s.then('row {word}', () => expect(1).toBe(1));
		});
		for (const r of registered) await r.body().catch(() => {});
		const got = records().map(({ f, lines: [r] }) => [f, r.case, r.row, r.outcome, r.steps.length]);
		expect(got).toEqual([
			[`packages_vitest_src_scenario_test_ts--SHOP-001a--${process.pid}-${threadId}.jsonl`, 'SHOP-001a', 'a', 'failed', 0],
			[`packages_vitest_src_scenario_test_ts--SHOP-001b--${process.pid}-${threadId}.jsonl`, 'SHOP-001b', 'b', 'failed', 0]
		]);
		expect(records()[0].lines[0].message).toMatch(/pinned 0000, current 85fe/);
	});

	it('never replaces a record already there (another process with the same ID)', async () => {
		const taken = `packages_vitest_src_scenario_test_ts--SHOP-777--${process.pid}-${threadId}`;
		writeFileSync(join(dir, `${taken}.jsonl`), 'earlier\n');
		scenario({ ...SINGLE, id: 'SHOP-777' }, '85fe', (s) => {
			s.when('a shopper buys {n} thing', ({ n }) => void n);
			s.then('the cart has one thing', () => expect(1).toBe(1));
		});
		await registered[registered.length - 1].body();
		expect(readdirSync(dir).sort()).toEqual([`${taken}.2.jsonl`, `${taken}.jsonl`]);
		expect(readFileSync(join(dir, `${taken}.jsonl`), 'utf8')).toBe('earlier\n');
	});

	it('writes nothing without BRINE_RESULTS_DIR', async () => {
		vi.stubEnv('BRINE_RESULTS_DIR', '');
		scenario(SINGLE, '85fe', (s) => {
			s.when('a shopper buys {n} thing', () => {});
			s.then('the cart has one thing', () => expect(1).toBe(1));
		});
		await registered[0].body();
		expect(readdirSync(dir)).toEqual([]);
	});
});
