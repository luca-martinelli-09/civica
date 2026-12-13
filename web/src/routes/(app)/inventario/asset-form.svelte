<script lang="ts">
	import { toCents } from '#lib/revenue.js';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import CustomFieldInputs from '#lib/components/app/custom-field-inputs.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import type { Crumb } from '#lib/components/app/crumbs.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';

	/** Nuovo bene singolo o modifica: categoria, codice (proposto), ubicazione, stato, condizione e
	 * i campi personalizzati dei gruppi di tutti i beni e di quelli della categoria. */
	let {
		asset = null,
		categories,
		options,
		structure,
		fieldGroups,
		lists,
		title,
		crumbs,
		current
	}: {
		title: string;
		crumbs: Crumb[];
		current?: string;
		asset?: Schemas['AssetRow'] | null;
		categories: Schemas['AssetCategory'][];
		options: Schemas['AssetOptions'];
		structure: Schemas['Structure'];
		fieldGroups: Schemas['FieldGroup'][];
		lists: Schemas['OptionList'][];
	} = $props();

	const items = $derived(categories.filter((c) => c.mode === 'item' && c.active));
	let custom = $state<Record<string, unknown>>({});
	const fields = $derived(
		fieldGroups
			.filter((g) => !g.asset_category || g.asset_category === form.category)
			.flatMap((g) => g.fields)
			.filter((f) => f.active)
	);
	type Acquisition = { kind?: string; supplier?: string | null; date?: string | null };
	const kinds = [
		{ value: '', label: m.inventory_acq_none() },
		{ value: 'purchase', label: m.inventory_acq_purchase() },
		{ value: 'donation', label: m.inventory_acq_donation() },
		{ value: 'grant', label: m.inventory_acq_grant() }
	];
	const blank = () => ({
		code: '',
		name: '',
		category: items[0]?.code ?? '',
		section_id: structure.units[0]?.id ?? '',
		serial: '',
		location: '',
		status: options.statuses.find((s) => s.behavior === 'available')?.code ?? '',
		condition: options.conditions[0]?.code ?? '',
		euros: null as number | null,
		accessories: '',
		disposed_on: '',
		disposal_reason: '',
		acq_kind: '',
		acq_from: '',
		acq_date: ''
	});
	// il modulo parte dal bene (o vuoto)
	// svelte-ignore state_referenced_locally
	custom = { ...((asset?.custom ?? {}) as Record<string, unknown>) };
	let form = $state(start());
	function start() {
		const acq = (asset?.acquisition ?? {}) as Acquisition;
		return asset
			? {
					code: asset.code,
					name: asset.name,
					category: asset.category,
					section_id: asset.section_id,
					serial: asset.serial_number ?? '',
					location: asset.location ?? '',
					status: asset.status,
					condition: asset.condition,
					euros: asset.value_cents != null ? asset.value_cents / 100 : null,
					accessories: asset.accessories.join(', '),
					disposed_on: asset.disposed_on ?? '',
					disposal_reason: asset.disposal_reason ?? '',
					acq_kind: acq.kind ?? '',
					acq_from: acq.supplier ?? '',
					acq_date: acq.date ?? ''
				}
			: blank();
	}

	async function save() {
		const before = (asset?.custom ?? {}) as Record<string, unknown>;
		// solo i campi della categoria cambiati; i testi vuoti tolgono il valore
		const changed = Object.fromEntries(
			fields
				.map((f) => [f.key, custom[f.key] === '' ? null : (custom[f.key] ?? null)] as const)
				.filter(([k, v]) => JSON.stringify(v) !== JSON.stringify(before[k] ?? null))
		);
		const body = {
			code: form.code || null,
			name: form.name,
			category: form.category,
			section_id: form.section_id,
			serial_number: form.serial || null,
			location: form.location || null,
			status: form.status,
			condition: form.condition,
			custom: changed as Schemas['AssetInput']['custom'],
			accessories: form.accessories.split(','),
			acquisition: form.acq_kind
				? ({
						...((asset?.acquisition ?? {}) as Acquisition),
						kind: form.acq_kind,
						supplier: form.acq_from || null,
						date: form.acq_date || null
					} as unknown as Schemas['AssetInput']['acquisition'])
				: null,
			value_cents: form.euros != null ? toCents(form.euros) : null,
			disposed_on: form.disposed_on || null,
			disposal_reason: form.disposal_reason || null
		} satisfies Schemas['AssetInput'];
		if (asset) return api(`/assets/${asset.id}`, { method: 'PUT', body });
		const { id } = await api<Schemas['Saved']>('/assets', { method: 'POST', body });
		// il bene nuovo apre la sua scheda, al posto del modulo vuoto
		await goto(resolve('/(app)/inventario/[id]', { id }), {
			replaceState: true,
			invalidateAll: true
		});
	}
</script>

<FormPage
	{title}
	{crumbs}
	{current}
	cancelHref={asset ? undefined : resolve('/(app)/inventario')}
	value={[form, custom]}
	onsubmit={save}
>
	<FormSection title={m.inventory_data()}>
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="as-name">{m.inventory_name()}</Field.FieldLabel>
			<Input id="as-name" required bind:value={form.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="as-category">{m.inventory_category()}</Field.FieldLabel>
			<Choice
				id="as-category"
				items={items.map((c) => ({ value: c.code, label: c.name }))}
				bind:value={form.category}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="as-code">{m.inventory_code()}</Field.FieldLabel>
			<Input
				id="as-code"
				class="font-mono uppercase"
				placeholder={m.inventory_code_auto()}
				required={!!asset}
				bind:value={form.code}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="as-serial">{m.inventory_serial()}</Field.FieldLabel>
			<Input id="as-serial" bind:value={form.serial} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="as-section">{m.spaces_section()}</Field.FieldLabel>
			<Choice
				id="as-section"
				items={structure.units.map((u) => ({ value: u.id, label: u.name }))}
				bind:value={form.section_id}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="as-location">{m.inventory_location()}</Field.FieldLabel>
			<Input id="as-location" bind:value={form.location} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="as-status">{m.inventory_status()}</Field.FieldLabel>
			<Choice
				id="as-status"
				items={options.statuses.map((s) => ({ value: s.code, label: s.label }))}
				bind:value={form.status}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="as-condition">{m.inventory_condition()}</Field.FieldLabel>
			<Choice
				id="as-condition"
				items={options.conditions.map((s) => ({ value: s.code, label: s.label }))}
				bind:value={form.condition}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="as-value">{m.inventory_value()}</Field.FieldLabel>
			<Input id="as-value" type="number" min="0" step="0.01" bind:value={form.euros} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="as-acc">{m.inventory_accessories()}</Field.FieldLabel>
			<Input id="as-acc" bind:value={form.accessories} />
			<Field.FieldDescription>{m.inventory_accessories_hint()}</Field.FieldDescription>
		</Field.Field>
	</FormSection>

	<FormSection title={m.inventory_acquisition()} columns={1}>
		<div class="grid gap-4 md:grid-cols-3">
			<Field.Field>
				<Field.FieldLabel for="as-acq">{m.inventory_acquisition()}</Field.FieldLabel>
				<Choice id="as-acq" items={kinds} bind:value={form.acq_kind} />
			</Field.Field>
			{#if form.acq_kind}
				<Field.Field>
					<Field.FieldLabel for="as-acq-from">{m.inventory_acq_from()}</Field.FieldLabel>
					<Input id="as-acq-from" maxlength={200} bind:value={form.acq_from} />
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="as-acq-date">{m.inventory_acq_date()}</Field.FieldLabel>
					<DatePicker id="as-acq-date" bind:value={form.acq_date} />
				</Field.Field>
			{/if}
		</div>
	</FormSection>

	{#if fields.length > 0}
		<FormSection title={m.person_tab_custom()} columns={1}>
			<CustomFieldInputs {fields} {lists} bind:form={custom} prefix="as-cf" />
		</FormSection>
	{/if}

	{#if asset}
		<FormSection title={m.inventory_section_disposal()}>
			<Field.Field>
				<Field.FieldLabel for="as-disposed">{m.inventory_disposed_on()}</Field.FieldLabel>
				<DatePicker id="as-disposed" bind:value={form.disposed_on} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="as-reason">{m.inventory_disposal_reason()}</Field.FieldLabel>
				<Input id="as-reason" bind:value={form.disposal_reason} />
			</Field.Field>
		</FormSection>
	{/if}
</FormPage>
