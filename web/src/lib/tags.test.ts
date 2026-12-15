import assert from 'node:assert/strict';
import { test } from 'node:test';
import { addTags } from './tags.ts';

test('i tag si puliscono come li salva l’API', () => {
	assert.deepEqual(addTags([], ' Estate , junior,,'), ['estate', 'junior']);
	assert.deepEqual(addTags(['estate'], 'ESTATE, corsi'), ['estate', 'corsi']);
	assert.deepEqual(addTags(['a'], '   '), ['a']);
});
