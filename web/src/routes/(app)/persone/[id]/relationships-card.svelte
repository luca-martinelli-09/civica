<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import CustomFieldInputs from '#lib/components/app/custom-field-inputs.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { date, today } from '#lib/format.js';
	import { page } from '$app/state';
	import { term } from '#lib/terms.js';
	import { m } from '#lib/paraglide/messages.js';

	let {
		person,
		relationships,
		guardians,
		fieldGroups,
		lists
	}: {
		person: Schemas['Person'];
		relationships: Schemas['PersonRelationship'][];
		guardians: Schemas['FamilyLink'][];
		/** Campi personalizzati dei rapporti. */
		fieldGroups: Schemas['FieldGroup'][];
		lists: Schemas['OptionList'][];
	} = $props();

	let open = $state(false);
	let types = $state<Schemas['RelationshipType'][]>([]);
	let error = $state<string | null>(null);
	let form = $state({
		type: '',
		from: '',
		to: '',
		section: '',
		guardians: [] as string[],
		declaration: false,
		note: ''
	});
	let custom = $state<Record<string, unknown>>({});
	let editing = $state<Schemas['PersonRelationship'] | null>(null);
	let editOpen = $state(false);
	let sections = $state<Schemas['Unit'][]>([]);

	const fields = $derived(fieldGroups.flatMap((g) => g.fields).filter((f) => f.active));
	const blank = () =>
		Object.fromEntries(fields.map((f) => [f.key, f.type === 'multi_choice' ? [] : null]));
	const values = (r: Schemas['PersonRelationship']) => r.custom as Record<string, unknown>;
	const itemLabel = (f: Schemas['FieldDef'], code: unknown) =>
		lists.find((l) => l.id === f.option_list_id)?.items.find((i) => i.code === code)?.label ??
		String(code);
	/** I valori da mostrare nella riga: i sì/no veri come etichetta, gli altri «campo: valore». */
	function shown(r: Schemas['PersonRelationship']) {
		return fields.flatMap((f) => {
			const v = values(r)[f.key];
			if (v == null || v === '' || v === false || (Array.isArray(v) && v.length === 0)) return [];
			if (v === true) return [{ key: f.key, flag: true, text: f.label }];
			const text =
				f.type === 'date'
					? date(String(v))
					: f.type === 'choice'
						? itemLabel(f, v)
						: Array.isArray(v)
							? v.map((c) => itemLabel(f, c)).join(', ')
							: String(v);
			return [{ key: f.key, flag: false, text: `${f.label}: ${text}` }];
		});
	}
	/** Solo i valori dati; i testi vuoti non contano. */
	const given = (c: Record<string, unknown>) =>
		Object.fromEntries(
			Object.entries(c).filter(
				([, v]) => v != null && v !== '' && !(Array.isArray(v) && v.length === 0)
			)
		);

	const signers = $derived(guardians.filter((g) => !g.valid_to && g.can_sign));
	const chosen = $derived(types.find((t) => t.id === form.type));
	// la dichiarazione serve solo se la regola la ammette e qualche tutore non autorizza
	const declarable = $derived(
		chosen?.guardian_consent_rule === 'one_with_declaration' &&
			form.guardians.length > 0 &&
			form.guardians.length < signers.length
	);
	const hint = (t: Schemas['RelationshipType'], age: number) =>
		t.guardian_consent_rule === 'both'
			? m.rel_guardian_hint_both({ age })
			: t.guardian_consent_rule === 'one_with_declaration'
				? m.rel_guardian_hint_declaration({ age })
				: m.rel_guardian_hint({ age });

	async function add() {
		error = null;
		try {
			types = (await api<Schemas['RelationshipType'][]>('/relationship-types')).filter(
				(t) => t.active
			);
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
			return;
		}
		custom = blank();
		form = {
			type: types[0]?.id ?? '',
			from: today(),
			to: '',
			section: '',
			// tutti i tutori che possono firmare: chi non autorizza si toglie
			guardians: signers.map((g) => g.person_id),
			declaration: false,
			note: ''
		};
		open = true;
	}

	const save = () =>
		api('/person-relationships', {
			method: 'POST',
			body: {
				relationship_type_id: form.type,
				person_id: person.id,
				valid_from: form.from || null,
				guardian_consent_person_ids: chosen?.guardian_consent_under != null ? form.guardians : [],
				guardian_declaration: declarable && form.declaration,
				note: form.note || null,
				custom: given(custom) as Schemas['NewRelationship']['custom']
			} satisfies Schemas['NewRelationship']
		});

	async function edit(r: Schemas['PersonRelationship']) {
		error = null;
		try {
			sections = (await api<Schemas['Structure']>('/structure')).units;
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
			return;
		}
		editing = r;
		form = {
			...form,
			from: r.valid_from,
			to: r.valid_to ?? '',
			section: r.section_id ?? '',
			note: r.note ?? ''
		};
		custom = { ...blank(), ...values(r) };
		editOpen = true;
	}

	async function saveEdit() {
		await api(`/person-relationships/${editing?.id}`, {
			method: 'PUT',
			body: {
				section_id: form.section || null,
				valid_from: form.from,
				valid_to: form.to || null,
				note: form.note || null
			} satisfies Schemas['RelationshipChange']
		});
		if (fields.length > 0) await saveCustom();
	}

	/** Solo i campi cambiati; i testi vuoti tolgono il valore. */
	function saveCustom() {
		const before = editing ? values(editing) : {};
		const changed = Object.fromEntries(
			Object.entries(custom)
				.map(([k, v]) => [k, v === '' ? null : v])
				.filter(([k, v]) => JSON.stringify(v) !== JSON.stringify(before[k as string] ?? null))
		);
		return api(`/person-relationships/${editing?.id}/custom`, { method: 'PUT', body: changed });
	}

	// chiudere un rapporto si conferma
	let confirmation = $state<Confirmation | null>(null);
	type R = Schemas['PersonRelationship'];
	const end = (r: R) =>
		(confirmation = {
			title: m.rel_end({ name: r.type_name }),
			run: () => api(`/person-relationships/${r.id}/ending`, { method: 'POST' })
		});
	const columns: Column<R>[] = [
		{ label: m.rel_type(), cell: typeCell, primary: true },
		{ label: m.staff_period(), cell: periodCell },
		{ label: m.access_note(), cell: noteCell, from: 'lg', has: (r) => !!r.note }
	];
</script>

{#snippet typeCell(r: R)}
	<span class="flex flex-col gap-1">
		<span class="font-medium">{r.type_name}</span>
		{#if shown(r).length > 0 || r.guardian_consents.length > 0}
			<span class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
				{#each shown(r) as v (v.key)}
					{#if v.flag}<Badge variant="outline">{v.text}</Badge>{:else}<span>{v.text}</span>{/if}
				{/each}
				{#if r.guardian_consents.length > 0}
					<span
						>{m.rel_authorized_by({
							name: r.guardian_consents
								.map((g) =>
									g.declaration ? `${g.name} (${m.consents_declaration_short()})` : g.name
								)
								.join(', ')
						})}</span
					>
				{/if}
			</span>
		{/if}
	</span>
{/snippet}
{#snippet periodCell(r: R)}
	{r.valid_to
		? m.access_period({ from: date(r.valid_from), to: date(r.valid_to) })
		: m.access_since({ from: date(r.valid_from) })}
{/snippet}
{#snippet noteCell(r: R)}{r.note ?? ''}{/snippet}
{#snippet menu(r: R)}
	<RowMenu
		name={r.type_name}
		actions={[
			{ label: m.edit(), onselect: () => edit(r) },
			...(r.active ? [{ label: m.rel_end({ name: r.type_name }), onselect: () => end(r) }] : [])
		]}
		remove={{ run: () => api(`/person-relationships/${r.id}`, { method: 'DELETE' }) }}
	/>
{/snippet}

<PageSection bare title={m.rel_title()}>
	{#snippet action()}<Button size="sm" variant="outline" onclick={add}>
			<PlusIcon data-icon="inline-start" />
			{m.rel_add()}
		</Button>{/snippet}
	<div class="flex flex-col gap-3">
		{#if error}<ErrorAlert message={error} />{/if}
		{#if relationships.length === 0}
			<EmptyState compact title={m.rel_empty()} />
		{:else}
			<DataTable
				rows={relationships}
				key={(r) => r.id}
				name={(r) => r.type_name}
				label={m.rel_title()}
				muted={(r) => !r.active}
				{columns}
				{menu}
			/>
		{/if}
	</div>
</PageSection>

<FormDialog
	bind:open
	title={m.rel_add()}
	description={`${person.first_name} ${person.last_name}`}
	onsubmit={save}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="rel-type">{m.rel_type()}</Field.FieldLabel>
			<Choice
				id="rel-type"
				items={types.map((t) => ({ value: t.id, label: t.name }))}
				bind:value={form.type}
			/>
			{#if types.length === 0}
				<Field.FieldDescription>{m.rel_no_types()}</Field.FieldDescription>
			{/if}
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="rel-from">{m.season_starts()}</Field.FieldLabel>
			<DatePicker id="rel-from" bind:value={form.from} />
		</Field.Field>
		{#if chosen?.guardian_consent_under != null}
			<Field.FieldSet>
				<Field.FieldLegend variant="label">{m.rel_guardian()}</Field.FieldLegend>
				<Field.FieldDescription>
					{hint(chosen, chosen.guardian_consent_under)}
				</Field.FieldDescription>
				<Field.FieldGroup class="gap-3">
					{#each signers as g (g.person_id)}
						<Field.Field orientation="horizontal">
							<Checkbox
								id="rel-guardian-{g.person_id}"
								checked={form.guardians.includes(g.person_id)}
								onCheckedChange={(on) =>
									(form.guardians = on
										? [...form.guardians, g.person_id]
										: form.guardians.filter((id) => id !== g.person_id))}
							/>
							<Field.FieldLabel for="rel-guardian-{g.person_id}" class="font-normal">
								{g.first_name}
								{g.last_name}
							</Field.FieldLabel>
						</Field.Field>
					{:else}
						<Field.FieldDescription>{m.rel_no_guardians()}</Field.FieldDescription>
					{/each}
					{#if declarable}
						<Field.Field orientation="horizontal">
							<Checkbox id="rel-declaration" bind:checked={form.declaration} />
							<Field.FieldLabel for="rel-declaration" class="font-normal">
								{m.signatures_declaration()}
							</Field.FieldLabel>
						</Field.Field>
					{/if}
				</Field.FieldGroup>
			</Field.FieldSet>
		{/if}
		<Field.Field>
			<Field.FieldLabel for="rel-note">{m.access_note()}</Field.FieldLabel>
			<Input id="rel-note" bind:value={form.note} />
		</Field.Field>
	</Field.FieldGroup>
	{#if fields.length > 0}<CustomFieldInputs
			{fields}
			{lists}
			bind:form={custom}
			prefix="rel-cf"
		/>{/if}
</FormDialog>

<FormDialog
	bind:open={editOpen}
	title={editing?.type_name ?? ''}
	description={`${person.first_name} ${person.last_name}`}
	onsubmit={saveEdit}
>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="rel-edit-from">{m.season_starts()}</Field.FieldLabel>
				<DatePicker id="rel-edit-from" required bind:value={form.from} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="rel-edit-to">{m.season_ends()}</Field.FieldLabel>
				<DatePicker id="rel-edit-to" min={form.from} bind:value={form.to} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="rel-edit-section"
				>{term(page.data.terms ?? [], 'section')}</Field.FieldLabel
			>
			<Choice
				id="rel-edit-section"
				items={[
					{ value: '', label: '—' },
					...sections
						.filter((s) => s.active || s.id === form.section)
						.map((s) => ({ value: s.id, label: s.name }))
				]}
				bind:value={form.section}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="rel-edit-note">{m.access_note()}</Field.FieldLabel>
			<Input id="rel-edit-note" bind:value={form.note} />
		</Field.Field>
	</Field.FieldGroup>
	{#if fields.length > 0}
		<CustomFieldInputs {fields} {lists} bind:form={custom} prefix="rel-edit-cf" />
	{/if}
</FormDialog>

<ConfirmDialog bind:confirmation />
