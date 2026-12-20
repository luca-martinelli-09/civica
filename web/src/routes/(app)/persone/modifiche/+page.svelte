<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { reload } from '#lib/reload.js';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** La cronologia delle modifiche in massa, da cui si annulla quella eseguita. */
	let { data }: PageProps = $props();
	type Change = Schemas['BulkChange'];
	let error = $state<string | null>(null);
	let notice = $state<string | null>(null);
	let pending = $state<string | null>(null);

	const columns: Column<Change>[] = [
		{ label: m.bulk_history_when(), cell: whenCell },
		{ label: m.bulk_history_what(), cell: whatCell, primary: true },
		{ label: m.bulk_history_outcome(), cell: outcomeCell }
	];

	/** Cosa ha cambiato, in una riga. */
	function what(c: Change): string {
		const v = c.values as Record<string, unknown>;
		const on = c.entity === 'memberships' ? m.bulk_history_members() : m.bulk_history_people();
		const text = (() => {
			switch (c.action) {
				case 'set_category':
					return m.bulk_history_category({ value: String(v.category ?? '') });
				case 'set_status':
					return m.bulk_history_status({ value: String(v.code ?? '') });
				case 'set_archived':
					return v.archived ? m.bulk_archive_do() : m.bulk_archive_undo();
				case 'add_tag':
					return m.bulk_history_tag_added({ value: String(v.tag ?? '') });
				case 'remove_tag':
					return m.bulk_history_tag_removed({ value: String(v.tag ?? '') });
				case 'request_review':
					return m.data_review_request();
				default:
					return m.bulk_history_fields({ keys: Object.keys(v).join(', ') });
			}
		})();
		return `${on} · ${text}`;
	}

	async function undo(c: Change) {
		error = notice = null;
		pending = c.id;
		try {
			const done = await api<Change>(`/bulk-changes/${c.id}/reversal`, { method: 'POST' });
			notice = m.bulk_history_undone({ changed: done.changed, skipped: done.skipped });
			await reload();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			pending = null;
		}
	}
</script>

<svelte:head>
	<title>{m.bulk_history_title()} · {m.app_name()}</title>
</svelte:head>

<PageHeader
	crumbs={[{ label: m.nav_parties(), href: `${resolve('/(app)/anagrafica')}?tipo=persone` }]}
	title={m.bulk_history_title()}
	description={m.bulk_history_description()}
/>

{#if error}<ErrorAlert message={error} />{/if}
{#if notice}
	<Alert.Root><Alert.Title>{notice}</Alert.Title></Alert.Root>
{/if}

{#snippet whenCell(c: Change)}{dateTime(c.created_at)}{/snippet}
{#snippet whatCell(c: Change)}{what(c)}{/snippet}
{#snippet outcomeCell(c: Change)}
	<span class="flex flex-wrap items-center gap-2">
		{#if c.status === 'undone'}
			<Chip tone="muted">{m.bulk_history_status_undone()}</Chip>
		{/if}
		{m.bulk_history_counts({ changed: c.changed, skipped: c.skipped })}
	</span>
{/snippet}
{#snippet menu(c: Change)}
	{#if c.status === 'applied'}
		<Button size="sm" variant="outline" disabled={pending !== null} onclick={() => undo(c)}>
			{m.bulk_edit_undo()}
		</Button>
	{/if}
{/snippet}

<DataTable
	rows={data.changes}
	key={(c) => c.id}
	label={m.bulk_history_title()}
	{columns}
	{menu}
	empty={{ title: m.bulk_history_none(), description: m.bulk_history_description() }}
/>
