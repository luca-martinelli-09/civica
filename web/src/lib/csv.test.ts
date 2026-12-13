// node --test src/lib/csv.test.ts (npm run test:unit)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { safeCell } from './csv.ts';

test('le formule diventano testo', () => {
	assert.equal(safeCell('=HYPERLINK("http://x")'), `'=HYPERLINK("http://x")`);
	assert.equal(safeCell('+39 333'), `'+39 333`);
	assert.equal(safeCell('@SUM(A1)'), `'@SUM(A1)`);
	assert.equal(safeCell('-x'), `'-x`);
});

test('numeri e importi restano numeri', () => {
	assert.equal(safeCell('-12,50'), '-12,50');
	assert.equal(safeCell('1234'), '1234');
	assert.equal(safeCell(-5), '-5');
	assert.equal(safeCell('Quota 2026'), 'Quota 2026');
});
