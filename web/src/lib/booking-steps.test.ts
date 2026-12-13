// node --test src/lib/booking-steps.test.ts (npm run test:unit)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
	clearDraft,
	controlId,
	draftKey,
	firstBlocked,
	guardianAsk,
	issuesOf,
	loadDraft,
	saveDraft,
	stepOfSlug,
	stepShown,
	stepSlug,
	stepsFor,
	type BookingState
} from './booking-steps.ts';

test('passi: «Quando», «Chi» e «Dati» solo se servono, il riepilogo sempre', () => {
	assert.deepEqual(stepsFor({ when: true, who: true, details: true }), [
		'when',
		'who',
		'details',
		'confirm'
	]);
	// una data sola già scelta, nessuno da descrivere, niente da chiedere
	assert.deepEqual(stepsFor({ when: false, who: false, details: false }), ['confirm']);
	assert.deepEqual(stepsFor({ when: false, who: true, details: false }), ['who', 'confirm']);
});

test("passo dall'URL: quello chiesto, o il successivo se non serve più, o il primo", () => {
	const steps = stepsFor({ when: true, who: true, details: false });
	assert.equal(stepShown(null, steps), 'when');
	assert.equal(stepShown('who', steps), 'who');
	assert.equal(stepShown('details', steps), 'confirm');
	assert.equal(stepShown('when', ['who', 'confirm']), 'who');
	assert.equal(stepOfSlug(stepSlug('details')), 'details');
	assert.equal(stepOfSlug('boh'), null);
});

test('si torna al primo passo che ha ancora qualcosa che manca', () => {
	const steps = stepsFor({ when: true, who: true, details: true });
	const blocked = (s: string) => s === 'who';
	assert.equal(firstBlocked('confirm', steps, blocked), 'who');
	assert.equal(firstBlocked('when', steps, blocked), null);
	assert.equal(
		firstBlocked('confirm', steps, () => false),
		null
	);
});

const base = (over: Partial<BookingState> = {}): BookingState => ({
	picked: '2026-12-19T17:00:00Z',
	party: 2,
	partyMin: 1,
	partyMax: 4,
	tickets: null,
	form: { attendees: false, fields: [] },
	bookerNamed: true,
	booker: { first: 'Anna', last: 'Rossi', answers: {} },
	companions: [],
	answers: {},
	contact: { first: 'Anna', last: 'Rossi', email: 'anna@example.org' },
	...over
});

test('«Quando»: serve un orario', () => {
	assert.deepEqual(issuesOf('when', base()), {});
	assert.deepEqual(issuesOf('when', base({ picked: null })), { slot: 'pick' });
});

test('«Chi»: persone fra il minimo e il massimo, o la somma delle tariffe', () => {
	assert.deepEqual(issuesOf('who', base()), {});
	assert.deepEqual(issuesOf('who', base({ party: 5 })), { party: 'range' });
	assert.deepEqual(issuesOf('who', base({ party: null })), { party: 'range' });
	assert.deepEqual(issuesOf('who', base({ party: 1.5 })), { party: 'range' });
	assert.deepEqual(issuesOf('who', base({ partyMax: null, party: 40 })), {});
	const tickets = [
		{ code: 'intero', quantity: 0 },
		{ code: 'ridotto', quantity: null }
	];
	assert.deepEqual(issuesOf('who', base({ tickets })), { tickets: 'range' });
	tickets[0].quantity = 3;
	assert.deepEqual(issuesOf('who', base({ tickets })), {});
});

test('«Chi»: nomi e campi per persona se il modulo li chiede, tessera e cognome dei soci', () => {
	const form = {
		attendees: true,
		fields: [
			{ key: 'taglia', required: true, scope: 'attendee' },
			{ key: 'note', required: true, scope: 'order' }
		]
	};
	const guest = { who: 'guest', number: null, first: '', last: '', answers: {} };
	const member = { who: 'member', number: null, first: 'Bea', last: '', answers: { taglia: 'M' } };
	assert.deepEqual(
		issuesOf(
			'who',
			base({ form, booker: { first: '', last: 'Rossi', answers: {} }, companions: [guest, member] })
		),
		{
			'people.0.first': 'required',
			'people.0.answers.taglia': 'required',
			'people.1.first': 'required',
			'people.1.last': 'required',
			'people.1.answers.taglia': 'required',
			'people.2.number': 'required',
			'people.2.last': 'required'
		}
	);
	// nel portale chi prenota è la persona scelta: il suo nome non si chiede
	assert.deepEqual(
		issuesOf(
			'who',
			base({ form, bookerNamed: false, booker: { first: '', last: '', answers: { taglia: 'L' } } })
		),
		{}
	);
	// senza i nomi del modulo un socio vuole comunque tessera e cognome
	assert.deepEqual(
		issuesOf('who', base({ companions: [{ ...member, number: 12, last: 'Bianchi' }] })),
		{}
	);
	assert.deepEqual(issuesOf('who', base({ companions: [member] })), {
		'people.1.number': 'required',
		'people.1.last': 'required'
	});
});

test('«Dati»: nome, cognome ed email validi, e i campi obbligatori della prenotazione', () => {
	const form = {
		attendees: false,
		fields: [
			{ key: 'note', required: false },
			{ key: 'privacy', required: true, scope: 'order' }
		]
	};
	assert.deepEqual(
		issuesOf('details', base({ form, contact: { first: ' ', last: 'Rossi', email: 'anna@' } })),
		{ first_name: 'required', email: 'email', 'answers.privacy': 'required' }
	);
	assert.deepEqual(issuesOf('details', base({ form, answers: { privacy: true } })), {});
	// una spunta obbligatoria tolta manca come un campo vuoto
	assert.deepEqual(issuesOf('details', base({ form, answers: { privacy: false } })), {
		'answers.privacy': 'required'
	});
	// nel portale non ci sono recapiti da chiedere
	assert.deepEqual(issuesOf('details', base({ contact: null })), {});
	assert.deepEqual(issuesOf('confirm', base({ picked: null })), {});
});

const memory = () => {
	const data = new Map<string, string>();
	return {
		data,
		getItem: (k: string) => data.get(k) ?? null,
		setItem: (k: string, v: string) => void data.set(k, v),
		removeItem: (k: string) => void data.delete(k)
	};
};

test('bozza: si salva e si ritrova per gli stessi spazi, poi si toglie', () => {
	const store = memory();
	const key = draftKey(['b', 'a']);
	assert.equal(key, draftKey(['a', 'b']));
	const draft = {
		space: 'a',
		picked: '2026-12-19T17:00:00Z',
		party: 3,
		companions: [{ who: 'guest' }]
	};
	saveDraft(store, key, draft);
	assert.deepEqual(
		loadDraft(store, key, { space: '', picked: null, party: 1, companions: [] }),
		draft
	);
	clearDraft(store, key);
	assert.equal(loadDraft(store, key, { space: '' }), null);
});

test('bozza: rovinata, di un’altra versione o coi tipi sbagliati non si usa', () => {
	const store = memory();
	store.setItem('k', '{rotta');
	assert.equal(loadDraft(store, 'k', { party: 1 }), null);
	store.setItem('k', JSON.stringify({ v: 99, draft: { party: 2 } }));
	assert.equal(loadDraft(store, 'k', { party: 1 }), null);
	store.setItem(
		'k',
		JSON.stringify({
			v: 1,
			draft: { party: '2', picked: 5, day: '2026-12-19', tickets: {}, who: null }
		})
	);
	assert.deepEqual(
		loadDraft(store, 'k', { party: 1, picked: null, day: '', tickets: [], who: { first: '' } }),
		{ day: '2026-12-19' }
	);
	// uno storage che rifiuta di scrivere non rompe la pagina
	const full = {
		...memory(),
		setItem: () => {
			throw new Error('quota');
		}
	};
	assert.doesNotThrow(() => saveDraft(full, 'k', { party: 1 }));
});

test('il controllo di ogni chiave, come lo chiamano i componenti', () => {
	const ids = { party: 'pb-party', tickets: 'pb-tickets', people: 'pb-people', contact: 'pb' };
	const mates = [{ who: 'guest' }, { who: 'member' }];
	assert.equal(controlId('party', ids, mates), 'pb-party');
	assert.equal(controlId('tickets', ids, mates), 'pb-tickets');
	assert.equal(controlId('first_name', ids, mates), 'pb-first-name');
	assert.equal(controlId('email', ids, mates), 'pb-email');
	assert.equal(controlId('answers.note', ids, mates), 'pb-people-note');
	assert.equal(controlId('people.0.first', ids, mates), 'pb-people-0-first');
	assert.equal(controlId('people.0.answers.taglia', ids, mates), 'pb-people-0-taglia');
	assert.equal(controlId('people.1.last', ids, mates), 'pb-people-2-guest-last');
	assert.equal(controlId('people.2.last', ids, mates), 'pb-people-3-last');
	assert.equal(controlId('people.2.number', ids, mates), 'pb-people-3-number');
	assert.equal(controlId('slot', ids, mates), 'slot');
	assert.equal(controlId('person_id', ids, mates), 'pb-who');
	assert.equal(controlId('declaration', ids, mates), 'pb-declaration');
	assert.equal(controlId('consents.k1.n1', ids, mates), 'pb-consent-k1-n1');
});

test('portale, minori: chi non firma, consensi e dichiarazione', () => {
	const guardian = { unsigned: false, consents: { 'k1.n1': false }, declaration: false };
	assert.deepEqual(issuesOf('who', base({ guardian: { ...guardian, unsigned: true } })), {
		person_id: 'guardian'
	});
	assert.deepEqual(issuesOf('details', base({ guardian })), {
		'consents.k1.n1': 'required',
		declaration: 'required'
	});
	assert.deepEqual(
		issuesOf(
			'details',
			base({ guardian: { unsigned: false, consents: { 'k1.n1': true }, declaration: null } })
		),
		{}
	);
});

test('portale, minori: cosa chiedere secondo la regola, i tutori e le informative', () => {
	const minor = (over = {}) => ({
		person_id: 'k1',
		can_sign: true,
		other_guardian: false,
		missing_notices: [] as string[],
		...over
	});
	const needs = (rule: string, minors: ReturnType<typeof minor>[]) => ({
		guardian_signature_rule: rule,
		notices: [
			{ id: 'n1', guardian_signature_rule: 'one' },
			{ id: 'n2', guardian_signature_rule: 'one_with_declaration' }
		],
		minors
	});
	// un adulto, o un minore che non partecipa: niente da chiedere
	const nothing = { minors: [], unsigned: [], consents: [], declaration: false, awaiting: false };
	assert.deepEqual(guardianAsk(null, ['a']), nothing);
	assert.deepEqual(guardianAsk(needs('both', [minor({ other_guardian: true })]), ['a']), nothing);
	// i consensi che mancano, per persona
	assert.deepEqual(
		guardianAsk(needs('one', [minor({ missing_notices: ['n1'] })]), ['a', 'k1']).consents,
		[{ person: 'k1', notice: 'n1' }]
	);
	// la dichiarazione solo con un altro tutore, per la regola dello spazio o di un'informativa
	assert.equal(guardianAsk(needs('one_with_declaration', [minor()]), ['k1']).declaration, false);
	assert.equal(
		guardianAsk(needs('one_with_declaration', [minor({ other_guardian: true })]), ['k1'])
			.declaration,
		true
	);
	assert.equal(
		guardianAsk(needs('one', [minor({ other_guardian: true, missing_notices: ['n2'] })]), ['k1'])
			.declaration,
		true
	);
	// entrambi: si aspetta l'altro tutore, se c'è
	assert.equal(guardianAsk(needs('both', [minor()]), ['k1']).awaiting, false);
	assert.equal(
		guardianAsk(needs('both', [minor({ other_guardian: true })]), ['k1']).awaiting,
		true
	);
	assert.deepEqual(guardianAsk(needs('one', [minor({ can_sign: false })]), ['k1']).unsigned, [
		'k1'
	]);
});
