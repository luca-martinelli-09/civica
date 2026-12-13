// node --test src/lib/format.test.ts (npm run test:unit)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { overwriteGetLocale } from './paraglide/runtime.js';
import { date, dateTime } from './format.ts';

const cases = {
	it: ['12 dic 2026', '2 mag 2026, 18:05'],
	en: ['12 Dec 2026', '2 May 2026, 6:05 PM'],
	de: ['12. Dez. 2026', '2. Mai 2026, 18:05']
};

for (const [locale, [day, at]] of Object.entries(cases)) {
	test(`date e dateTime in ${locale}`, () => {
		overwriteGetLocale(() => locale as 'it');
		// gli spazi del giorno sono indivisibili: qui si confrontano come spazi
		const plain = (s: string) => s.replace(/\u00a0/g, ' ');
		assert.equal(plain(date('2026-12-12')), day);
		assert.equal(plain(dateTime(new Date(2026, 4, 2, 18, 5))), at);
		assert.doesNotMatch(date('2026-12-12'), / /);
	});
}
