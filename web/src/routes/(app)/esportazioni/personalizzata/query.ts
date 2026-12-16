import type { Schemas } from '#lib/api.js';

/** Il costruttore della richiesta OData: un modulo che si scrive come testo e, quando la richiesta
 * è abbastanza semplice, si rilegge dal testo (la richiesta letta dal server). */

export type Kind = Schemas['QueryKind'];
export type Op =
	| 'eq'
	| 'ne'
	| 'gt'
	| 'ge'
	| 'lt'
	| 'le'
	/** `not (campo lt valore)`: da quel valore in poi, o vuoto (es. un rapporto ancora aperto). */
	| 'notlt'
	| 'contains'
	| 'startswith'
	| 'null'
	| 'notnull';
export type Condition = { path: string; op: Op; value: string };
/** `none`: nessuna riga collegata che rispetti le condizioni. */
export type Link = { nav: string; none: boolean; where: Condition[] };
export type Agg = 'count' | 'sum' | 'min' | 'max' | 'average';
export type Computed = { nav: string; func: Agg; field: string; where: Condition[]; alias: string };
export type Order = { key: string; desc: boolean };
export type Form = {
	entity: string;
	/** Percorsi dei campi e nomi delle colonne calcolate, nell'ordine del file. */
	select: string[];
	/** L'intestazione scelta di una colonna, se non è quella del catalogo. */
	names: Record<string, string>;
	search: string;
	where: Condition[];
	links: Link[];
	compute: Computed[];
	orderby: Order[];
	top: string;
};

export const emptyForm = (entity: string): Form => ({
	entity,
	select: [],
	names: {},
	search: '',
	where: [],
	links: [],
	compute: [],
	orderby: [],
	top: ''
});

type Entity = Schemas['QueryEntity'];
export type FieldOption = {
	value: string;
	label: string;
	kind: Kind;
	/** Codici ammessi e la loro etichetta. */
	codes: { value: string; label: string }[];
};

/** I campi dell'insieme e dei collegamenti uno-a-uno (fino a tre passi), come percorsi OData. */
export function fields(catalog: Entity[], entity: string, depth = 3): FieldOption[] {
	const e = catalog.find((x) => x.name === entity);
	if (!e) return [];
	const own = e.fields.map((f) => ({
		value: f.name,
		label: f.label,
		kind: f.kind,
		codes: f.values
	}));
	if (depth <= 1) return own;
	return [
		...own,
		...e.navs
			.filter((n) => !n.many)
			.flatMap((n) =>
				fields(catalog, n.target, depth - 1).map((f) => ({
					value: `${n.name}/${f.value}`,
					label: `${n.label} · ${f.label}`,
					kind: f.kind,
					codes: f.codes
				}))
			)
	];
}

/** I collegamenti con più righe dell'insieme. */
export const manyNavs = (catalog: Entity[], entity: string) =>
	catalog.find((x) => x.name === entity)?.navs.filter((n) => n.many) ?? [];

const quoted = (text: string) => `'${text.replaceAll("'", "''")}'`;

function literal(value: string, kind: Kind): string {
	switch (kind) {
		case 'text':
			return quoted(value);
		case 'bool':
			return value === 'true' ? 'true' : 'false';
		case 'money':
		case 'number':
			return value.trim().replace(',', '.') || '0';
		default:
			return value || 'null';
	}
}

function condition(c: Condition, kinds: Map<string, Kind>, prefix = ''): string {
	const path = prefix + c.path;
	const value = literal(c.value, kinds.get(c.path) ?? 'text');
	switch (c.op) {
		case 'null':
			return `${path} eq null`;
		case 'notnull':
			return `${path} ne null`;
		case 'notlt':
			return `not (${path} lt ${value})`;
		case 'contains':
		case 'startswith':
			return `${c.op}(${path}, ${value})`;
		default:
			return `${path} ${c.op} ${value}`;
	}
}

/** Una condizione con campo e valore (o senza valore, per vuoto e compilato). */
const complete = (c: Condition) =>
	!!c.path && (c.value.trim() !== '' || c.op === 'null' || c.op === 'notnull');

const kindsOf = (opts: FieldOption[]) => new Map(opts.map((f) => [f.value, f.kind]));
const targetOf = (catalog: Entity[], entity: string, nav: string) =>
	catalog.find((x) => x.name === entity)?.navs.find((n) => n.name === nav)?.target ?? '';

/** Il nome di una colonna calcolata: un testo qualunque, nella richiesta fra apici. */
export const alias = (name: string) => name.trim();

/** Il modulo come testo OData. */
export function toText(form: Form, catalog: Entity[]): string {
	const own = kindsOf(fields(catalog, form.entity));
	const child = (nav: string) => kindsOf(fields(catalog, targetOf(catalog, form.entity, nav)));
	const where = [
		...form.where.filter(complete).map((c) => condition(c, own)),
		...form.links
			.filter((l) => l.nav)
			.map((l) => {
				const kinds = child(l.nav);
				const body = l.where.filter(complete).map((c) => condition(c, kinds, 'x/'));
				const any = body.length ? `${l.nav}/any(x: ${body.join(' and ')})` : `${l.nav}/any()`;
				return l.none ? `not ${any}` : any;
			})
	];
	const computed = form.compute.filter(
		(c) => c.nav && alias(c.alias) && (c.func === 'count' || c.field)
	);
	const names = new Set(computed.map((c) => alias(c.alias)));
	const key = (k: string) => (names.has(k) ? quoted(k) : k);
	const compute = computed.map((c) => {
		const kinds = child(c.nav);
		const body = c.where.filter(complete).map((w) => condition(w, kinds));
		const filter = body.length ? `/$filter(${body.join(' and ')})` : '';
		const tail = c.func === 'count' ? '$count' : `aggregate(${c.field} with ${c.func})`;
		return `${c.nav}${filter}/${tail} as ${quoted(alias(c.alias))}`;
	});
	// una colonna calcolata tolta o a metà non si può nominare
	const known = (k: string) => own.has(k) || names.has(k);
	const select = form.select
		.filter(known)
		.map((k) => (form.names[k] ? `${key(k)} as ${quoted(form.names[k])}` : key(k)));
	const orderby = form.orderby.filter((o) => known(o.key));
	const options = [
		select.length && `$select=${select.join(',')}`,
		compute.length && `$compute=${compute.join(',')}`,
		where.length && `$filter=${where.join(' and ')}`,
		form.search.trim() && `$search=${quoted(form.search.trim())}`,
		orderby.length &&
			`$orderby=${orderby.map((o) => `${key(o.key)}${o.desc ? ' desc' : ''}`).join(',')}`,
		form.top.trim() && `$top=${form.top.trim()}`
	].filter(Boolean);
	return options.length ? `${form.entity}?${options.join('&')}` : form.entity;
}

// la richiesta letta dal server (`parse::Query` del backend)
type Lit = { type: string; value?: unknown };
type Expr =
	| { kind: 'path'; path: string[] }
	| { kind: 'lit'; value: Lit }
	| { kind: 'not'; expr: Expr }
	| { kind: 'bin'; op: string; left: Expr; right: Expr }
	| { kind: 'in'; expr: Expr; values: Lit[] }
	| { kind: 'call'; name: string; args: Expr[] }
	| { kind: 'lambda'; nav: string[]; all: boolean; var: string | null; body: Expr | null }
	| { kind: 'aggregate'; nav: string[]; filter: Expr | null; func: string; prop: string[] | null };
type Parsed = {
	entity: string;
	select: { path: string[]; name?: string | null }[];
	compute: { expr: Expr; alias: string }[];
	filter: Expr | null;
	search?: string | null;
	orderby: { expr: Expr; desc: boolean }[];
	top: number | null;
};

const ands = (e: Expr | null): Expr[] =>
	!e ? [] : e.kind === 'bin' && e.op === 'and' ? [...ands(e.left), ...ands(e.right)] : [e];

function litText(l: Lit): string | null {
	if (l.type === 'null') return null;
	return String(l.value);
}

/** Una condizione semplice (campo, operatore, valore), togliendo il prefisso della variabile. */
function readCondition(e: Expr, variable: string | null): Condition | null {
	const path = (x: Expr) => {
		if (x.kind !== 'path') return null;
		const p = variable ? (x.path[0] === variable ? x.path.slice(1) : null) : x.path;
		return p?.join('/') ?? null;
	};
	if (e.kind === 'call' && (e.name === 'contains' || e.name === 'startswith')) {
		const [a, b] = e.args;
		const p = a && path(a);
		if (!p || b?.kind !== 'lit') return null;
		return { path: p, op: e.name, value: litText(b.value) ?? '' };
	}
	if (e.kind === 'not' && e.expr.kind === 'bin' && e.expr.op === 'lt') {
		const c = readCondition(e.expr, variable);
		return c && { ...c, op: 'notlt' };
	}
	if (e.kind !== 'bin' || !['eq', 'ne', 'gt', 'ge', 'lt', 'le'].includes(e.op)) return null;
	const p = path(e.left);
	if (!p || e.right.kind !== 'lit') return null;
	const v = litText(e.right.value);
	if (v === null)
		return e.op === 'eq' || e.op === 'ne'
			? { path: p, op: e.op === 'eq' ? 'null' : 'notnull', value: '' }
			: null;
	return { path: p, op: e.op as Op, value: v };
}

function readAll(list: Expr[], variable: string | null): Condition[] | null {
	const out = list.map((e) => readCondition(e, variable));
	return out.every(Boolean) ? (out as Condition[]) : null;
}

/** Il modulo dalla richiesta letta, o `null` se va modificata come testo. */
export function fromQuery(q: Parsed): Form | null {
	const form = emptyForm(q.entity);
	form.select = q.select.map((c) => c.path.join('/'));
	form.names = Object.fromEntries(
		q.select.flatMap((c) => (c.name ? [[c.path.join('/'), c.name]] : []))
	);
	form.search = q.search ?? '';
	form.top = q.top ? String(q.top) : '';
	for (const e of ands(q.filter)) {
		const none = e.kind === 'not' && e.expr.kind === 'lambda';
		const lambda = none ? (e as { expr: Expr }).expr : e;
		if (lambda.kind === 'lambda') {
			if (lambda.all || lambda.nav.length !== 1) return null;
			const where = readAll(ands(lambda.body), lambda.var);
			if (!where) return null;
			form.links.push({ nav: lambda.nav[0], none, where });
			continue;
		}
		const c = readCondition(e, null);
		if (!c) return null;
		form.where.push(c);
	}
	for (const c of q.compute) {
		const e = c.expr;
		if (e.kind !== 'aggregate' || e.nav.length !== 1) return null;
		const where = readAll(ands(e.filter), null);
		if (!where || !['count', 'sum', 'min', 'max', 'average'].includes(e.func)) return null;
		form.compute.push({
			nav: e.nav[0],
			func: e.func as Agg,
			field: e.prop?.join('/') ?? '',
			where,
			alias: c.alias
		});
	}
	for (const o of q.orderby) {
		// un nome fra apici è quello di una colonna calcolata
		const key =
			o.expr.kind === 'path'
				? o.expr.path.join('/')
				: o.expr.kind === 'lit'
					? litText(o.expr.value)
					: null;
		if (!key) return null;
		form.orderby.push({ key, desc: o.desc });
	}
	return form;
}
