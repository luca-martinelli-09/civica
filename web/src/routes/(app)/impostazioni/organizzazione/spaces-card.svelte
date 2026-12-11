<script lang="ts">
	import { resolve } from '$app/paths';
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
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';
	import SpaceDialog from './space-dialog.svelte';

	/** Spazi delle sezioni: palestre, aule, campi; uno spazio può contenerne altri (le due metà). */
	let { spaces, structure }: { spaces: Schemas['Space'][]; structure: Schemas['Structure'] } =
		$props();

	let open = $state(false);
	let editing = $state<string | null>(null);
	let codeTouched = $state(false);
	let shown = $state<Schemas['Space'] | null>(null);
	type Form = Omit<Schemas['SpaceInput'], 'parent_space_id' | 'capacity'> & {
		parent_space_id: string;
		capacity: number | null;
	};
	let form = $state<Form>({
		section_id: '',
		parent_space_id: '',
		code: '',
		name: '',
		capacity: null,
		active: true
	});

	const unitName = (id: string) => structure.units.find((u) => u.id === id)?.name ?? '';
	// in profondità: ogni spazio sotto quello che lo contiene
	const tree = $derived.by(() => {
		const out: { space: Schemas['Space']; depth: number }[] = [];
		const walk = (parent: string | null, depth: number) => {
			for (const s of spaces.filter((s) => (s.parent_space_id ?? null) === parent)) {
				out.push({ space: s, depth });
				walk(s.id, depth + 1);
			}
		};
		walk(null, 0);
		return out;
	});

	function edit(space?: Schemas['Space']) {
		editing = space?.id ?? null;
		codeTouched = !!space;
		form = space
			? { ...space, parent_space_id: space.parent_space_id ?? '', capacity: space.capacity ?? null }
			: {
					section_id: structure.units[0]?.id ?? '',
					parent_space_id: '',
					code: '',
					name: '',
					capacity: null,
					active: true
				};
		open = true;
	}

	function save() {
		const body: Schemas['SpaceInput'] = {
			...form,
			parent_space_id: form.parent_space_id || null,
			capacity: form.capacity || null
		};
		return editing
			? api(`/spaces/${editing}`, { method: 'PUT', body })
			: api('/spaces', { method: 'POST', body });
	}

	type Node = { space: Schemas['Space']; depth: number };
	const columns: Column<Node>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.spaces_section(), cell: sectionCell },
		{
			label: m.spaces_capacity(),
			cell: capacityCell,
			right: true,
			from: 'lg',
			has: (n) => !!n.space.capacity
		}
	];
</script>

{#snippet nameCell({ space, depth }: Node)}
	<span class="flex flex-wrap items-center gap-1" style:padding-left="{depth * 1.5}rem">
		<span class="font-medium">{space.name}</span>
		{#if !space.active}<Badge variant="outline">{m.org_inactive()}</Badge>{/if}
	</span>
{/snippet}
{#snippet sectionCell({ space }: Node)}{unitName(space.section_id)}{/snippet}
{#snippet capacityCell({ space }: Node)}{space.capacity ?? '—'}{/snippet}
{#snippet menu({ space }: Node)}
	<RowMenu
		name={space.name}
		actions={[
			{ label: m.edit(), onselect: () => edit(space) },
			{
				label: m.spaces_bookings(),
				href: resolve('/(app)/prenotazioni/spazi/[id]', { id: space.id })
			},
			{ label: m.spaces_occupancy(), onselect: () => (shown = space) }
		]}
	/>
{/snippet}

<PageSection title={m.spaces_title()}>
	{#snippet description()}{m.spaces_description()}{/snippet}
	{#snippet action()}
		<Button
			size="sm"
			variant="outline"
			disabled={structure.units.length === 0}
			onclick={() => edit()}
		>
			<PlusIcon data-icon="inline-start" />
			{m.spaces_new()}
		</Button>
	{/snippet}
	{#if spaces.length === 0}
		<p class="text-sm text-muted-foreground">{m.spaces_empty()}</p>
	{:else}
		<DataTable
			rows={tree}
			key={(n) => n.space.id}
			name={(n) => n.space.name}
			label={m.spaces_title()}
			muted={(n) => !n.space.active}
			{columns}
			{menu}
		/>
	{/if}
</PageSection>

<FormDialog bind:open title={editing ? form.name : m.spaces_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="space-name">{m.org_name()}</Field.FieldLabel>
			<Input
				id="space-name"
				required
				bind:value={form.name}
				oninput={() => !codeTouched && (form.code = slug(form.name))}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="space-code">{m.org_code()}</Field.FieldLabel>
			<Input
				id="space-code"
				class="font-mono"
				required
				bind:value={form.code}
				oninput={() => (codeTouched = true)}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="space-section">{m.spaces_section()}</Field.FieldLabel>
			<Choice
				id="space-section"
				items={structure.units.map((u) => ({ value: u.id, label: u.name }))}
				bind:value={form.section_id}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="space-parent">{m.spaces_parent()}</Field.FieldLabel>
			<Choice
				id="space-parent"
				items={[
					{ value: '', label: '—' },
					...spaces.filter((s) => s.id !== editing).map((s) => ({ value: s.id, label: s.name }))
				]}
				bind:value={form.parent_space_id}
			/>
			<Field.FieldDescription>{m.spaces_parent_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="space-capacity">{m.spaces_capacity()}</Field.FieldLabel>
			<Input id="space-capacity" type="number" min="1" bind:value={form.capacity} />
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Field.FieldLabel for="space-active">{m.org_active()}</Field.FieldLabel>
			<Switch id="space-active" bind:checked={form.active} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<SpaceDialog bind:space={shown} />
