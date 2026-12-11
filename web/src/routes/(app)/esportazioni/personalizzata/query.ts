import type { Schemas } from '#lib/api.js';
import { m } from '#lib/paraglide/messages.js';

/** Il costruttore della richiesta OData: un modulo che si scrive come testo e, quando la richiesta
 * è abbastanza semplice, si rilegge dal testo (la richiesta letta dal server). */

export type Kind = Schemas['QueryKind'];
export type Op =
	'eq' | 'ne' | 'gt' | 'ge' | 'lt' | 'le' | 'contains' | 'startswith' | 'null' | 'notnull';
export type Condition = { path: string; op: Op; value: string };
/** `none`: nessuna riga collegata che rispetti le condizioni. */
export type Link = { nav: string; none: boolean; where: Condition[] };
export type Agg = 'count' | 'sum' | 'min' | 'max' | 'average';
export type Computed = { nav: string; func: Agg; field: string; where: Condition[]; alias: string };
export type Order = { key: string; desc: boolean };
export type Form = {
	entity: string;
	select: string[];
	where: Condition[];
	links: Link[];
	compute: Computed[];
	orderby: Order[];
	top: string;
};

export const emptyForm = (entity: string): Form => ({
	entity,
	select: [],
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

// le etichette dei codici, dai testi che l'interfaccia ha già
const codeKeys: Record<string, (code: string) => string> = {
	'enrollments.status': (c) => `enrollment_status_${c}`,
	'payments.method': (c) => `payment_method_${c}`,
	'payments.status': (c) => `payment_status_${c}`,
	'installments.status': (c) => `pay_status_${c === 'open' ? 'due' : c}`
};
function codeLabel(entity: string, field: string, code: string): string {
	const key = codeKeys[`${entity}.${field}`]?.(code);
	const text = key && (m as unknown as Record<string, (() => string) | undefined>)[key];
	return text ? text() : code;
}

/** I campi dell'insieme e dei collegamenti uno-a-uno (fino a tre passi), come percorsi OData. */
export function fields(catalog: Entity[], entity: string, depth = 3): FieldOption[] {
	const e = catalog.find((x) => x.name === entity);
	if (!e) return [];
	const own = e.fields.map((f) => ({
		value: f.name,
		label: f.label,
		kind: f.kind,
		codes: f.values.map((v) => ({ value: v, label: codeLabel(entity, f.name, v) }))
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

function literal(value: string, kind: Kind): string {
	switch (kind) {
		case 'text':
			return `'${value.replaceAll("'", "''")}'`;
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

/** Il nome di una colonna calcolata come identificatore OData. */
export const alias = (name: string) =>
	name
		.trim()
		.replace(/[^\p{L}\p{N}_]+/gu, '_')
		.replace(/^(\d)/, '_$1');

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
	const compute = form.compute
		.filter((c) => c.nav && alias(c.alias) && (c.func === 'count' || c.field))
		.map((c) => {
			const kinds = child(c.nav);
			const body = c.where.filter(complete).map((w) => condition(w, kinds));
			const filter = body.length ? `/$filter(${body.join(' and ')})` : '';
			const tail = c.func === 'count' ? '$count' : `aggregate(${c.field} with ${c.func})`;
			return `${c.nav}${filter}/${tail} as ${alias(c.alias)}`;
		});
	const options = [
		form.select.length && `$select=${form.select.join(',')}`,
		where.length && `$filter=${where.join(' and ')}`,
		compute.length && `$compute=${compute.join(', ')}`,
		form.orderby.length &&
			`$orderby=${form.orderby.map((o) => `${o.key}${o.desc ? ' desc' : ''}`).join(', ')}`,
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
	select: string[][];
	compute: { expr: Expr; alias: string }[];
	filter: Expr | null;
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
	form.select = q.select.map((p) => p.join('/'));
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
		if (o.expr.kind !== 'path') return null;
		form.orderby.push({ key: o.expr.path.join('/'), desc: o.desc });
	}
	return form;
}
