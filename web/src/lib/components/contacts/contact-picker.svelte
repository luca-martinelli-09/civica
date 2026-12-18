<script lang="ts" module>
	import type { ComboItem } from '#lib/components/app/combobox.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { searchOrganizations, searchPersons } from '#lib/search.js';

	/** Una persona o un'organizzazione scelta nella ricerca. */
	export type Contact = { kind: 'person' | 'organization'; id: string; name: string };

	/** Persone e organizzazioni insieme; il valore è `tipo:id`, da leggere con `contactOf`. */
	export async function searchContacts(q: string, signal: AbortSignal): Promise<ComboItem[]> {
		const [persons, organizations] = await Promise.all([
			searchPersons(q, signal),
			searchOrganizations(q, signal)
		]);
		return [
			...persons.map((p) => ({ ...p, value: `person:${p.value}` })),
			...organizations.map((o) => ({
				...o,
				value: `organization:${o.value}`,
				hint: [m.contacts_organization(), o.hint].filter(Boolean).join(' · ')
			}))
		];
	}

	export function contactOf(item: ComboItem): Contact {
		const [kind, ...rest] = item.value.split(':');
		return { kind: kind as Contact['kind'], id: rest.join(':'), name: item.label };
	}
</script>

<script lang="ts">
	import Combobox from '#lib/components/app/combobox.svelte';

	/** Ricerca insieme di persone e organizzazioni: `onpick` riceve la scelta e il campo si svuota. */
	let { id, onpick }: { id: string; onpick: (contact: Contact) => void } = $props();

	let value = $state<ComboItem | null>(null);

	function change(item: ComboItem | null) {
		if (!item) return;
		onpick(contactOf(item));
		value = null;
	}
</script>

<Combobox {id} search={searchContacts} bind:value onchange={change} />
