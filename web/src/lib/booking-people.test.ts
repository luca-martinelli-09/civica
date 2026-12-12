// node --test src/lib/booking-people.test.ts (npm run test:unit)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
	GUEST,
	MEMBER,
	PEOPLE_MAX,
	attendeesOf,
	companion,
	fit,
	participantsOf
} from './booking-people.ts';

test('gli altri sono le persone meno chi prenota: si aggiungono ospiti, si tolgono in fondo', () => {
	const two = fit([], 3);
	assert.equal(two.length, 2);
	assert.ok(two.every((c) => c.who === GUEST));
	const kept = [{ ...companion(), who: MEMBER, number: 7, last: 'Rossi' }, companion()];
	assert.equal(fit(kept, 3), kept, 'stesso numero: stesso elenco');
	assert.deepEqual(fit(kept, 2), [kept[0]]);
	assert.deepEqual(fit(kept, 1), []);
	assert.deepEqual(fit(kept, 0), []);
	assert.equal(fit([], 500).length, PEOPLE_MAX - 1);
});

test('partecipanti: familiari col loro id, soci con tessera e cognome, ospiti no', () => {
	const list = [
		{ ...companion(), who: MEMBER, number: 12, last: ' Bianchi ' },
		companion(),
		{ ...companion(), who: 'p-2' }
	];
	assert.deepEqual(participantsOf(list), [
		{ member_number: 12, last_name: 'Bianchi' },
		{ person_id: 'p-2' }
	]);
	assert.deepEqual(participantsOf([companion()]), []);
});

test('nomi per il modulo: chi prenota per primo, il familiare col suo nome', () => {
	const family = [{ id: 'p-2', first_name: 'Anna', last_name: 'Verdi' }];
	const list = [
		{ ...companion(), who: 'p-2', answers: { taglia: 'S' } },
		{ ...companion(), first: ' Ugo ', last: 'Neri' },
		{ ...companion(), who: MEMBER, number: 3, first: 'Lia', last: 'Bassi' }
	];
	assert.deepEqual(
		attendeesOf({ first: 'Marco', last: 'Verdi', answers: { taglia: 'M' } }, list, family),
		[
			{ first_name: 'Marco', last_name: 'Verdi', answers: { taglia: 'M' } },
			{ first_name: 'Anna', last_name: 'Verdi', answers: { taglia: 'S' } },
			{ first_name: 'Ugo', last_name: 'Neri', answers: {} },
			{ first_name: 'Lia', last_name: 'Bassi', answers: {} }
		]
	);
});
