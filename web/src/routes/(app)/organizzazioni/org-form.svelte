<script lang="ts" module>
	/** La stessa regola di `split_address` dell'API: «Via e numero, CAP Comune (PR)», con la
	 * provincia facoltativa; l'ultimo gruppo di 5 cifre è il CAP. `null` se non si divide,
	 * altrimenti la provincia (`null` se manca). */
	export function addressProvince(address: string): { province: string | null } | null {
		const words = address.split(/\s+/).filter(Boolean);
		const capAt = words.findLastIndex((w) => /^\d{5}$/.test(w.replace(/^,+|,+$/g, '')));
		if (capAt < 0) return null;
		const street = words.slice(0, capAt).join(' ').replace(/,+$/, '').trim();
		const rest = words.slice(capAt + 1).join(' ');
		const open = rest.lastIndexOf('(');
		const city = (open < 0 ? rest : rest.slice(0, open)).trim();
		const code =
			open < 0
				? ''
				: rest
						.slice(open + 1)
						.replace(/\)$/, '')
						.trim();
		if (street === '' || city === '') return null;
		return { province: code.length === 2 ? code.toUpperCase() : null };
	}

	export function splitsAddress(address: string): boolean {
		return addressProvince(address) !== null;
	}
</script>

<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import CustomFieldSections, {
		changedValues
	} from '#lib/components/party/custom-field-sections.svelte';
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
	type TextKey = 'kind' | 'tax_code' | 'vat_number' | 'sdi_code' | 'pec' | 'email' | 'phone';
	const field = (key: TextKey, label: () => string, type = 'text') => ({
		key,
		label,
		type
	});
	const identity = [
		field('kind', m.orgs_kind),
		field('tax_code', m.people_tax_code),
		field('vat_number', m.org_vat_number),
		field('sdi_code', m.orgs_sdi)
	];
	const contacts = [
		field('email', m.login_email, 'email'),
		field('phone', m.person_phone, 'tel'),
		field('pec', m.orgs_pec, 'email')
	];

	// i campi personalizzati delle organizzazioni e quelli «per entrambe»
	// svelte-ignore state_referenced_locally
	const saved: Record<string, unknown> = { ...(organization?.custom ?? {}) };
	let custom = $state<Record<string, unknown>>({ ...saved });

	// avviso sotto la sede, come l'errore dell'API: solo se cambia (una vecchia non si tocca)
	let addressLeft = $state(false);
	const addressInvalid = $derived.by(() => {
		const a = form.address?.trim() ?? '';
		return addressLeft && a !== '' && a !== (organization?.address ?? '') && !splitsAddress(a);
	});
	// la provincia è facoltativa anche per la fattura elettronica: solo un suggerimento, mai un
	// errore; le organizzazioni non hanno un paese, la sede si legge come italiana
	const provinceMissing = $derived(addressProvince(form.address?.trim() ?? '')?.province === null);

	async function save() {
		// dopo l'invio l'eventuale errore lo mette l'API sotto il campo
		addressLeft = false;
		const body = { ...form, custom: changedValues(custom, saved) };
		if (form.id) return api(`/organizations/${form.id}`, { method: 'PUT', body });
		const { id } = await api<Schemas['Saved']>('/organizations', {
			method: 'POST',
			body: { ...body, id: undefined }
		});
		// l'organizzazione nuova apre la sua scheda, al posto del modulo vuoto
		await goto(resolve('/(app)/organizzazioni/[id]', { id }), {
			replaceState: true,
			invalidateAll: true
		});
	}
</script>

{#snippet inputs(list: typeof identity)}
	{#each list as { key, label, type } (key)}
		<Field.Field>
			<Field.FieldLabel for="org-{key}">{label()}</Field.FieldLabel>
			<Input
				id="org-{key}"
				{type}
				autocomplete="off"
				value={form[key] ?? ''}
				oninput={(e) => (form[key] = e.currentTarget.value)}
			/>
		</Field.Field>
	{/each}
{/snippet}

<FormPage
	{title}
	{crumbs}
	{current}
	cancelHref={organization?.id ? undefined : `${resolve('/(app)/anagrafica')}?tipo=organizzazioni`}
	value={[form, custom]}
	onsubmit={save}
>
	<FormSection title={m.person_section_identity()}>
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="org-name">{m.org_name()}</Field.FieldLabel>
			<Input id="org-name" required autocomplete="off" bind:value={form.name} />
		</Field.Field>
		{@render inputs(identity)}
	</FormSection>
	<FormSection title={m.person_section_contacts()}>
		{@render inputs(contacts)}
	</FormSection>
	<FormSection title={m.org_address()}>
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="org-address">{m.person_street()}</Field.FieldLabel>
			<Input
				id="org-address"
				placeholder={m.org_address_placeholder()}
				aria-invalid={addressInvalid || undefined}
				aria-describedby="org-address-hint"
				onblur={() => (addressLeft = true)}
				bind:value={form.address}
			/>
			<Field.FieldDescription id="org-address-hint">{m.org_address_hint()}</Field.FieldDescription>
			{#if addressInvalid}
				<p class="text-sm text-destructive">{m.error_organization_address_format()}</p>
			{:else if provinceMissing}
				<p class="text-sm text-amber-700 dark:text-amber-400">{m.org_address_no_province()}</p>
			{/if}
		</Field.Field>
	</FormSection>
	<CustomFieldSections entity="organization" bind:form={custom} />
</FormPage>
