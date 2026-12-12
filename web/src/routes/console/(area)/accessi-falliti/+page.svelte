<script lang="ts">
	import type { Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { dateTime, number } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Gli accessi falliti delle ultime 24 ore: per indirizzo (credenziali rubate) e per ente. */
	let { data }: PageProps = $props();
	const f = $derived(data.failures);
	type ByIp = Schemas['FailureByIp'];
	type ByTenant = Schemas['FailureByTenant'];
</script>

<svelte:head><title>{m.console_nav_failures()} · {m.console_title()}</title></svelte:head>

{#snippet ipCell(r: ByIp)}
	<span class="font-mono text-xs">{r.ip}</span>
	{#if r.alert}<Chip tone="danger">{m.failures_spray()}</Chip>{/if}
{/snippet}
{#snippet ipCount(r: ByIp)}<span class="tabular-nums">{number(r.failures)}</span>{/snippet}
{#snippet ipTenants(r: ByIp)}<span class="tabular-nums">{number(r.tenants)}</span>{/snippet}
{#snippet ipLast(r: ByIp)}<span class="tabular-nums">{dateTime(r.last_at)}</span>{/snippet}
{#snippet tenantCell(r: ByTenant)}
	<span class="font-medium">{r.name}</span>
	{#if r.alert}<Chip tone="danger">{m.failures_many()}</Chip>{/if}
{/snippet}
{#snippet tenantCount(r: ByTenant)}<span class="tabular-nums">{number(r.failures)}</span>{/snippet}
{#snippet tenantAccounts(r: ByTenant)}<span class="tabular-nums">{number(r.accounts)}</span
	>{/snippet}
{#snippet tenantLast(r: ByTenant)}<span class="tabular-nums">{dateTime(r.last_at)}</span>{/snippet}

<PageHeader
	title={m.console_nav_failures()}
	count={f.total}
	description={m.failures_hint({ total: f.total })}
/>

<div class="grid gap-6 xl:grid-cols-2">
	<PageSection title={m.console_failures_by_ip()} count={f.by_ip.length} bare>
		<DataTable
			rows={f.by_ip}
			key={(r) => r.ip}
			label={m.console_failures_by_ip()}
			columns={[
				{ label: m.failures_ip(), cell: ipCell, primary: true },
				{ label: m.failures_count(), cell: ipCount, right: true, end: true },
				{ label: m.failures_tenants(), cell: ipTenants, right: true },
				{ label: m.failures_last(), cell: ipLast }
			] satisfies Column<ByIp>[]}
			empty={{ title: m.console_failures_empty() }}
		/>
	</PageSection>
	<PageSection title={m.console_failures_by_tenant()} count={f.by_tenant.length} bare>
		<DataTable
			rows={f.by_tenant}
			key={(r) => r.slug}
			label={m.console_failures_by_tenant()}
			columns={[
				{ label: m.console_tenant(), cell: tenantCell, primary: true },
				{ label: m.failures_count(), cell: tenantCount, right: true, end: true },
				{ label: m.failures_accounts(), cell: tenantAccounts, right: true },
				{ label: m.failures_last(), cell: tenantLast }
			] satisfies Column<ByTenant>[]}
			empty={{ title: m.console_failures_empty() }}
		/>
	</PageSection>
</div>
