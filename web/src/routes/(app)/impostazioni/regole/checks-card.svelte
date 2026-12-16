<script lang="ts">
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { severityLabel, severityVariant } from '#lib/severity.js';
	import { operations } from './checks.js';

	let { checks }: { checks: Schemas['Check'][] } = $props();

	const edit = (id: string) => resolve('/(app)/impostazioni/regole/controlli/[id]', { id });

	let error = $state<string | null>(null);
	let flagged = $state<{ name: string; people: Schemas['FlaggedPerson'][] } | null>(null);

	async function people(c: Schemas['Check']) {
		error = null;
		try {
			const list = await api<Schemas['FlaggedPerson'][]>(`/consistency-checks/${c.id}/people`);
			flagged = { name: c.name, people: list };
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}

	type C = Schemas['Check'];
	const columns: Column<C>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.checks_severity(), cell: severityCell, end: true },
		{ label: m.checks_enforce_on(), cell: enforceCell, from: 'lg' }
	];

	type P = Schemas['FlaggedPerson'];
	const peopleColumns: Column<P>[] = [{ label: m.org_name(), cell: personCell, primary: true }];
</script>

{#snippet personCell(p: P)}
	<a class="hover:underline" href={resolve('/(app)/persone/[id]', { id: p.id })}
		>{p.last_name} {p.first_name}</a
	>
{/snippet}

{#snippet nameCell(c: C)}<span class="font-medium">{c.name}</span>{/snippet}
{#snippet severityCell(c: C)}
	<span class="flex flex-wrap gap-1">
		<Badge variant={severityVariant(c.severity)}>{severityLabel(c.severity)}</Badge>
		{#if !c.active}<Badge variant="outline">{m.checks_inactive()}</Badge>{/if}
	</span>
{/snippet}
{#snippet enforceCell(c: C)}
	{c.enforce_on.length
		? c.enforce_on.map((o) => operations[o]?.() ?? o).join(', ')
		: m.checks_enforce_none()}
{/snippet}
{#snippet menu(c: C)}
	<RowMenu
		name={c.name}
		actions={[
			{ label: m.edit(), href: edit(c.id) },
			{ label: m.checks_people_action(), onselect: () => people(c) }
		]}
		remove={{ run: () => api(`/consistency-checks/${c.id}`, { method: 'DELETE' }) }}
	/>
{/snippet}

<PageSection bare title={m.checks_title()}>
	{#snippet description()}{m.checks_description()}{/snippet}
	{#snippet action()}
		<Button size="sm" variant="outline" href={edit('nuovo')}>
			<PlusIcon data-icon="inline-start" />
			{m.checks_new()}
		</Button>
	{/snippet}
	{#if error}<ErrorAlert message={error} />{/if}
	<DataTable
		rows={checks}
		key={(c) => c.id}
		name={(c) => c.name}
		label={m.checks_title()}
		{columns}
		{menu}
		muted={(c) => !c.active}
		empty={{ title: m.checks_empty() }}
	/>
</PageSection>

<Dialog.Root open={flagged !== null} onOpenChange={(o) => !o && (flagged = null)}>
	<Dialog.Content>
		<Dialog.Header>
			<Dialog.Title>{flagged ? m.checks_people({ name: flagged.name }) : ''}</Dialog.Title>
		</Dialog.Header>
		<DataTable
			rows={flagged?.people ?? []}
			key={(p) => p.id}
			label={m.checks_people({ name: flagged?.name ?? '' })}
			columns={peopleColumns}
			empty={{ title: m.checks_people_empty() }}
		/>
	</Dialog.Content>
</Dialog.Root>
