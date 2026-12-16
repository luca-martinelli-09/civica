<script lang="ts">
	import { reload } from '#lib/reload.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import Pagination from '#lib/components/app/pagination.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { dateTime as when } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Esportazioni personalizzate salvate e storico dei file preparati o inviati. */
	let {
		exports,
		listName,
		onopen
	}: {
		exports: Schemas['Exports'];
		listName: (code: string) => string;
		onopen: (t: Schemas['ExportTemplate']) => void;
	} = $props();

	type Exports = Schemas['Exports'];
	let error = $state<string | null>(null);
	const statuses: Record<string, () => string> = {
		queued: m.exp_run_queued,
		done: m.exp_run_done,
		failed: m.exp_run_failed
	};

	async function background(id: string) {
		error = null;
		try {
			await api(`/export-templates/${id}/runs`, { method: 'POST' });
			await reload();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}

	type T = Schemas['ExportTemplate'];
	type R = Exports['runs']['items'][number];
	const templateColumns: Column<T>[] = [
		{ label: m.exp_name(), cell: templateCell, primary: true },
		{ label: m.exp_format(), cell: formatCell, from: 'lg' }
	];
	const runColumns: Column<R>[] = [
		{ label: m.exp_name(), cell: runCell, primary: true },
		{ label: m.set_col_status(), cell: runStatus, end: true }
	];
</script>

{#snippet templateCell(t: T)}
	<span class="font-medium">{t.name}</span>
	<span class="block text-xs text-muted-foreground">{listName(t.dataset)}</span>
{/snippet}
{#snippet formatCell(t: T)}
	{t.format.toUpperCase()}
	{#if t.schedule_day}
		<Badge variant="secondary">{m.exp_monthly({ day: t.schedule_day })}</Badge>
		<span class="text-xs text-muted-foreground">{t.recipients.join(', ')}</span>
	{/if}
{/snippet}
{#snippet templateMenu(t: T)}
	<RowMenu
		name={t.name}
		actions={[
			{ label: m.exp_open(), onselect: () => onopen(t) },
			{ label: m.exp_download_now(), href: `/api/export-templates/${t.id}/file` },
			{ label: m.exp_background(), onselect: () => background(t.id) }
		]}
		remove={{ run: () => api(`/export-templates/${t.id}`, { method: 'DELETE' }) }}
	/>
{/snippet}
{#snippet runCell(r: R)}
	<span class="font-medium">{r.template_name}</span>
	<span class="block text-xs text-muted-foreground">
		{when(r.created_at)} · {r.trigger === 'schedule' ? m.exp_by_email() : m.exp_by_hand()}
		{#if r.rows != null}· {m.exp_rows({ count: r.rows })}{/if}
	</span>
{/snippet}
{#snippet runStatus(r: R)}
	<Badge variant={r.status === 'failed' ? 'destructive' : 'secondary'}>
		{statuses[r.status]?.() ?? r.status}
	</Badge>
{/snippet}
{#snippet runMenu(r: R)}
	{#if r.status === 'done'}
		<RowMenu
			name={r.template_name}
			actions={[
				{ label: r.file_name ?? m.exp_download_now(), href: `/api/export-runs/${r.id}/file` }
			]}
		/>
	{/if}
{/snippet}

{#if error}<ErrorAlert message={error} />{/if}

<PageSection bare title={m.exp_saved()}>
	{#snippet description()}{m.exp_saved_hint()}{/snippet}
	<DataTable
		rows={exports.templates}
		key={(t) => t.id}
		name={(t) => t.name}
		label={m.exp_saved()}
		columns={templateColumns}
		menu={templateMenu}
		empty={{ title: m.exp_none() }}
	/>
</PageSection>

<PageSection bare title={m.exp_runs()}>
	{#snippet description()}{m.exp_runs_hint()}{/snippet}
	{#snippet action()}
		<Button size="sm" variant="outline" onclick={() => reload()}>{m.exp_refresh()}</Button>
	{/snippet}
	<DataTable
		rows={exports.runs.items}
		key={(r) => r.id}
		label={m.exp_runs()}
		columns={runColumns}
		menu={runMenu}
		empty={{ title: m.exp_no_runs() }}
	/>
	<Pagination total={exports.runs.total} perPage={exports.runs.per_page} />
</PageSection>
