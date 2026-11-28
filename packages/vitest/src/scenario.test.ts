import { beforeEach, describe, expect, it, vi } from 'vitest';

// Capture what scenario() registers instead of running it as a real test.
const registered: Array<{ name: string; body: () => Promise<void> }> = [];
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
		{ keyword: 'When', text: 'a shopper buys 1 thing', values: [1] },
		{ keyword: 'Then', text: 'the cart has 1 thing', values: [] }
	],
	rows: [
		{ id: 'a', values: {}, steps: [{ keyword: 'Then', text: 'row a', values: [] }] },
		{ id: 'b', values: {}, steps: [{ keyword: 'Then', text: 'row b', values: [] }] }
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
			s.when(() => ran++);
			s.then(() => expect(++ran).toBe(2));
		});
		expect(registered.map((r) => r.name)).toEqual(['SHOP-001@85fe: Buying one thing']);
		await registered[0].body();
		expect(ran).toBe(2);
	});

	it('keeps the pinned name and fails without running steps when the spec moved', async () => {
		let ran = 0;
		scenario(SINGLE, '0000', (s) => {
			s.when(() => ran++);
			s.then(() => ran++);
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
			s.then(() => void row);
		});
		expect(registered.map((r) => r.name)).toEqual([
			'SHOP-001a@0000: Buying one thing (row a)',
			'SHOP-001b@0000: Buying one thing (row b)'
		]);
		for (const r of registered) await expect(r.body()).rejects.toBeInstanceOf(SpecMismatchError);
	});
});
