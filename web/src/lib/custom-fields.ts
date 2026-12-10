import type { Schemas } from '#lib/api.js';
import { m } from '#lib/paraglide/messages.js';
import { getLocale } from '#lib/paraglide/runtime.js';

/** Il valore di un campo personalizzato da leggere: date, sì/no e voci delle liste per esteso. */
export function customValue(
	f: Schemas['FieldDef'],
	v: unknown,
	lists: Schemas['OptionList'][]
): string {
	const label = (code: unknown) =>
		lists.find((l) => l.id === f.option_list_id)?.items.find((i) => i.code === code)?.label ??
		String(code);
	if (v == null || v === '') return '—';
	switch (f.type) {
		case 'boolean':
			return v ? m.yes() : m.no();
		case 'date':
			return new Date(String(v)).toLocaleDateString(getLocale());
		case 'choice':
			return label(v);
		case 'multi_choice':
			return (v as unknown[]).map(label).join(', ') || '—';
		default:
			return String(v);
	}
}
