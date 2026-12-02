<script lang="ts">
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Switch } from '#lib/components/ui/switch/index.js';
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

	function newType() {
		type = { code: '', name: '' };
		typeOpen = true;
	}
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{term(page.data.terms ?? [], 'section', { plural: true })}</h2></Card.Title>
		<Card.Description>{m.org_units_description()}</Card.Description>
	</Card.Header>
	<Card.Content>
		{#if structure.units.length === 0}
			<p class="text-sm text-muted-foreground">{m.org_units_empty()}</p>
		{:else}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each structure.units as unit (unit.id)}
					<li class="flex items-center gap-3 px-3 py-2" class:opacity-60={!unit.active}>
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="truncate font-medium">{unit.name}</span>
							<div class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
								{#if typeName(unit.unit_type_id)}
									<Badge variant="secondary">{typeName(unit.unit_type_id)}</Badge>
								{/if}
								{#if !unit.active}<Badge variant="outline">{m.org_inactive()}</Badge>{/if}
								<span>{entityName(unit.legal_entity_id)}</span>
							</div>
						</div>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.org_edit({ name: unit.name })}
							onclick={() => edit(unit)}
						>
							<PencilIcon />
						</Button>
					</li>
				{/each}
			</ul>
		{/if}
	</Card.Content>
	<Card.Footer class="flex flex-wrap gap-2">
		<Button
			variant="outline"
			disabled={structure.legal_entities.length === 0}
			onclick={() => edit()}
		>
			<PlusIcon data-icon="inline-start" />
			{m.org_unit_new()}
		</Button>
		<Button variant="ghost" onclick={newType}>{m.org_unit_type_new()}</Button>
		{#if structure.legal_entities.length === 0}
			<p class="w-full text-sm text-muted-foreground">{m.org_units_need_entity()}</p>
		{/if}
	</Card.Footer>
</Card.Root>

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
		<Field.Field orientation="horizontal">
			<Field.FieldLabel for="unit-active">{m.org_active()}</Field.FieldLabel>
			<Switch id="unit-active" bind:checked={form.active} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={typeOpen}
	title={m.org_unit_type_new()}
	description={m.org_unit_type_hint()}
	onsubmit={() => api('/unit-types', { method: 'POST', body: type })}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="type-name">{m.org_name()}</Field.FieldLabel>
			<Input
				id="type-name"
				required
				bind:value={type.name}
				oninput={() => (type.code = slug(type.name))}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="type-code">{m.org_code()}</Field.FieldLabel>
			<Input id="type-code" class="font-mono" required bind:value={type.code} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
