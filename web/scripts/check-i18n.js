// Controllo delle traduzioni (CI): l'italiano è la lingua base e deve avere ogni chiave.
// 1. le altre lingue hanno esattamente le chiavi dell'italiano;
// 2. ogni messaggio usato nel codice (m.chiave) esiste in italiano;
// 3. ogni codice di errore del backend (src/error.rs) ha il suo testo error_<codice con _>;
// 4. nessun testo è vuoto, e nessuna frase è rimasta in italiano nelle altre lingue.
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';

const root = new URL('..', import.meta.url).pathname;
const read = (path) => readFileSync(join(root, path), 'utf8');
const keys = (locale) =>
	new Set(Object.keys(JSON.parse(read(`messages/${locale}.json`))).filter((k) => k !== '$schema'));

const { baseLocale, locales } = JSON.parse(read('project.inlang/settings.json'));
const base = keys(baseLocale);
const problems = [];

for (const locale of locales.filter((l) => l !== baseLocale)) {
	for (const key of keys(locale)) {
		if (!base.has(key))
			problems.push(`${locale}.json ha "${key}", che manca in ${baseLocale}.json`);
	}
	const translated = keys(locale);
	for (const key of base) {
		if (!translated.has(key)) problems.push(`${locale}.json non traduce "${key}"`);
	}
}

const messages = (locale) => JSON.parse(read(`messages/${locale}.json`));
const italian = messages(baseLocale);
// frasi uguali in tutte le lingue apposta (esempi, nomi di formati)
const sameEverywhere = new Set([
	'org_address_placeholder',
	'widget_edit',
	'members_book_xlsx',
	'exp_by_hand',
	'charge_amount_euros'
]);
for (const locale of locales) {
	const own = messages(locale);
	for (const [key, text] of Object.entries(own)) {
		if (key === '$schema') continue;
		if (typeof text === 'string' && !text.trim()) problems.push(`${locale}.json: "${key}" è vuoto`);
		const words =
			typeof text === 'string'
				? text
						.replace(/\{[^}]*\}/g, '')
						.trim()
						.split(/\s+/)
				: [];
		if (
			locale !== baseLocale &&
			text === italian[key] &&
			words.length >= 2 &&
			!sameEverywhere.has(key)
		)
			problems.push(`${locale}.json: "${key}" è ancora in italiano`);
	}
}

function* sources(dir) {
	for (const name of readdirSync(join(root, dir))) {
		const path = join(dir, name);
		if (path === join('src', 'lib', 'paraglide')) continue;
		if (statSync(join(root, path)).isDirectory()) yield* sources(path);
		else if (/\.(svelte|ts|js)$/.test(name)) yield path;
	}
}
for (const path of sources('src')) {
	for (const [, key] of read(path).matchAll(/\bm\.([a-zA-Z0-9_]+)\b/g)) {
		if (!base.has(key)) problems.push(`${path} usa m.${key}, che manca in ${baseLocale}.json`);
	}
}

for (const [, code] of read('../src/error.rs').matchAll(/=> "([a-z_]+(?:\.[a-z_]+)*)"/g)) {
	const key = `error_${code.replaceAll('.', '_')}`;
	if (!base.has(key))
		problems.push(`il codice di errore "${code}" non ha il testo ${key} in ${baseLocale}.json`);
}

if (problems.length) {
	console.error(problems.join('\n'));
	process.exit(1);
}
console.log(`traduzioni: ${base.size} chiavi in ${baseLocale}, nessuna mancante`);
