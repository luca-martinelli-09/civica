<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { page } from '$app/state';
	import { slug } from '#lib/slug.js';
	import { term } from '#lib/terms.js';

	let { structure }: { structure: Schemas['Structure'] } = $props();

	let open = $state(false);
	let typeOpen = $state(false);
	let editing = $state<string | null>(null);
	let codeTouched = $state(false);
	let form = $state({ code: '', name: '', legal_entity_id: '', unit_type_id: '', active: true });
	let type = $state({ code: '', name: '' });

	const entityName = (id: string) => structure.legal_entities.find((e) => e.id === id)?.name ?? '';
	const typeName = (id: string | null | undefined) =>
		structure.unit_types.find((t) => t.id === id)?.name;

	function edit(unit?: Schemas['Unit']) {
		editing = unit?.id ?? null;
		codeTouched = !!unit;
		form = unit
			? { ...unit, unit_type_id: unit.unit_type_id ?? '' }
			: {
					code: '',
					name: '',
					legal_entity_id: structure.legal_entities[0]?.id ?? '',
					unit_type_id: '',
					active: true
				};
		open = true;
	}

	function save() {
		const body: Schemas['UnitInput'] = { ...form, unit_type_id: form.unit_type_id || null };
		return editing
			? api(`/units/${editing}`, { method: 'PUT', body })
			: api('/units', { method: 'POST', body });
	}

	let editingType = $state<string | null>(null);
	function editType(t?: Schemas['UnitType']) {
		editingType = t?.id ?? null;
		type = t ? { code: t.code, name: t.name } : { code: '', name: '' };
		typeOpen = true;
	}

	type U = Schemas['Unit'];
	const columns: Column<U>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.org_unit_type(), cell: typeCell, has: (u) => !!typeName(u.unit_type_id) },
		{ label: m.org_unit_entity(), cell: entityCell }
	];
</script>

{#snippet nameCell(u: U)}
	<span class="flex flex-wrap items-center gap-1">
		<span class="font-medium">{u.name}</span>
		{#if !u.active}<Badge variant="outline">{m.org_inactive()}</Badge>{/if}
	</span>
{/snippet}
{#snippet typeCell(u: U)}
	{#if typeName(u.unit_type_id)}<Badge variant="secondary">{typeName(u.unit_type_id)}</Badge
		>{:else}—{/if}
{/snippet}
{#snippet entityCell(u: U)}{entityName(u.legal_entity_id)}{/snippet}
{#snippet menu(u: U)}
	<RowMenu
		name={u.name}
		actions={[{ label: m.edit(), onselect: () => edit(u) }]}
		remove={{ run: () => api(`/units/${u.id}`, { method: 'DELETE' }) }}
	/>
{/snippet}

<PageSection bare title={term(page.data.terms ?? [], 'section', { plural: true })}>
	{#snippet description()}{m.org_units_description()}{/snippet}
	{#snippet action()}
		<Button variant="ghost" size="sm" onclick={() => editType()}>{m.org_unit_type_new()}</Button>
		<Button
			size="sm"
			variant="outline"
			disabled={structure.legal_entities.length === 0}
			onclick={() => edit()}
		>
			<PlusIcon data-icon="inline-start" />
			{m.org_unit_new()}
		</Button>
	{/snippet}
	<DataTable
		rows={structure.units}
		key={(u) => u.id}
		name={(u) => u.name}
		label={term(page.data.terms ?? [], 'section', { plural: true })}
		muted={(u) => !u.active}
		{columns}
		{menu}
		empty={{ title: m.org_units_empty() }}
	/>
	{#if structure.unit_types.length}
		<div class="flex flex-wrap items-center gap-2 text-sm">
			<span class="text-muted-foreground">{m.org_unit_types()}</span>
			{#each structure.unit_types as t (t.id)}
				<span class="flex items-center rounded-md border pl-3">
					{t.name}
					<RowMenu
						name={t.name}
						actions={[{ label: m.edit(), onselect: () => editType(t) }]}
						remove={{ run: () => api(`/unit-types/${t.id}`, { method: 'DELETE' }) }}
					/>
				</span>
			{/each}
		</div>
	{/if}
	{#if structure.legal_entities.length === 0}
		<p class="text-sm text-muted-foreground">{m.org_units_need_entity()}</p>
	{/if}
</PageSection>

<FormDialog bind:open title={editing ? form.name : m.org_unit_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="unit-name">{m.org_name()}</Field.FieldLabel>
			<Input
				id="unit-name"
				required
				bind:value={form.name}
				oninput={() => !codeTouched && (form.code = slug(form.name))}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="unit-code">{m.org_code()}</Field.FieldLabel>
			<Input
				id="unit-code"
				class="font-mono"
				required
				bind:value={form.code}
				oninput={() => (codeTouched = true)}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="unit-entity">{m.org_unit_entity()}</Field.FieldLabel>
			<Choice
				id="unit-entity"
				items={structure.legal_entities.map((e) => ({ value: e.id, label: e.name }))}
				bind:value={form.legal_entity_id}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="unit-type">{m.org_unit_type()}</Field.FieldLabel>
			<Choice
				id="unit-type"
				items={[
					{ value: '', label: '—' },
					...structure.unit_types.map((t) => ({ value: t.id, label: t.name }))
				]}
				bind:value={form.unit_type_id}
			/>
		</Field.Field>
		<SwitchField id="unit-active" label={m.org_active()} bind:checked={form.active} />
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={typeOpen}
	title={editingType ? m.org_unit_type_edit() : m.org_unit_type_new()}
	description={m.org_unit_type_hint()}
	onsubmit={() =>
		editingType
			? api(`/unit-types/${editingType}`, { method: 'PUT', body: type })
			: api('/unit-types', { method: 'POST', body: type })}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="type-name">{m.org_name()}</Field.FieldLabel>
			<Input
				id="type-name"
				required
				bind:value={type.name}
				oninput={() => !editingType && (type.code = slug(type.name))}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="type-code">{m.org_code()}</Field.FieldLabel>
			<Input id="type-code" class="font-mono" required bind:value={type.code} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
