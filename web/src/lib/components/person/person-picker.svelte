<script lang="ts">
	import type { Schemas } from '#lib/api.js';
	import Combobox from '#lib/components/app/combobox.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { personItem, searchPersons, type Found } from '#lib/search.js';

	/** Ricerca di una persona dell'ente per nome, codice fiscale, email o telefono. */
	let {
		id,
		label,
		person = $bindable(null)
	}: { id: string; label: string; person: Schemas['PersonRow'] | null } = $props();
</script>

<Field.Field>
	<Field.FieldLabel for={id}>{label}</Field.FieldLabel>
	<Combobox
		{id}
		search={searchPersons}
		bind:value={
			() => (person ? personItem(person) : null),
			(item) => (person = (item as Found<Schemas['PersonRow']> | null)?.row ?? null)
		}
	/>
</Field.Field>
