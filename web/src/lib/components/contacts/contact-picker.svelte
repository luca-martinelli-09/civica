<script lang="ts" module>
	/** Una persona o un'organizzazione scelta nella ricerca. */
	export type Contact = { kind: 'person' | 'organization'; id: string; name: string };
</script>

<script lang="ts">
	import Combobox, { type ComboItem } from '#lib/components/app/combobox.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { searchOrganizations, searchPersons } from '#lib/search.js';

	/** Ricerca insieme di persone e organizzazioni: `onpick` riceve la scelta e il campo si svuota. */
	let { id, onpick }: { id: string; onpick: (contact: Contact) => void } = $props();

	let value = $state<ComboItem | null>(null);

	async function search(q: string, signal: AbortSignal): Promise<ComboItem[]> {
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

	function change(item: ComboItem | null) {
		if (!item) return;
		const [kind, ...rest] = item.value.split(':');
		onpick({ kind: kind as Contact['kind'], id: rest.join(':'), name: item.label });
		value = null;
	}
</script>

<Combobox {id} {search} bind:value onchange={change} />
