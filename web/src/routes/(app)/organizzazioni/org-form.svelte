<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import CustomFieldInputs from '#lib/components/app/custom-field-inputs.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import type { Crumb } from '#lib/components/app/crumbs.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Nuova organizzazione o modifica di una, su una pagina sua. */
	let {
		organization = null,
		title,
		crumbs,
		current
	}: {
		organization?: Schemas['Organization'] | null;
		title: string;
		crumbs: Crumb[];
		current?: string;
	} = $props();

	type Org = Schemas['Organization'];
	// svelte-ignore state_referenced_locally
	let form = $state<Org>(
		organization
			? { ...organization }
			: {
					id: '',
					name: '',
					kind: '',
					tax_code: '',
					vat_number: '',
					sdi_code: '',
					pec: '',
					email: '',
					phone: '',
					address: ''
				}
	);
	const fields = [
		['kind', m.orgs_kind],
		['tax_code', m.people_tax_code],
		['vat_number', m.org_vat_number],
		['sdi_code', m.orgs_sdi],
		['pec', m.orgs_pec],
		['email', m.login_email],
		['phone', m.person_phone],
		['address', m.person_street]
	] as const;

	// i campi personalizzati delle organizzazioni, se l'ente ne ha
	let groups = $state<Schemas['FieldGroup'][]>([]);
	let lists = $state<Schemas['OptionList'][]>([]);
	// svelte-ignore state_referenced_locally
	const saved: Record<string, unknown> = { ...(organization?.custom ?? {}) };
	let custom = $state<Record<string, unknown>>({ ...saved });
	$effect(() => {
		Promise.all([
			api<Schemas['FieldGroup'][]>('/custom-fields?entity=organization'),
			api<Schemas['OptionList'][]>('/option-lists')
		])
			.then(([g, l]) => {
				groups = g.filter((x) => x.fields.some((f) => f.active));
				lists = l;
			})
			// senza il permesso di leggerli il modulo resta senza campi personalizzati
			.catch(() => (groups = []));
	});

	async function save() {
		/** Solo i campi cambiati; i testi vuoti tolgono il valore. */
		const changed = Object.fromEntries(
			Object.entries(custom)
				.map(([k, v]) => [k, v === '' ? null : v])
				.filter(([k, v]) => JSON.stringify(v) !== JSON.stringify(saved[k as string] ?? null))
		);
		const body = { ...form, custom: changed };
		const id = form.id
			? (await api(`/organizations/${form.id}`, { method: 'PUT', body }), form.id)
			: (
					await api<Schemas['Saved']>('/organizations', {
						method: 'POST',
						body: { ...body, id: undefined }
					})
				).id;
		await goto(resolve('/(app)/organizzazioni/[id]', { id }), { invalidateAll: true });
	}
</script>

<FormPage
	{title}
	{crumbs}
	{current}
	cancelHref={organization?.id
		? resolve('/(app)/organizzazioni/[id]', { id: organization.id })
		: `${resolve('/(app)/anagrafica')}?tipo=organizzazioni`}
	onsubmit={save}
>
	<FormSection title={m.offers_section_general()}>
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="org-name">{m.org_name()}</Field.FieldLabel>
			<Input id="org-name" required bind:value={form.name} />
		</Field.Field>
		{#each fields as [key, label] (key)}
			<Field.Field>
				<Field.FieldLabel for="org-{key}">{label()}</Field.FieldLabel>
				<Input
					id="org-{key}"
					value={form[key] ?? ''}
					oninput={(e) => (form[key] = e.currentTarget.value)}
				/>
			</Field.Field>
		{/each}
	</FormSection>
	{#each groups as g (g.id)}
		<FormSection title={g.name} columns={1}>
			<CustomFieldInputs
				fields={g.fields.filter((f) => f.active)}
				{lists}
				bind:form={custom}
				prefix="org-cf"
			/>
		</FormSection>
	{/each}
</FormPage>
