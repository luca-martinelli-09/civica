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
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { m } from '#lib/paraglide/messages.js';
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
	let error = $state<string | null>(null);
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
			.catch((e) => {
				groups = [];
				// senza il permesso di leggerli (403) il modulo resta senza campi personalizzati
				if (!(e instanceof ApiError && e.status === 403))
					error = e instanceof ApiError ? e.message : m.error_internal();
			});
	});
</script>

{#if error}<ErrorAlert message={error} />{/if}
{#each groups as g (g.id)}
	<FormSection title={g.name} columns={1}>
		<CustomFieldInputs fields={g.fields.filter(visible)} {lists} bind:form prefix="cf-{g.code}" />
	</FormSection>
{/each}
