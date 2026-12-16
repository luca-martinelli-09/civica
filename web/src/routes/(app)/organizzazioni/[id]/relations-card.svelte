<script lang="ts">
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import Combobox, { type ComboItem } from '#lib/components/app/combobox.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { searchOrganizations } from '#lib/search.js';

	let {
		organization,
		relations
	}: { organization: Schemas['Organization']; relations: Schemas['OrganizationLink'][] } = $props();

	let open = $state(false);
	let types = $state<Schemas['RelationType'][]>([]);
	let error = $state<string | null>(null);
	let type = $state('');
	let picked = $state<ComboItem | null>(null);
	let role = $state('');
	let note = $state('');
	let from = $state('');
	let to = $state('');
	let editing = $state<Schemas['OrganizationLink'] | null>(null);

	async function add() {
		error = null;
		editing = null;
		try {
			// da un'organizzazione si può andare solo verso un'altra organizzazione
			types = (await api<Schemas['RelationType'][]>('/relation-types')).filter(
				(t) => t.active && t.source === 'organization'
			);
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
			return;
		}
		type = types[0]?.id ?? '';
		picked = null;
		role = '';
		note = '';
		open = true;
	}

	function edit(r: Schemas['OrganizationLink']) {
		editing = r;
		role = r.role ?? '';
		note = r.note ?? '';
		from = r.valid_from;
		to = r.valid_to ?? '';
		open = true;
	}

	const search = async (q: string, signal: AbortSignal) =>
		(await searchOrganizations(q, signal)).filter((o) => o.value !== organization.id);

	function save() {
		if (editing)
			return api(`/organization-relations/${editing.id}`, {
				method: 'PUT',
				body: {
					role: role || null,
					valid_from: from,
					valid_to: to || null,
					note: note || null
				} satisfies Schemas['RelationChange']
			});
		if (!picked) return Promise.reject(new ApiError(400, 'relation.target_mismatch'));
		return api('/organization-relations', {
			method: 'POST',
			body: {
				relation_type_id: type,
				organization_id: organization.id ?? '',
				related_organization_id: picked.value,
				role: role || null,
				note: note || null
			} satisfies Schemas['NewOrganizationRelation']
		});
	}

	// chiudere una relazione si conferma
	let confirmation = $state<Confirmation | null>(null);
	const end = (r: L) =>
		(confirmation = {
			title: m.relations_end({ name: r.other_name }),
			run: () => api(`/organization-relations/${r.id}/ending`, { method: 'POST' })
		});

	type L = Schemas['OrganizationLink'];
	const columns: Column<L>[] = [
		{ label: m.relations_title(), cell: nameCell, primary: true },
		{ label: m.relations_type(), cell: typeCell },
		{ label: m.relations_role(), cell: roleCell, has: (r) => !!r.role },
		{ label: m.access_note(), cell: noteCell, from: 'lg', has: (r) => !!r.note }
	];
</script>

{#snippet nameCell(r: L)}
	{#if r.other_person_id}
		<a
			class="font-medium underline-offset-4 hover:underline"
			href={resolve('/(app)/persone/[id]', { id: r.other_person_id })}>{r.other_name}</a
		>
	{:else if r.other_organization_id}
		<a
			class="font-medium underline-offset-4 hover:underline"
			href={resolve('/(app)/organizzazioni/[id]', { id: r.other_organization_id })}
			>{r.other_name}</a
		>
	{:else}
		<span class="font-medium">{r.other_name}</span>
	{/if}
{/snippet}
{#snippet typeCell(r: L)}
	<Badge variant="secondary">
		{r.direction === 'outgoing' ? r.type_name : m.orgs_relations_incoming({ type: r.type_name })}
	</Badge>
{/snippet}
{#snippet roleCell(r: L)}{r.role ?? '—'}{/snippet}
{#snippet noteCell(r: L)}{r.note ?? '—'}{/snippet}
{#snippet menu(r: L)}
	{#if r.direction === 'outgoing'}
		<RowMenu
			name={r.other_name}
			actions={[
				{ label: m.edit(), onselect: () => edit(r) },
				...(r.active ? [{ label: m.close(), onselect: () => end(r) }] : [])
			]}
			remove={{ run: () => api(`/organization-relations/${r.id}`, { method: 'DELETE' }) }}
		/>
	{/if}
{/snippet}

<PageSection bare title={m.relations_title()}>
	{#snippet action()}
		<Button size="sm" variant="outline" onclick={add}>
			<PlusIcon data-icon="inline-start" />
			{m.relations_add()}
		</Button>
	{/snippet}
	{#if error}<ErrorAlert message={error} />{/if}
	<DataTable
		rows={relations}
		key={(r) => r.id}
		name={(r) => r.other_name}
		label={m.relations_title()}
		{columns}
		{menu}
		muted={(r) => !r.active}
		empty={{ title: m.orgs_relations_empty() }}
	/>
</PageSection>

<ConfirmDialog bind:confirmation />

<FormDialog
	bind:open
	title={editing ? m.relations_edit() : m.relations_add()}
	description={organization.name}
	onsubmit={save}
>
	<Field.FieldGroup>
		{#if editing}
			<p class="text-sm">{editing.type_name} · {editing.other_name}</p>
			<div class="grid gap-4 sm:grid-cols-2">
				<Field.Field>
					<Field.FieldLabel for="orel-from">{m.season_starts()}</Field.FieldLabel>
					<DatePicker id="orel-from" required bind:value={from} />
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="orel-to">{m.season_ends()}</Field.FieldLabel>
					<DatePicker id="orel-to" min={from} bind:value={to} />
				</Field.Field>
			</div>
		{:else}
			<Field.Field>
				<Field.FieldLabel for="orel-type">{m.relations_type()}</Field.FieldLabel>
				<Choice
					id="orel-type"
					items={types.map((t) => ({ value: t.id, label: t.name }))}
					bind:value={type}
				/>
				{#if types.length === 0}<Field.FieldDescription
						>{m.relations_no_types()}</Field.FieldDescription
					>{/if}
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="orel-search">{m.orgs_search()}</Field.FieldLabel>
				<Combobox id="orel-search" {search} bind:value={picked} />
			</Field.Field>
		{/if}
		<Field.Field>
			<Field.FieldLabel for="orel-role">{m.relations_role()}</Field.FieldLabel>
			<Input id="orel-role" bind:value={role} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="orel-note">{m.access_note()}</Field.FieldLabel>
			<Input id="orel-note" bind:value={note} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
