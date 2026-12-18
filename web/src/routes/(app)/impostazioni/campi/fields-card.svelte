<script lang="ts">
	import LockIcon from '@lucide/svelte/icons/lock';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, UserError, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';

	let {
		groups,
		lists,
		roles,
		entity = 'party',
		categories = []
	}: {
		groups: Schemas['FieldGroup'][];
		lists: Schemas['OptionList'][];
		roles: Schemas['Role'][];
		/** `party` (persone e organizzazioni), `relationship`, `asset` o `membership` (i soci): i dati particolari stanno solo sulle persone. */
		entity?: 'party' | 'relationship' | 'asset' | 'membership';
		/** Per i beni: le categorie a cui si può legare un gruppo. */
		categories?: Schemas['AssetCategory'][];
	} = $props();
	type Target = 'person' | 'organization' | 'party';
	const targets: [Target, () => string][] = [
		['person', m.fields_applies_person],
		['organization', m.fields_applies_organization],
		['party', m.fields_applies_party]
	];
	const targetLabel = (t: string) => targets.find(([k]) => k === t)?.[1]() ?? t;
	const titles = {
		party: [m.fields_party_title, m.fields_party_description],
		relationship: [m.fields_relationship_title, m.fields_relationship_description],
		asset: [m.fields_asset_title, m.fields_asset_description],
		membership: [m.fields_membership_title, m.fields_membership_description]
	};
	const categoryName = (code?: string | null) =>
		code
			? (categories.find((c) => c.code === code)?.name ?? code)
			: m.fields_group_all_categories();

	type Def = Schemas['FieldDef'];
	const types: [Schemas['FieldType'], () => string][] = [
		['text', m.field_type_text],
		['long_text', m.field_type_long_text],
		['number', m.field_type_number],
		['date', m.field_type_date],
		['boolean', m.field_type_boolean],
		['choice', m.field_type_choice],
		['multi_choice', m.field_type_multi_choice]
	];
	const allClasses: [Schemas['PrivacyClass'], () => string][] = [
		['common', m.privacy_common],
		['restricted', m.privacy_restricted],
		['special', m.privacy_special]
	];
	const portalModes: [Schemas['PortalAccess'], () => string][] = [
		['hidden', m.field_portal_hidden],
		['read', m.field_portal_read],
		['edit', m.field_portal_edit]
	];
	// l'area riservata mostra i campi delle persone: non quelli delle sole organizzazioni
	const forPeople = (groupId: string) =>
		entity === 'party' && groups.find((g) => g.id === groupId)?.entity !== 'organization';
	// i dati particolari stanno solo sulle persone: nei gruppi delle sole persone
	const peopleOnly = (groupId: string) =>
		entity === 'party' && groups.find((g) => g.id === groupId)?.entity === 'person';
	// la piattaforma propone "particolare" per i nomi tipici dei dati sanitari (art. 9 GDPR)
	const SENSITIVE = /allerg|farmac|diet|disabil|patolog|sanitar|medic|salute|intolleran|terapi/i;

	let groupOpen = $state(false);
	let groupName = $state('');
	let groupEditing = $state<string | null>(null);
	let groupCategory = $state('');
	let groupTarget = $state<Target>('person');
	let applies = $state<{ open: boolean; id: string; entity: Target }>({
		open: false,
		id: '',
		entity: 'person'
	});
	let open = $state(false);
	let editing = $state<string | null>(null);
	let keyTouched = $state(false);
	let classTouched = $state(false);
	type Form = Schemas['FieldInput'] & { read_roles: string[]; portal: Schemas['PortalAccess'] };
	let form = $state<Form>(blank(''));
	const classes = $derived(
		peopleOnly(form.group_id) ? allClasses : allClasses.filter(([k]) => k !== 'special')
	);

	function blank(group_id: string): Form {
		return {
			group_id,
			key: '',
			label: '',
			help: null,
			type: 'text',
			option_list_id: null,
			required: false,
			privacy_class: 'common',
			read_roles: [],
			active: true,
			portal: 'hidden'
		};
	}

	function edit(group: string, def?: Def) {
		editing = def?.id ?? null;
		keyTouched = classTouched = !!def;
		form = def ? { ...def, help: def.help ?? null } : blank(group);
		open = true;
	}

	function onLabel() {
		if (!keyTouched)
			form.key = slug(form.label)
				.replaceAll('-', '_')
				.replace(/^[0-9_]+/, '');
		if (peopleOnly(form.group_id) && !classTouched && SENSITIVE.test(form.label))
			form.privacy_class = 'special';
	}

	function toggleRole(key: string, on: boolean) {
		form.read_roles = on ? [...form.read_roles, key] : form.read_roles.filter((r) => r !== key);
	}

	const save = () => {
		const choice = form.type === 'choice' || form.type === 'multi_choice';
		const body = { ...form, option_list_id: choice ? form.option_list_id : null };
		return editing
			? api(`/custom-fields/${editing}`, { method: 'PUT', body })
			: api('/custom-fields', { method: 'POST', body });
	};
	const typeLabel = (t: string) => types.find(([k]) => k === t)?.[1]() ?? t;

	// il gruppo di ogni campo, per aprirlo in modifica dal menu
	const groupOf = (def: Def) => groups.find((g) => g.fields.some((f) => f.id === def.id))?.id ?? '';
	const columns: Column<Def>[] = [
		{ label: m.field_label(), cell: nameCell, primary: true },
		{ label: m.field_type(), cell: typeCell },
		{ label: m.field_privacy(), cell: privacyCell, has: (d) => d.privacy_class !== 'common' }
	];
</script>

{#snippet nameCell(def: Def)}
	<span class="flex flex-wrap items-center gap-2">
		<span class="font-medium">{def.label}</span>
		{#if def.required}<Badge variant="outline">{m.field_required()}</Badge>{/if}
	</span>
{/snippet}
{#snippet typeCell(def: Def)}{typeLabel(def.type)}{/snippet}
{#snippet privacyCell(def: Def)}
	{#if def.privacy_class !== 'common'}
		<Badge variant="outline">
			<LockIcon />
			{classes.find(([k]) => k === def.privacy_class)?.[1]()}
		</Badge>
	{:else}—{/if}
{/snippet}
{#snippet menu(def: Def)}
	<RowMenu
		name={def.label}
		actions={[{ label: m.edit(), onselect: () => edit(groupOf(def), def) }]}
		remove={{ run: () => api(`/custom-fields/${def.id}`, { method: 'DELETE' }) }}
	/>
{/snippet}

<PageSection bare title={titles[entity][0]()}>
	{#snippet description()}{titles[entity][1]()}{/snippet}
	{#snippet action()}
		<Button
			size="sm"
			variant="outline"
			onclick={() => (
				(groupEditing = null),
				(groupName = ''),
				(groupCategory = ''),
				(groupTarget = 'person'),
				(groupOpen = true)
			)}
		>
			<PlusIcon data-icon="inline-start" />
			{m.fields_group_new()}
		</Button>
	{/snippet}
	<div class="flex flex-col gap-4">
		{#each groups as group (group.id)}
			<div class="flex flex-col gap-2">
				<div class="flex items-center justify-between gap-2">
					<h3 class="flex flex-wrap items-center gap-2 text-sm font-medium text-muted-foreground">
						{entity === 'asset'
							? `${group.name} · ${categoryName(group.asset_category)}`
							: group.name}
						{#if entity === 'party'}<Badge variant="outline">{targetLabel(group.entity)}</Badge
							>{/if}
					</h3>
					<div class="flex items-center gap-1">
						<Button size="sm" variant="outline" onclick={() => edit(group.id)}>
							<PlusIcon data-icon="inline-start" />
							{m.fields_new()}
						</Button>
						<RowMenu
							name={group.name}
							actions={[
								{
									label: m.edit(),
									onselect: () => (
										(groupEditing = group.id),
										(groupName = group.name),
										(groupOpen = true)
									)
								},
								...(entity === 'party'
									? [
											{
												label: m.fields_applies_to_action(),
												onselect: () =>
													(applies = { open: true, id: group.id, entity: group.entity as Target })
											}
										]
									: [])
							]}
							remove={{ run: () => api(`/custom-field-groups/${group.id}`, { method: 'DELETE' }) }}
						/>
					</div>
				</div>
				{#if group.fields.length}
					<DataTable
						rows={group.fields}
						key={(d) => d.id}
						name={(d) => d.label}
						label={group.name}
						{columns}
						{menu}
						muted={(d) => !d.active}
					/>
				{/if}
			</div>
		{:else}
			<EmptyState title={m.fields_empty()} />
		{/each}
	</div>
</PageSection>

<FormDialog
	bind:open={groupOpen}
	title={groupEditing ? m.fields_group_edit() : m.fields_group_new()}
	onsubmit={() =>
		groupEditing
			? api(`/custom-field-groups/${groupEditing}/name`, {
					method: 'PUT',
					body: { name: groupName } satisfies Schemas['GroupNameInput']
				})
			: api('/custom-field-groups', {
					method: 'POST',
					body: {
						code: slug(groupName),
						name: groupName,
						entity: entity === 'party' ? groupTarget : entity,
						asset_category: groupCategory || null
					} satisfies Schemas['FieldGroupInput']
				})}
>
	<Field.Field>
		<Field.FieldLabel for="{entity}-group-name">{m.org_name()}</Field.FieldLabel>
		<Input
			id="{entity}-group-name"
			required
			placeholder={entity === 'asset'
				? m.fields_asset_group_placeholder()
				: m.fields_group_placeholder()}
			bind:value={groupName}
		/>
	</Field.Field>
	{#if entity === 'party' && !groupEditing}
		<Field.Field>
			<Field.FieldLabel for="group-target">{m.fields_applies_to()}</Field.FieldLabel>
			<Choice
				id="group-target"
				items={targets.map(([value, label]) => ({ value, label: label() }))}
				bind:value={groupTarget}
			/>
		</Field.Field>
	{/if}
	{#if entity === 'asset' && !groupEditing}
		<Field.Field>
			<Field.FieldLabel for="asset-group-category">{m.inventory_category()}</Field.FieldLabel>
			<Choice
				id="asset-group-category"
				items={[
					{ value: '', label: m.fields_group_all_categories() },
					...categories.map((c) => ({ value: c.code, label: c.name }))
				]}
				bind:value={groupCategory}
			/>
			<Field.FieldDescription>{m.fields_group_category_hint()}</Field.FieldDescription>
		</Field.Field>
	{/if}
</FormDialog>

<FormDialog
	bind:open={applies.open}
	title={m.fields_applies_to_action()}
	onsubmit={() =>
		api(`/custom-field-groups/${applies.id}/applies-to`, {
			method: 'PUT',
			body: { entity: applies.entity }
		}).catch((e) => {
			// un gruppo con dati particolari resta delle persone
			if (e instanceof ApiError && e.code === 'custom.value_invalid')
				throw new UserError(m.fields_applies_special());
			throw e;
		})}
>
	<Field.Field>
		<Field.FieldLabel for="group-applies">{m.fields_applies_to()}</Field.FieldLabel>
		<Choice
			id="group-applies"
			items={targets.map(([value, label]) => ({ value, label: label() }))}
			bind:value={applies.entity}
		/>
	</Field.Field>
</FormDialog>

<FormDialog bind:open title={editing ? form.label : m.fields_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="{entity}-field-label">{m.field_label()}</Field.FieldLabel>
			<Input id="{entity}-field-label" required bind:value={form.label} oninput={onLabel} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="{entity}-field-key">{m.org_code()}</Field.FieldLabel>
			<Input
				id="{entity}-field-key"
				class="font-mono"
				required
				disabled={!!editing}
				bind:value={form.key}
				oninput={() => (keyTouched = true)}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="{entity}-field-type">{m.field_type()}</Field.FieldLabel>
			<Choice
				id="{entity}-field-type"
				disabled={!!editing}
				items={types.map(([value, label]) => ({ value, label: label() }))}
				bind:value={form.type}
			/>
		</Field.Field>
		{#if form.type === 'choice' || form.type === 'multi_choice'}
			<Field.Field>
				<Field.FieldLabel for="{entity}-field-list">{m.field_list()}</Field.FieldLabel>
				<Choice
					id="{entity}-field-list"
					items={[
						{ value: '', label: '—' },
						...lists.map((list) => ({ value: list.id, label: list.name }))
					]}
					value={form.option_list_id ?? ''}
					onchange={(v) => (form.option_list_id = v || null)}
				/>
			</Field.Field>
		{/if}
		<Field.Field orientation="horizontal">
			<Checkbox id="{entity}-field-required" bind:checked={form.required} />
			<Field.FieldLabel for="{entity}-field-required" class="font-normal"
				>{m.field_required()}</Field.FieldLabel
			>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="{entity}-field-class">{m.field_privacy()}</Field.FieldLabel>
			<Choice
				id="{entity}-field-class"
				items={classes.map(([value, label]) => ({ value, label: label() }))}
				bind:value={form.privacy_class}
				onchange={() => (classTouched = true)}
			/>
			<Field.FieldDescription>{m.field_privacy_hint()}</Field.FieldDescription>
		</Field.Field>
		{#if forPeople(form.group_id)}
			<Field.Field>
				<Field.FieldLabel for="{entity}-field-portal">{m.field_portal()}</Field.FieldLabel>
				<Choice
					id="{entity}-field-portal"
					items={portalModes.map(([value, label]) => ({ value, label: label() }))}
					bind:value={form.portal}
				/>
				<Field.FieldDescription>{m.field_portal_hint()}</Field.FieldDescription>
			</Field.Field>
		{/if}
		{#if form.privacy_class !== 'common'}
			<Field.FieldSet>
				<Field.FieldLegend variant="label">{m.field_read_roles()}</Field.FieldLegend>
				<Field.FieldGroup class="gap-3">
					{#each roles as role (role.id)}
						<Field.Field orientation="horizontal">
							<Checkbox
								id="{entity}-field-role-{role.key}"
								checked={form.read_roles.includes(role.key)}
								onCheckedChange={(on) => toggleRole(role.key, on)}
							/>
							<Field.FieldLabel for="{entity}-field-role-{role.key}" class="font-normal">
								{role.name}
							</Field.FieldLabel>
						</Field.Field>
					{/each}
				</Field.FieldGroup>
			</Field.FieldSet>
		{/if}
	</Field.FieldGroup>
</FormDialog>
