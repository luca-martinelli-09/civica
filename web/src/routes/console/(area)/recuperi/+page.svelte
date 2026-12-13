<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { toast } from '#lib/toast.svelte.js';
	import type { PageProps } from './$types';

	/** I recuperi dell'accesso: l'attesa, le opposizioni e l'invito al nuovo amministratore. */
	let { data }: PageProps = $props();
	type Row = Schemas['AccessRecovery'];

	let error = $state<string | null>(null);
	async function complete(r: Row) {
		error = null;
		try {
			await api(`/platform/recoveries/${r.id}/completion`, { method: 'POST' });
			toast(m.console_recovery_done());
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	const waiting = (r: Row) => new Date(r.wait_until) > new Date();
</script>

<svelte:head><title>{m.arec_list()} · {m.console_title()}</title></svelte:head>

{#snippet tenantCell(r: Row)}
	<span class="block font-medium">{r.tenant_name}</span>
	<span class="block text-xs break-all text-muted-foreground"
		>{r.representative_name} → {r.new_admin_email}</span
	>
{/snippet}
{#snippet openedCell(r: Row)}<span class="tabular-nums">{date(r.opened_at)}</span>{/snippet}
{#snippet notifiedCell(r: Row)}{m.arec_notified({ count: r.notified })}{/snippet}
{#snippet stateCell(r: Row)}
	{#if r.completed_at}<Chip tone="success">{m.arec_completed()}</Chip>
	{:else if r.objected_at}<Chip tone="danger">{m.arec_objected()}</Chip>
	{:else if waiting(r)}<Chip tone="warning">{m.arec_waiting({ date: date(r.wait_until) })}</Chip>
	{:else}<Chip>{m.arec_ready()}</Chip>{/if}
{/snippet}
{#snippet actionCell(r: Row)}
	{#if !r.completed_at && !r.objected_at}
		<Button size="sm" disabled={waiting(r)} onclick={() => complete(r)}>{m.arec_complete()}</Button>
	{/if}
{/snippet}

<PageHeader title={m.arec_list()} count={data.recoveries.length} description={m.arec_list_hint()} />

{#if error}<ErrorAlert message={error} />{/if}
<DataTable
	rows={data.recoveries}
	key={(r) => r.id}
	label={m.arec_list()}
	muted={(r) => !!r.completed_at || !!r.objected_at}
	columns={[
		{ label: m.console_tenant(), cell: tenantCell, primary: true },
		{ label: m.console_opened(), cell: openedCell, from: 'lg' },
		{ label: m.console_notified(), cell: notifiedCell, from: 'lg' },
		{ label: m.console_status(), cell: stateCell, end: true },
		{ label: m.console_action(), cell: actionCell, right: true }
	] satisfies Column<Row>[]}
	empty={{ title: m.console_recoveries_empty(), description: m.console_recoveries_empty_hint() }}
/>
<p class="text-sm text-muted-foreground">
	{m.console_recoveries_start()}
	<a class="underline underline-offset-4" href={resolve('/console/(area)')}
		>{m.console_nav_tenants()}</a
	>.
</p>
