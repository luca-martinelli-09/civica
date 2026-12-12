// node --test src/lib/ics.test.ts (npm run test:unit)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { icsFile } from './ics.ts';

const now = new Date('2026-12-01T10:00:00Z');

test("con l'orario in UTC, testo protetto e righe CRLF", () => {
	const f = icsFile(
		{
			uid: 'AB12@prenotazioni',
			title: 'Campo, turno; serale',
			starts_at: '2026-12-15T17:00:00Z',
			ends_at: '2026-12-15T18:30:00Z',
			location: 'Via Roma 1\nSona'
		},
		now
	);
	assert.ok(f.startsWith('BEGIN:VCALENDAR\r\n'));
	assert.ok(f.includes('\r\nDTSTART:20261215T170000Z\r\nDTEND:20261215T183000Z\r\n'));
	assert.ok(f.includes('SUMMARY:Campo\\, turno\\; serale'));
	assert.ok(f.includes('LOCATION:Via Roma 1\\nSona'));
	assert.ok(f.includes('DTSTAMP:20261201T100000Z'));
	assert.ok(!f.includes('DESCRIPTION'));
});

test('tutto il giorno: date senza ora', () => {
	const start = new Date(2026, 11, 20);
	const end = new Date(2026, 11, 21);
	const f = icsFile(
		{
			uid: 'x',
			title: 'Festa',
			starts_at: start.toISOString(),
			ends_at: end.toISOString(),
			allDay: true
		},
		now
	);
	assert.ok(f.includes('DTSTART;VALUE=DATE:20261220\r\nDTEND;VALUE=DATE:20261221'));
});
