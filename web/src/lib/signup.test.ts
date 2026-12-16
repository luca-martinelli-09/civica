// node --test src/lib/signup.test.ts (npm run test:unit)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
	emptySignup,
	fieldValue,
	missingFields,
	signupBody,
	signupControlId,
	stepWith,
	type SignupItem,
	type SignupStep
} from './signup.ts';

const field = (field: string, required: boolean) =>
	({ type: 'field', field, required }) as SignupItem;
const custom = (key: string, type: string, required: boolean) =>
	({ type: 'custom', definition: { key, type, required } }) as SignupItem;
const steps = [
	{ id: 'a', title: 'A', items: [field('first_name', true), field('email', true)] },
	{
		id: 'b',
		title: 'B',
		items: [
			field('address', true),
			field('tax_code', false),
			custom('taglia', 'choice', true),
			custom('foto', 'boolean', true),
			custom('corsi', 'multi_choice', true)
		]
	},
	{
		id: 'c',
		title: 'C',
		items: [
			{ type: 'consent', kind: 'privacy', required: true, notices: [{ id: 'n1' }, { id: 'n2' }] },
			{ type: 'consent', kind: 'images', required: false, notices: [{ id: 'n3' }] },
			{ type: 'text', body: 'Ciao' }
		]
	}
] as unknown as SignupStep[];

test('gli obbligatori vuoti di ogni step', () => {
	const form = emptySignup(steps);
	form.person.first_name = '  ';
	assert.deepEqual(missingFields(steps[0], form), ['first_name', 'email']);
	// il sì/no ha già una risposta; provincia e paese non si pretendono
	assert.deepEqual(missingFields(steps[1], form), [
		'street',
		'postal_code',
		'city',
		'custom.taglia',
		'custom.corsi'
	]);
	form.consents.n1 = true;
	assert.deepEqual(missingFields(steps[2], form), ['consents.n2']);
});

test('lo step e il controllo di un errore', () => {
	assert.equal(stepWith(steps, ['consents.n3', 'city']), 1);
	assert.equal(stepWith(steps, ['phone']), -1);
	assert.equal(signupControlId('custom.taglia'), 'cf-taglia');
	assert.equal(signupControlId('consents.n1'), 'consent-n1');
	assert.equal(signupControlId('birth_date'), 'birth_date');
});

test('si invia solo ciò che il flusso chiede e che è scritto', () => {
	const form = emptySignup(steps);
	Object.assign(form.person, { first_name: ' Laura ', email: 'l@example.org', phone: '333' });
	assert.deepEqual(signupBody(steps, form), {
		first_name: 'Laura',
		last_name: '',
		email: 'l@example.org',
		custom: { foto: false },
		consents: []
	});
	Object.assign(form.person, { city: 'Sona', province: 'vr', tax_code: 'bnclra85c52l781x' });
	Object.assign(form.consents, { n1: true, n2: false });
	const body = signupBody(steps, form);
	assert.deepEqual(
		[body.city, body.province, body.country, body.tax_code, body.consents],
		['Sona', 'VR', 'IT', 'BNCLRA85C52L781X', ['n1']]
	);
});

test('il valore di un campo cambia con la risposta, non da solo', () => {
	const form = emptySignup(steps);
	const fields = ['email', 'custom.corsi', 'consents.n1'];
	const before = fields.map((f) => fieldValue(form, f));
	assert.deepEqual(
		fields.map((f) => fieldValue(form, f)),
		before
	);
	form.person.email = 'a@example.org';
	form.custom.corsi = ['x'];
	form.consents.n1 = true;
	fields.forEach((f, i) => assert.notEqual(fieldValue(form, f), before[i], f));
});
