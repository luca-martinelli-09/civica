// node --test src/lib/revenue.test.ts (npm run test:unit)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { toCents } from './revenue.ts';

test('euro in centesimi', () => {
	assert.equal(toCents(12.5), 1250);
	assert.equal(toCents('12,50'), 1250);
	assert.equal(toCents('19.99'), 1999);
	assert.equal(toCents(-3.1), -310);
	assert.equal(toCents(''), 0);
	assert.equal(toCents(null), 0);
	assert.equal(toCents(undefined), 0);
	assert.equal(toCents('abc'), 0);
});
