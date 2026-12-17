<script lang="ts">
	import { page } from '$app/state';
	import type { Schemas } from '#lib/api.js';
	import Combobox from '#lib/components/app/combobox.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { personItem, searchPersons, searchTeachers, type Found } from '#lib/search.js';

	/** Ricerca di una persona dell'ente per nome, codice fiscale, email o telefono. */
	let {
		id,
		label,
		person = $bindable(null),
		teacher = false
	}: {
		id: string;
		label: string;
		person: Schemas['PersonRow'] | null;
		/** Si sceglie un insegnante: chi non vede l'anagrafica cerca fra chi può insegnare. */
		teacher?: boolean;
	} = $props();
	const search = $derived(
		teacher && !page.data.me?.permissions.includes('person.read') ? searchTeachers : searchPersons
	);
</script>

<Field.Field>
	<Field.FieldLabel for={id}>{label}</Field.FieldLabel>
	<Combobox
		{id}
		{search}
		bind:value={
			() => (person ? personItem(person) : null),
			(item) => (person = (item as Found<Schemas['PersonRow']> | null)?.row ?? null)
		}
	/>
</Field.Field>
