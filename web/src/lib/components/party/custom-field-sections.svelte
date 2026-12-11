<script lang="ts" module>
	/** Solo i campi cambiati rispetto a `saved`; i testi vuoti tolgono il valore. */
	export function changedValues(form: Record<string, unknown>, saved: Record<string, unknown>) {
		return Object.fromEntries(
			Object.entries(form)
				.map(([k, v]) => [k, v === '' ? null : v])
				.filter(([k, v]) => JSON.stringify(v) !== JSON.stringify(saved[k as string] ?? null))
		);
	}
</script>

<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import CustomFieldInputs from '#lib/components/app/custom-field-inputs.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';

	/**
	 * I campi personalizzati in un modulo di persona o organizzazione: una sezione per gruppo, con
	 * anche i gruppi «per entrambe». `hidden` sono i campi che l'account non legge; senza (una persona
	 * nuova) restano solo i campi comuni: gli altri si compilano dalla scheda.
	 */
	let {
		entity,
		hidden,
		form = $bindable()
	}: {
		entity: 'person' | 'organization';
		hidden?: string[];
		form: Record<string, unknown>;
	} = $props();

	let groups = $state<Schemas['FieldGroup'][]>([]);
	let lists = $state<Schemas['OptionList'][]>([]);
	const visible = (f: Schemas['FieldDef']) =>
		f.active && (hidden ? !hidden.includes(f.key) : f.privacy_class === 'common');
	$effect(() => {
		Promise.all([
			api<Schemas['FieldGroup'][]>(`/custom-fields?entity=${entity}`),
			api<Schemas['OptionList'][]>('/option-lists')
		])
			.then(([g, l]) => {
				groups = g.filter((x) => x.fields.some(visible));
				lists = l;
			})
			// senza il permesso di leggerli il modulo resta senza campi personalizzati
			.catch(() => (groups = []));
	});
</script>

{#each groups as g (g.id)}
	<FormSection title={g.name} columns={1}>
		<CustomFieldInputs fields={g.fields.filter(visible)} {lists} bind:form prefix="cf-{g.code}" />
	</FormSection>
{/each}
