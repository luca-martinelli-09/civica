<script lang="ts">
	import Choice from '#lib/components/app/choice.svelte';
	import Combobox from '#lib/components/app/combobox.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { Admittee } from '#lib/membership.js';
	import { searchOrganizations } from '#lib/search.js';

	/** Il futuro socio: una persona o, se l'entità ammette enti come soci, un'organizzazione col
	 * suo rappresentante. */
	let {
		id,
		admitsEntities,
		value = $bindable()
	}: { id: string; admitsEntities: boolean; value: Admittee } = $props();
	const entity = $derived(admitsEntities && value.kind === 'organization');
</script>

{#if admitsEntities}
	<Field.Field>
		<Field.FieldLabel for="{id}-kind">{m.members_kind()}</Field.FieldLabel>
		<Choice
			id="{id}-kind"
			items={[
				{ value: 'person', label: m.parties_person() },
				{ value: 'organization', label: m.parties_organization() }
			]}
			bind:value={value.kind}
		/>
	</Field.Field>
{/if}
{#if entity}
	<Field.Field>
		<Field.FieldLabel for="{id}-org">{m.members_organization()}</Field.FieldLabel>
		<Combobox id="{id}-org" search={searchOrganizations} bind:value={value.organization} />
	</Field.Field>
	<PersonPicker
		id="{id}-representative"
		label={m.members_representative()}
		bind:person={value.representative}
	/>
	<Field.FieldDescription>{m.members_representative_hint()}</Field.FieldDescription>
{:else}
	<PersonPicker {id} label={m.members_person()} bind:person={value.person} />
{/if}
