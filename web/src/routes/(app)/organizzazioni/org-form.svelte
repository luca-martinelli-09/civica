<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import FormPage from '#lib/components/app/form-page.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Nuova organizzazione o modifica di una, su una pagina sua. */
	let { organization = null }: { organization?: Schemas['Organization'] | null } = $props();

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

	async function save() {
		const id = form.id
			? (await api(`/organizations/${form.id}`, { method: 'PUT', body: form }), form.id)
			: (
					await api<Schemas['Saved']>('/organizations', {
						method: 'POST',
						body: { ...form, id: undefined }
					})
				).id;
		await goto(resolve('/(app)/organizzazioni/[id]', { id }), { invalidateAll: true });
	}
</script>

<FormPage
	cancelHref={organization?.id
		? resolve('/(app)/organizzazioni/[id]', { id: organization.id })
		: resolve('/(app)/organizzazioni')}
	onsubmit={save}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="org-name">{m.org_name()}</Field.FieldLabel>
			<Input id="org-name" required bind:value={form.name} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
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
		</div>
	</Field.FieldGroup>
</FormPage>
