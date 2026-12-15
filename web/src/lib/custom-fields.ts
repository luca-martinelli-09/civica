import type { Schemas } from '#lib/api.js';
import { m } from '#lib/paraglide/messages.js';
import { date } from '#lib/format.js';

/** Un campo personalizzato quanto basta per mostrarlo: del gestionale o dell'area riservata. */
export type CustomField = Pick<
	Schemas['FieldDef'],
	'id' | 'key' | 'label' | 'help' | 'type' | 'option_list_id' | 'required'
> & { editable?: boolean };
export type CustomList = Pick<Schemas['OptionList'], 'id' | 'items'>;

/** Gli elenchi delle voci dei campi dell'area riservata, che le portano con sé. */
export const portalLists = (groups: Schemas['PortalFieldGroup'][]): CustomList[] =>
	groups.flatMap((g) =>
		g.fields.flatMap((f) => (f.option_list_id ? [{ id: f.option_list_id, items: f.options }] : []))
	);

/** Il valore di un campo personalizzato da leggere: date, sì/no e voci delle liste per esteso. */
export function customValue(f: CustomField, v: unknown, lists: CustomList[]): string {
	const label = (code: unknown) =>
		lists.find((l) => l.id === f.option_list_id)?.items.find((i) => i.code === code)?.label ??
		String(code);
	if (v == null || v === '') return '—';
	switch (f.type) {
		case 'boolean':
			return v ? m.yes() : m.no();
		case 'date':
			return date(String(v));
		case 'choice':
			return label(v);
		case 'multi_choice':
			return (v as unknown[]).map(label).join(', ') || '—';
		default:
			return String(v);
	}
}
