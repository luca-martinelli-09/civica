// Anche senza plugin Paraglide può terminare la build con un indice vuoto.
import { readFileSync } from 'node:fs';
import * as messages from '../src/lib/paraglide/messages/_index.js';

const it = JSON.parse(readFileSync(new URL('../messages/it.json', import.meta.url), 'utf8'));
const missing = Object.keys(it).filter(
	(key) => key !== '$schema' && typeof messages[key] !== 'function'
);
if (missing.length) {
	throw new Error(
		`Traduzioni non generate (${missing.length}), prima chiave mancante ${missing[0]}`
	);
}
