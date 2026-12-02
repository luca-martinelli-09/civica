// Test di carico del back-office (piano F14): segreterie che lavorano insieme sullo stesso ente,
// soprattutto letture (persone, soci, offerte, home) e qualche scrittura (schede nuove).
//
//   k6 run -e TENANT=esempio-banda -e EMAIL=… -e PASSWORD=… ops/carico/segreteria.js
//
// L'API va avviata in release; il ripristino dell'ente dal backup preso prima toglie le schede di prova.
import http from 'k6/http';
import { check, sleep } from 'k6';

const base = __ENV.API ?? 'http://127.0.0.1:3110/api';
const host = `${__ENV.TENANT}.localhost`;
// la sessione di ogni utente virtuale: il cookie è del dominio dell'ente, non di 127.0.0.1
let params = { headers: { Host: host, 'Content-Type': 'application/json' } };

export const options = {
	scenarios: {
		segreterie: { executor: 'ramping-vus', stages: [
			{ duration: '10s', target: 50 },
			{ duration: '45s', target: 50 },
			{ duration: '5s', target: 0 }
		] }
	},
	thresholds: {
		http_req_failed: ['rate<0.01'],
		'http_req_duration{kind:read}': ['p(95)<300'],
		'http_req_duration{kind:write}': ['p(95)<500']
	}
};

const read = (path) => {
	const r = http.get(`${base}${path}`, { ...params, tags: { kind: 'read' } });
	check(r, { 'lettura 200': (x) => x.status === 200 });
};

export default function () {
	if (__ITER === 0) {
		const r = http.post(`${base}/auth/login`, JSON.stringify({ email: __ENV.EMAIL, password: __ENV.PASSWORD }),
			{ ...params, tags: { kind: 'login' } });
		check(r, { 'accesso 204': (x) => x.status === 204 });
		const sid = r.cookies.sid?.[0]?.value;
		params = { headers: { ...params.headers, Cookie: `sid=${sid}` } };
	}
	read('/home');
	read('/persons?q=ferri');
	read('/memberships');
	read('/offers');
	if (Math.random() < 0.2) {
		const r = http.post(`${base}/persons`,
			JSON.stringify({ first_name: `Prova${__VU}`, last_name: `Carico ${__ITER}` }),
			{ ...params, tags: { kind: 'write' } });
		check(r, { 'scheda 201': (x) => x.status === 201 });
	}
	sleep(0.5 + Math.random());
}
