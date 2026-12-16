import assert from 'node:assert/strict';
import { test } from 'node:test';
import { contrast, tones } from './site-theme.ts';

test('ogni colore principale si legge, nel chiaro e nello scuro', () => {
	for (const accent of ['#1f45b4', '#f5d000', '#ffffff', '#000000', '#c8102e', '#0a7d5a']) {
		const { light, dark } = tones(accent);
		// come testo sulle superfici, e sotto il testo dei pulsanti
		assert.ok(contrast(light, '#dcd2b9') >= 4.5, `${accent} chiaro ${light}`);
		assert.ok(contrast(light, '#ffffff') >= 4.5);
		assert.ok(contrast(dark, '#40382f') >= 4.5, `${accent} scuro ${dark}`);
		assert.ok(contrast(dark, '#10100e') >= 4.5);
	}
});

test('un colore già leggibile resta com’è', () => {
	assert.equal(tones('#1f45b4').light, '#1f45b4');
});
