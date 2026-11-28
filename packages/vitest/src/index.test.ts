import { describe, expect, it } from 'vitest';
import { bindSteps, checkPinned, runSteps, testName, SpecMismatchError, type ExampleSpec } from './index';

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
			s.then(() => seen.push('then'));
			s.and(({ values: [n] }) => seen.push(n));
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
});
